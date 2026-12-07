//! Spoken replies: text-to-speech through any OpenAI-compatible `/audio/speech` endpoint.
//! Voice is an extra on top of the text reply: if it fails, the text was already delivered.
//!
//! Turn it on with VOICE_REPLIES=true. Optional settings: TTS_BASE_URL (default OpenAI),
//! TTS_API_KEY (default: the language-model key), TTS_MODEL (default gpt-4o-mini-tts),
//! TTS_VOICE (default alloy).

use std::time::Duration;

use reqwest::Client;
use serde_json::{json, Value};

use crate::error::{AppError, Result};

/// Replies longer than this stay text-only; a long report read aloud is tiring to listen to.
pub const MAX_SPOKEN_CHARS: usize = 600;

#[derive(Clone)]
pub struct TtsClient {
    http: Client,
    url: String,
    api_key: String,
    model: String,
    voice: String,
}

fn env_clean(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl TtsClient {
    /// None unless VOICE_REPLIES=true. `default_api_key` (the language-model key) is used
    /// when TTS_API_KEY is not set.
    pub fn from_env(default_api_key: &str) -> Option<TtsClient> {
        let enabled = matches!(
            env_clean("VOICE_REPLIES").unwrap_or_default().to_lowercase().as_str(),
            "true" | "1" | "yes" | "on"
        );
        if !enabled {
            return None;
        }

        let base = env_clean("TTS_BASE_URL").unwrap_or_else(|| "https://api.openai.com/v1".to_string());
        let http = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .ok()?;

        Some(TtsClient {
            http,
            url: format!("{}/audio/speech", base.trim_end_matches('/')),
            api_key: env_clean("TTS_API_KEY").unwrap_or_else(|| default_api_key.to_string()),
            model: env_clean("TTS_MODEL").unwrap_or_else(|| "gpt-4o-mini-tts".to_string()),
            voice: env_clean("TTS_VOICE").unwrap_or_else(|| "alloy".to_string()),
        })
    }

    /// Ogg/Opus is the format WhatsApp plays as a voice note.
    pub(crate) fn request_body(&self, spoken: &str) -> Value {
        let mut body = json!({
            "model": self.model,
            "voice": self.voice,
            "input": spoken,
            "response_format": "opus"
        });
        // Only the gpt-4o speech models understand spoken-style instructions.
        if self.model.starts_with("gpt-4o") {
            body["instructions"] = json!(
                "Speak slowly, clearly and warmly, like a helpful shop assistant. Read numbers and amounts carefully."
            );
        }
        body
    }

    /// Turn a reply into audio bytes (Ogg/Opus).
    pub async fn synthesize(&self, text: &str) -> Result<Vec<u8>> {
        let spoken = spoken_text(text);
        if spoken.is_empty() {
            return Err(AppError::BadRequest("nothing to speak".to_string()));
        }

        let resp = self
            .http
            .post(&self.url)
            .bearer_auth(&self.api_key)
            .json(&self.request_body(&spoken))
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let short: String = body.chars().take(300).collect();
            return Err(AppError::Internal(format!("text-to-speech {status}: {short}")));
        }
        Ok(resp.bytes().await?.to_vec())
    }
}

/// The reply as it should be read aloud: emojis, arrows and bullets removed, line breaks
/// turned into pauses, and "Rs" spoken as "rupees".
pub fn spoken_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let code = c as u32;
        let is_symbol = code >= 0x1F000
            || (0x2190..=0x21FF).contains(&code)
            || (0x2600..=0x27BF).contains(&code)
            || (0x2B00..=0x2BFF).contains(&code)
            || matches!(code, 0xFE0F | 0x200D | 0x2022 | 0x2013 | 0x2014);
        if is_symbol {
            out.push(' ');
        } else if c == '\n' {
            out.push_str(". ");
        } else {
            out.push(c);
        }
    }

    let mut spoken = out
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" .", ".")
        .replace("Rs ", "rupees ");
    while spoken.contains("..") {
        spoken = spoken.replace("..", ".");
    }
    spoken.trim().to_string()
}

/// Is this reply short enough, and does it contain anything to say, to be spoken?
pub fn speakable(text: &str) -> bool {
    let spoken = spoken_text(text);
    !spoken.is_empty() && spoken.chars().count() <= MAX_SPOKEN_CHARS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(model: &str) -> TtsClient {
        TtsClient {
            http: Client::new(),
            url: "http://localhost/v1/audio/speech".to_string(),
            api_key: "test".to_string(),
            model: model.to_string(),
            voice: "alloy".to_string(),
        }
    }

    #[test]
    fn strips_symbols_and_joins_lines() {
        let text = "Saved ✅\nSale: Rs 1,800\nCash in hand: Rs 900";
        assert_eq!(
            spoken_text(text),
            "Saved. Sale: rupees 1,800. Cash in hand: rupees 900"
        );
    }

    #[test]
    fn removes_bullets_and_arrows() {
        assert_eq!(spoken_text("• Sales → 100"), "Sales 100");
        assert_eq!(spoken_text("⚠ Sugar: low 🆕"), "Sugar: low");
    }

    #[test]
    fn keeps_urdu_text_and_numbers() {
        let spoken = spoken_text("محفوظ ہو گیا ✅\nرقم: 2,500 روپے");
        assert!(spoken.contains("محفوظ ہو گیا"));
        assert!(spoken.contains("2,500"));
        assert!(!spoken.contains('✅'));
    }

    #[test]
    fn only_short_replies_are_spoken() {
        assert!(speakable("Saved ✅"));
        assert!(!speakable("✅ 🆕"));
        assert!(!speakable(&"word ".repeat(200)));
    }

    #[test]
    fn requests_opus_audio() {
        let body = client("gpt-4o-mini-tts").request_body("hello");
        assert_eq!(body["response_format"], "opus");
        assert_eq!(body["voice"], "alloy");
        assert_eq!(body["input"], "hello");
        assert!(body.get("instructions").is_some());
    }

    #[test]
    fn older_speech_models_get_no_instructions() {
        let body = client("tts-1").request_body("hello");
        assert!(body.get("instructions").is_none());
        assert_eq!(body["model"], "tts-1");
    }
}