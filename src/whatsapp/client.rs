use std::{io::Write, time::Duration};

use reqwest::{
    multipart::{Form, Part},
    Client, Response,
};
use serde_json::{json, Value};

use crate::{
    config::Config,
    error::{AppError, Result},
    tts::{self, TtsClient},
    whatsapp::{BTN_CONFIRM_NO, BTN_CONFIRM_YES},
};

const GRAPH_BASE: &str = "https://graph.facebook.com";
/// WhatsApp text messages are limited to 4096 characters.
const MAX_TEXT_LEN: usize = 4000;
/// WhatsApp reply-button titles are limited to 20 characters.
const MAX_BUTTON_TITLE_LEN: usize = 20;
/// Whisper accepts files up to 25 MB; refuse bigger downloads early.
const MAX_MEDIA_BYTES: usize = 25 * 1024 * 1024;
/// Where dry-run replies are written, in the folder where the app was started.
const OUTBOX_FILE: &str = "outbox.txt";

/// Thin wrapper over the WhatsApp Cloud API: send text, send Yes/No buttons, send voice notes,
/// send templates, download voice notes.
/// In dry-run mode nothing is sent; replies go to the log and outbox.txt instead, and spoken
/// replies are saved as .ogg files in outbox-audio/.
#[derive(Clone)]
pub struct WhatsAppClient {
    http: Client,
    access_token: String,
    phone_number_id: String,
    api_version: String,
    dry_run: bool,
    /// Present when VOICE_REPLIES=true.
    tts: Option<TtsClient>,
}

impl WhatsAppClient {
    pub fn new(config: &Config) -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("failed to build HTTP client");

        if config.whatsapp_dry_run {
            tracing::warn!(
                "WHATSAPP_DRY_RUN is on: replies are NOT sent to WhatsApp, see the log and {OUTBOX_FILE}"
            );
        }

        let tts = TtsClient::from_env(&config.nlp_api_key);
        if tts.is_some() {
            tracing::info!("voice replies are on");
        }

        Self {
            http,
            access_token: config.whatsapp_access_token.clone(),
            phone_number_id: config.whatsapp_phone_number_id.clone(),
            api_version: config.whatsapp_api_version.clone(),
            dry_run: config.whatsapp_dry_run,
            tts,
        }
    }

    fn messages_url(&self) -> String {
        format!("{GRAPH_BASE}/{}/{}/messages", self.api_version, self.phone_number_id)
    }

    fn media_url(&self) -> String {
        format!("{GRAPH_BASE}/{}/{}/media", self.api_version, self.phone_number_id)
    }

    /// Dry-run output: the terminal shows it, and outbox.txt keeps it in a file that opens
    /// correctly in an editor (terminals often draw Urdu and Pashto badly).
    fn log_outbox(&self, to: &str, text: &str) {
        tracing::info!(target: "awaaz::outbox", "DRY RUN reply to {to}:\n{text}");

        let stamp = chrono::Utc::now().format("%H:%M:%S");
        let entry = format!("[{stamp} UTC] to {to}\n{text}\n{}\n", "-".repeat(40));
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(outbox_path())
        {
            let _ = file.write_all(entry.as_bytes());
        }
    }

    /// Dry-run: keep the spoken reply as a playable file.
    fn save_audio(&self, to: &str, audio: &[u8]) {
        let dir = std::env::var("AWAAZ_OUTBOX_AUDIO_DIR").unwrap_or_else(|_| "outbox-audio".to_string());
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let stamp = chrono::Utc::now().format("%H%M%S%3f");
        let path = format!("{dir}/{stamp}-{to}.ogg");
        match std::fs::write(&path, audio) {
            Ok(()) => tracing::info!("DRY RUN voice reply saved to {path}"),
            Err(e) => tracing::warn!(error = %e, "could not save the voice reply"),
        }
    }

    async fn post_message(&self, body: Value) -> Result<()> {
        let resp = self
            .http
            .post(self.messages_url())
            .bearer_auth(&self.access_token)
            .json(&body)
            .send()
            .await?;
        check_status(resp).await?;
        Ok(())
    }

    /// Upload an Ogg/Opus recording to WhatsApp and return its media id.
    async fn upload_audio(&self, audio: Vec<u8>) -> Result<String> {
        let part = Part::bytes(audio)
            .file_name("reply.ogg")
            .mime_str("audio/ogg")
            .map_err(|e| AppError::WhatsApp(e.to_string()))?;
        let form = Form::new()
            .text("messaging_product", "whatsapp")
            .text("type", "audio/ogg")
            .part("file", part);

        let resp = self
            .http
            .post(self.media_url())
            .bearer_auth(&self.access_token)
            .multipart(form)
            .send()
            .await?;
        let value: Value = check_status(resp).await?.json().await?;

        value
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| AppError::WhatsApp("media upload returned no id".to_string()))
    }

    /// A spoken copy of a reply, sent right after the text. Best effort only: when it fails
    /// the text has already been delivered, so the failure is logged and nothing else happens.
    async fn maybe_voice(&self, to: &str, text: &str) {
        let Some(tts) = &self.tts else {
            return;
        };
        if !tts::speakable(text) {
            return;
        }

        let audio = match tts.synthesize(text).await {
            Ok(audio) => audio,
            Err(e) => {
                tracing::warn!(error = %e, "could not create the voice reply");
                return;
            }
        };

        if self.dry_run {
            self.save_audio(to, &audio);
            return;
        }

        let sent: Result<()> = async {
            let media_id = self.upload_audio(audio).await?;
            self.post_message(json!({
                "messaging_product": "whatsapp",
                "recipient_type": "individual",
                "to": to,
                "type": "audio",
                "audio": { "id": media_id }
            }))
            .await
        }
        .await;

        if let Err(e) = sent {
            tracing::warn!(error = %e, "could not send the voice reply");
        }
    }

    /// Send a plain text message (and, when voice replies are on, a spoken copy).
    pub async fn send_text(&self, to: &str, text: &str) -> Result<()> {
        if self.dry_run {
            self.log_outbox(to, text);
            self.maybe_voice(to, text).await;
            return Ok(());
        }

        self.post_message(json!({
            "messaging_product": "whatsapp",
            "recipient_type": "individual",
            "to": to,
            "type": "text",
            "text": { "preview_url": false, "body": truncate(text, MAX_TEXT_LEN) }
        }))
        .await?;

        self.maybe_voice(to, text).await;
        Ok(())
    }

    /// Send a message with two tap buttons (Yes / No). Taps come back as `ButtonReply`
    /// messages carrying `BTN_CONFIRM_YES` or `BTN_CONFIRM_NO`. The read-back is also spoken
    /// when voice replies are on, so people who cannot read still hear what will be saved.
    pub async fn send_confirm_buttons(
        &self,
        to: &str,
        body: &str,
        yes_title: &str,
        no_title: &str,
    ) -> Result<()> {
        if self.dry_run {
            let shown = format!("{body}\n\n[ {yes_title} ]   [ {no_title} ]");
            self.log_outbox(to, &shown);
            self.maybe_voice(to, body).await;
            return Ok(());
        }

        self.post_message(json!({
            "messaging_product": "whatsapp",
            "recipient_type": "individual",
            "to": to,
            "type": "interactive",
            "interactive": {
                "type": "button",
                "body": { "text": truncate(body, 1000) },
                "action": {
                    "buttons": [
                        { "type": "reply",
                          "reply": { "id": BTN_CONFIRM_YES, "title": truncate(yes_title, MAX_BUTTON_TITLE_LEN) } },
                        { "type": "reply",
                          "reply": { "id": BTN_CONFIRM_NO, "title": truncate(no_title, MAX_BUTTON_TITLE_LEN) } }
                    ]
                }
            }
        }))
        .await?;

        self.maybe_voice(to, body).await;
        Ok(())
    }

    /// Send a pre-approved template message. Templates are the only kind of message WhatsApp
    /// allows outside the 24 hours after the person's last message. Body parameters must be
    /// single-line text, because WhatsApp rejects line breaks inside template parameters.
    pub async fn send_template(
        &self,
        to: &str,
        name: &str,
        language: &str,
        body_params: &[String],
    ) -> Result<()> {
        if self.dry_run {
            let shown = format!("[template {name}/{language}] {}", body_params.join(" | "));
            self.log_outbox(to, &shown);
            return Ok(());
        }

        let parameters: Vec<Value> = body_params
            .iter()
            .map(|p| json!({ "type": "text", "text": sanitize_param(p) }))
            .collect();

        self.post_message(json!({
            "messaging_product": "whatsapp",
            "recipient_type": "individual",
            "to": to,
            "type": "template",
            "template": {
                "name": name,
                "language": { "code": language },
                "components": [ { "type": "body", "parameters": parameters } ]
            }
        }))
        .await
    }

    /// Mark an incoming message as read (blue ticks), so the user knows it arrived.
    pub async fn mark_read(&self, message_id: &str) -> Result<()> {
        if self.dry_run {
            return Ok(());
        }

        self.post_message(json!({
            "messaging_product": "whatsapp",
            "status": "read",
            "message_id": message_id
        }))
        .await
    }

    /// Download a voice note. Returns the raw bytes and the mime type reported by WhatsApp.
    /// Two calls are needed: first the media id is resolved to a short-lived URL, then the URL is fetched.
    pub async fn download_media(&self, media_id: &str) -> Result<(Vec<u8>, String)> {
        let meta_resp = self
            .http
            .get(format!("{GRAPH_BASE}/{}/{}", self.api_version, media_id))
            .bearer_auth(&self.access_token)
            .send()
            .await?;
        let meta: Value = check_status(meta_resp).await?.json().await?;

        let url = meta
            .get("url")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::WhatsApp("media lookup returned no url".to_string()))?;
        let mime = meta
            .get("mime_type")
            .and_then(Value::as_str)
            .unwrap_or("audio/ogg")
            .to_string();

        let file_resp = self
            .http
            .get(url)
            .bearer_auth(&self.access_token)
            .send()
            .await?;
        let bytes = check_status(file_resp).await?.bytes().await?;

        if bytes.len() > MAX_MEDIA_BYTES {
            return Err(AppError::WhatsApp(format!(
                "voice note too large ({} bytes)",
                bytes.len()
            )));
        }

        Ok((bytes.to_vec(), mime))
    }
}

/// Turn a non-2xx Meta response into an error that includes Meta's explanation.
async fn check_status(resp: Response) -> Result<Response> {
    if resp.status().is_success() {
        return Ok(resp);
    }
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    Err(AppError::WhatsApp(format!("{status}: {}", truncate(&text, 300))))
}

/// Where dry-run replies are written: AWAAZ_OUTBOX_FILE if set (the tests use this), else outbox.txt.
fn outbox_path() -> String {
    std::env::var("AWAAZ_OUTBOX_FILE").unwrap_or_else(|_| OUTBOX_FILE.to_string())
}

/// Template parameters must be a single line: WhatsApp rejects line breaks, tabs and long runs of spaces.
fn sanitize_param(text: &str) -> String {
    let single_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate(&single_line, 200)
}

fn truncate(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_by_characters_not_bytes() {
        assert_eq!(truncate("ہاں", 2), "ہا");
        assert_eq!(truncate("abc", 10), "abc");
    }

    #[test]
    fn template_parameters_become_one_line() {
        assert_eq!(sanitize_param("Rs 3,500\n  and\tmore"), "Rs 3,500 and more");
    }
}