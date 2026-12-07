//! The assignment's own scenario, end to end: stock is counted, "10 kilo sugar at Rs 180 a kilo"
//! is sold, the sale becomes Rs 1,800 and sugar drops by 10 kg. The language model is replaced by
//! a scripted stand-in and WhatsApp runs in dry-run mode, so no API keys are needed and the result
//! is the same every time. Skips itself, with a message, when the database is not reachable.

use std::sync::Arc;

use async_trait::async_trait;
use awaaz::{
    config::{Config, NlpProvider},
    db,
    error::Result,
    handlers::pipeline,
    i18n::{self, inventory as inv, Lang},
    models::{
        pending_action::{Action, ItemLine, PendingAction, PendingState},
        product::{Product, ProductMatch},
        user::{User, ROLE_EMPLOYEE},
    },
    nlp::{intent::StockMode, IntentParser, Missing, ParseContext, ParsedCommand, TxKind},
    state::AppState,
    stt::WhisperClient,
    whatsapp::{IncomingMessage, MessageContent, WhatsAppClient},
};
use uuid::Uuid;

const OUTBOX: &str = "target/test-outbox-inventory.txt";

/// Plays the language model for the few phrases this test uses.
struct ScriptedParser;

#[async_trait]
impl IntentParser for ScriptedParser {
    async fn parse(&self, transcript: &str, _ctx: &ParseContext) -> Result<ParsedCommand> {
        let json = if transcript.contains("set stock sugar") {
            r#"{"spoken_language":"ur","intent":"adjust_stock","item":"Sugar","quantity":100,"unit":"kg","mode":"set"}"#
        } else if transcript.contains("sold sugar litre") {
            r#"{"spoken_language":"ur","intent":"record_transaction","kind":"sale","amount":null,"on_credit":false,"item":"Sugar","quantity":1,"unit":"litre","unit_price":10}"#
        } else if transcript.contains("sold sugar") {
            r#"{"spoken_language":"ur","intent":"record_transaction","kind":"sale","amount":null,"on_credit":false,"item":"Sugar","quantity":10,"unit":"kilo","unit_price":180}"#
        } else if transcript.contains("sold salt") && transcript.contains("two kilo") {
            r#"{"spoken_language":"ur","intent":"record_transaction","kind":"sale","amount":null,"on_credit":false,"item":"Salt","quantity":2,"unit":"kg","unit_price":40}"#
        } else if transcript.contains("sold salt") {
            r#"{"spoken_language":"ur","intent":"record_transaction","kind":"sale","amount":null,"on_credit":false,"item":"Salt","quantity":null,"unit":"kg","unit_price":40}"#
        } else if transcript.contains("how much sugar") {
            r#"{"spoken_language":"ur","intent":"query_stock","item":"Sugar"}"#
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

async fn stock_of(pool: &sqlx::PgPool, business_id: Uuid, normalized_name: &str) -> Option<i64> {
    sqlx::query_scalar("SELECT stock_milli FROM products WHERE business_id = $1 AND normalized_name = $2")
        .bind(business_id)
        .bind(normalized_name)
        .fetch_optional(pool)
        .await
        .unwrap()
}

async fn product_count(pool: &sqlx::PgPool, business_id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM products WHERE business_id = $1")
        .bind(business_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn kg_line(name: &str, new_item: bool, quantity_milli: i64) -> ItemLine {
    ItemLine {
        name: name.to_string(),
        new_item,
        quantity_milli,
        unit: "kg".to_string(),
    }
}

#[tokio::test]
async fn sugar_scenario_from_the_assignment() {
    dotenvy::dotenv().ok();
    let Ok(database_url) = std::env::var("DATABASE_URL") else {
        eprintln!("skipping inventory flow test: DATABASE_URL is not set");
        return;
    };
    let Ok(pool) = db::connect(&database_url).await else {
        eprintln!("skipping inventory flow test: cannot connect to the database");
        return;
    };
    if let Err(e) = db::run_migrations(&pool).await {
        eprintln!("skipping inventory flow test: migrations failed ({e})");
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

    // The first message registers the owner.
    pipeline::handle_message(state.clone(), say(&owner_phone, "salam"))
        .await
        .unwrap();
    let owner = User::find_active_by_phone(&pool, &owner_phone)
        .await
        .unwrap()
        .expect("the owner should be registered");
    let business = owner.business_id;

    // 1. The owner counts 100 kg of sugar into a brand-new product.
    pipeline::handle_message(state.clone(), say(&owner_phone, "set stock sugar"))
        .await
        .unwrap();
    let expected = Action::AdjustStock {
        mode: StockMode::Set,
        item: kg_line("Sugar", true, 100_000),
        current_milli: None,
    };
    assert!(outbox_for(&owner_phone).contains(&i18n::confirm_text(Lang::Ur, &expected)));
    assert_eq!(stock_of(&pool, business, "sugar").await, None, "nothing is saved before Yes");
    pipeline::handle_message(state.clone(), say(&owner_phone, "haan"))
        .await
        .unwrap();
    assert_eq!(stock_of(&pool, business, "sugar").await, Some(100_000));

    // 2. "10 kilo cheeni 180 rupay kilo": the bot works out Rs 1,800 and reads it back.
    pipeline::handle_message(state.clone(), say(&owner_phone, "sold sugar"))
        .await
        .unwrap();
    let expected = Action::Trade {
        kind: TxKind::Sale,
        amount_paisa: 180_000,
        on_credit: false,
        party_name: None,
        new_party: false,
        description: None,
        item: kg_line("Sugar", false, 10_000),
    };
    assert!(outbox_for(&owner_phone).contains(&i18n::confirm_text(Lang::Ur, &expected)));
    let pending = PendingAction::find_active(&pool, owner.id)
        .await
        .unwrap()
        .expect("a read-back should be waiting");
    assert_eq!(pending.state(), Some(PendingState::Confirm { action: expected }));
    assert_eq!(stock_of(&pool, business, "sugar").await, Some(100_000), "stock unchanged until Yes");

    // 3. Yes: a Rs 1,800 sale is saved and sugar drops by exactly 10 kg.
    pipeline::handle_message(state.clone(), say(&owner_phone, "haan"))
        .await
        .unwrap();
    assert_eq!(stock_of(&pool, business, "sugar").await, Some(90_000));
    let sale: (i64, i64, bool) = sqlx::query_as(
        "SELECT COUNT(*)::BIGINT, COALESCE(SUM(amount_paisa), 0)::BIGINT, COALESCE(bool_and(product_id IS NOT NULL), false)
         FROM transactions WHERE business_id = $1 AND kind = 'sale'",
    )
    .bind(business)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(sale, (1, 180_000, true));

    let sugar = match Product::resolve(&pool, business, "sugar").await.unwrap() {
        ProductMatch::One(p) => p,
        other => panic!("expected one product, got {other:?}"),
    };
    assert!(outbox_for(&owner_phone).contains(&inv::stock_line(Lang::Ur, &sugar)));

    // 4. A spoken stock question gets the answer.
    pipeline::handle_message(state.clone(), say(&owner_phone, "how much sugar"))
        .await
        .unwrap();
    assert!(outbox_for(&owner_phone).matches(&inv::stock_line(Lang::Ur, &sugar)).count() >= 2);

    // 5. A missing quantity is asked for, not guessed; then "no" saves nothing and creates no product.
    pipeline::handle_message(state.clone(), say(&owner_phone, "sold salt"))
        .await
        .unwrap();
    assert!(outbox_for(&owner_phone).contains(&i18n::ask(Lang::Ur, Missing::Quantity)));
    pipeline::handle_message(state.clone(), say(&owner_phone, "two kilo"))
        .await
        .unwrap();
    let expected = Action::Trade {
        kind: TxKind::Sale,
        amount_paisa: 8_000,
        on_credit: false,
        party_name: None,
        new_party: false,
        description: None,
        item: kg_line("Salt", true, 2_000),
    };
    assert!(outbox_for(&owner_phone).contains(&i18n::confirm_text(Lang::Ur, &expected)));
    pipeline::handle_message(state.clone(), say(&owner_phone, "nahi"))
        .await
        .unwrap();
    assert_eq!(product_count(&pool, business).await, 1);
    assert_eq!(stock_of(&pool, business, "salt").await, None);

    // 6. Sugar is counted in kg; asking for litres is refused with an explanation.
    pipeline::handle_message(state.clone(), say(&owner_phone, "sold sugar litre"))
        .await
        .unwrap();
    assert!(outbox_for(&owner_phone).contains(&inv::unit_mismatch(Lang::Ur, "Sugar", "kg")));
    assert!(PendingAction::find_active(&pool, owner.id).await.unwrap().is_none());
    assert_eq!(stock_of(&pool, business, "sugar").await, Some(90_000));

    // 7. An employee may look at stock but may not change it.
    let employee_phone = random_phone();
    let employee = User::create(&pool, business, &employee_phone, "Bilal", ROLE_EMPLOYEE, "ur")
        .await
        .unwrap();
    pipeline::handle_message(state.clone(), say(&employee_phone, "set stock sugar"))
        .await
        .unwrap();
    assert!(outbox_for(&employee_phone).contains(&i18n::not_allowed(Lang::Ur)));
    assert!(PendingAction::find_active(&pool, employee.id).await.unwrap().is_none());
    assert_eq!(stock_of(&pool, business, "sugar").await, Some(90_000));

    pipeline::handle_message(state.clone(), say(&employee_phone, "how much sugar"))
        .await
        .unwrap();
    assert!(outbox_for(&employee_phone).contains(&inv::stock_line(Lang::Ur, &sugar)));

    sqlx::query("DELETE FROM businesses WHERE id = $1")
        .bind(business)
        .execute(&pool)
        .await
        .ok();
}