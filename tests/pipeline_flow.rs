//! A whole conversation through the real pipeline and the real database. Only the language
//! model is replaced by a scripted stand-in, and WhatsApp runs in dry-run mode (replies are
//! written to a file we read back), so the test needs no API keys and gives the same result
//! every time. It skips itself, with a message, when the database is not reachable.

use std::sync::Arc;

use async_trait::async_trait;
use awaaz::{
    config::{Config, NlpProvider},
    db,
    error::Result,
    handlers::pipeline,
    i18n::{self, Lang},
    models::{
        pending_action::{Action, PendingAction, PendingState},
        user::{User, ROLE_EMPLOYEE},
    },
    nlp::{IntentParser, Missing, ParseContext, ParsedCommand, TxKind},
    state::AppState,
    stt::WhisperClient,
    whatsapp::{IncomingMessage, MessageContent, WhatsAppClient},
};
use uuid::Uuid;

const OUTBOX: &str = "target/test-outbox.txt";

/// Plays the language model: understands exactly the three phrases this test uses.
struct ScriptedParser;

#[async_trait]
impl IntentParser for ScriptedParser {
    async fn parse(&self, transcript: &str, _ctx: &ParseContext) -> Result<ParsedCommand> {
        let json = if transcript.contains("twenty five hundred") {
            r#"{"spoken_language":"ur","intent":"record_transaction","kind":"sale","amount":2500,"on_credit":true,"party_name":"Ali","description":"cloth"}"#
        } else if transcript.contains("credit sale to ali") {
            r#"{"spoken_language":"ur","intent":"record_transaction","kind":"sale","amount":null,"on_credit":true,"party_name":"Ali","description":"cloth"}"#
        } else {
            r#"{"spoken_language":"ur","intent":"help"}"#
        };
        Ok(ParsedCommand::from_json_text(json))
    }
}

fn random_phone() -> String {
    format!("923{:09}", Uuid::new_v4().as_u128() % 1_000_000_000)
}

fn say(phone: &str, text: &str) -> IncomingMessage {
    IncomingMessage {
        id: format!("wamid.test.{}", Uuid::new_v4()),
        from: phone.to_string(),
        sender_name: Some("Test Owner".to_string()),
        content: MessageContent::Text(text.to_string()),
    }
}

/// Everything the bot has written to this phone number so far.
fn outbox_for(phone: &str) -> String {
    let content = std::fs::read_to_string(OUTBOX).unwrap_or_default();
    let marker = format!("] to {phone}\n");
    content
        .split(&"-".repeat(40))
        .filter(|entry| entry.contains(&marker))
        .collect::<Vec<_>>()
        .join("\n")
}

fn test_config(owner_phone: &str, database_url: &str) -> Config {
    Config {
        bind_addr: "127.0.0.1:0".to_string(),
        database_url: database_url.to_string(),
        whatsapp_verify_token: "test".to_string(),
        whatsapp_app_secret: "test".to_string(),
        whatsapp_access_token: "test".to_string(),
        whatsapp_phone_number_id: "test".to_string(),
        whatsapp_api_version: "v23.0".to_string(),
        whatsapp_dry_run: true,
        stt_base_url: "http://127.0.0.1:1".to_string(),
        stt_api_key: "test".to_string(),
        stt_model: "whisper-large-v3".to_string(),
        nlp_provider: NlpProvider::OpenAiCompat,
        nlp_base_url: "http://127.0.0.1:1".to_string(),
        nlp_api_key: "test".to_string(),
        nlp_model: "test".to_string(),
        owner_allowlist: vec![owner_phone.to_string()],
        daily_summary_hour: 21,
    }
}

async fn transaction_count(pool: &sqlx::PgPool, business_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM transactions WHERE business_id = $1")
        .bind(business_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn full_conversation_flow() {
    dotenvy::dotenv().ok();
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("skipping flow test: DATABASE_URL is not set");
        return;
    };
    let Ok(pool) = db::connect(&database_url).await else {
        eprintln!("skipping flow test: cannot connect to the database");
        return;
    };
    if let Err(e) = db::run_migrations(&pool).await {
        eprintln!("skipping flow test: migrations failed ({e})");
        return;
    }

    std::env::set_var("AWAAZ_OUTBOX_FILE", OUTBOX);
    std::env::set_var("VOICE_REPLIES", "false");
    std::fs::remove_file(OUTBOX).ok();

    let owner_phone = random_phone();
    let config = test_config(&owner_phone, &database_url);
    let state = AppState {
        config: Arc::new(config.clone()),
        db: pool.clone(),
        whatsapp: WhatsAppClient::new(&config),
        stt: Arc::new(WhisperClient::new(&config)),
        parser: Arc::new(ScriptedParser),
    };

    // 1. The first message from an allowlisted number registers the owner and welcomes them.
    pipeline::handle_message(state.clone(), say(&owner_phone, "salam"))
        .await
        .unwrap();
    let owner = User::find_active_by_phone(&pool, &owner_phone)
        .await
        .unwrap()
        .expect("the owner should be registered");
    assert!(owner.is_owner());
    assert!(outbox_for(&owner_phone).contains(&i18n::welcome(Lang::Ur, &owner.name)));

    // 2. A credit sale without an amount: the bot asks for the amount.
    pipeline::handle_message(state.clone(), say(&owner_phone, "credit sale to ali"))
        .await
        .unwrap();
    assert!(outbox_for(&owner_phone).contains(&i18n::ask(Lang::Ur, Missing::Amount)));
    let pending = PendingAction::find_active(&pool, owner.id)
        .await
        .unwrap()
        .expect("the bot should be waiting for the amount");
    assert!(matches!(pending.state(), Some(PendingState::NeedInfo { .. })));

    // 3. The next message supplies the amount; both messages are understood together
    //    and the bot reads the whole entry back.
    pipeline::handle_message(state.clone(), say(&owner_phone, "twenty five hundred"))
        .await
        .unwrap();
    let expected = Action::Record {
        kind: TxKind::Sale,
        amount_paisa: 250_000,
        on_credit: true,
        party_name: Some("Ali".to_string()),
        new_party: true,
        description: Some("cloth".to_string()),
    };
    assert!(outbox_for(&owner_phone).contains(&i18n::confirm_text(Lang::Ur, &expected)));
    let pending = PendingAction::find_active(&pool, owner.id)
        .await
        .unwrap()
        .expect("the bot should be waiting for yes or no");
    assert_eq!(
        pending.state(),
        Some(PendingState::Confirm {
            action: expected.clone()
        })
    );
    // Nothing is saved before the user agrees.
    assert_eq!(transaction_count(&pool, owner.business_id).await, 0);

    // 4. "haan" saves it: one credit sale of Rs 2,500, and Ali owes that amount.
    pipeline::handle_message(state.clone(), say(&owner_phone, "haan"))
        .await
        .unwrap();
    let saved: (i64, i64, bool) = sqlx::query_as(
        "SELECT COUNT(*)::BIGINT, COALESCE(SUM(amount_paisa), 0)::BIGINT, COALESCE(bool_and(on_credit), false)
         FROM transactions WHERE business_id = $1",
    )
    .bind(owner.business_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(saved, (1, 250_000, true));
    let balance: i64 = sqlx::query_scalar(
        "SELECT balance_paisa FROM parties WHERE business_id = $1 AND normalized_name = 'ali'",
    )
    .bind(owner.business_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(balance, 250_000);
    assert!(outbox_for(&owner_phone).contains(&i18n::recorded(
        Lang::Ur,
        TxKind::Sale,
        250_000,
        true,
        Some(("Ali", 250_000)),
        0
    )));
    assert!(PendingAction::find_active(&pool, owner.id).await.unwrap().is_none());

    // 5. Saying "nahi" to a read-back cancels it: nothing new is saved.
    pipeline::handle_message(
        state.clone(),
        say(&owner_phone, "credit sale to ali twenty five hundred"),
    )
    .await
    .unwrap();
    let pending = PendingAction::find_active(&pool, owner.id)
        .await
        .unwrap()
        .expect("a second read-back should be waiting");
    match pending.state() {
        Some(PendingState::Confirm {
            action: Action::Record { new_party, .. },
        }) => assert!(!new_party, "Ali is a known customer by now"),
        other => panic!("unexpected pending state: {other:?}"),
    }
    pipeline::handle_message(state.clone(), say(&owner_phone, "nahi"))
        .await
        .unwrap();
    assert!(outbox_for(&owner_phone).contains(&i18n::cancelled(Lang::Ur)));
    assert!(PendingAction::find_active(&pool, owner.id).await.unwrap().is_none());
    assert_eq!(transaction_count(&pool, owner.business_id).await, 1);

    // 6. An employee may not record money.
    let employee_phone = random_phone();
    let employee = User::create(
        &pool,
        owner.business_id,
        &employee_phone,
        "Bilal",
        ROLE_EMPLOYEE,
        "ur",
    )
    .await
    .unwrap();
    pipeline::handle_message(
        state.clone(),
        say(&employee_phone, "credit sale to ali twenty five hundred"),
    )
    .await
    .unwrap();
    assert!(outbox_for(&employee_phone).contains(&i18n::not_allowed(Lang::Ur)));
    assert!(PendingAction::find_active(&pool, employee.id).await.unwrap().is_none());
    assert_eq!(transaction_count(&pool, owner.business_id).await, 1);

    // 7. A stranger who is not on the allowlist is turned away and gets no account.
    let stranger = random_phone();
    pipeline::handle_message(state.clone(), say(&stranger, "salam"))
        .await
        .unwrap();
    assert!(User::find_active_by_phone(&pool, &stranger).await.unwrap().is_none());
    let reply = outbox_for(&stranger);
    assert!(reply.contains(&i18n::not_registered(Lang::Ur)));
    assert!(reply.contains(&i18n::not_registered(Lang::En)));

    sqlx::query("DELETE FROM businesses WHERE id = $1")
        .bind(owner.business_id)
        .execute(&pool)
        .await
        .ok();
}