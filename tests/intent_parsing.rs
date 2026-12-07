//! Offline tests of what the language model's answers turn into, in all five languages,
//! plus one live accuracy test against the real model (run on demand, see below).
//!
//! The live test calls the real API with your key from .env and is spaced out to respect the
//! free-tier rate limit (about 16 seconds between calls):
//!
//!   cargo test --test intent_parsing live_ -- --ignored --nocapture

use std::{sync::Arc, time::Duration};

use awaaz::{
    config::{Config, NlpProvider},
    nlp::{
        ClaudeClient, Command, IntentParser, Missing, OpenAiCompatClient, ParseContext,
        ParsedCommand, Period, TxKind,
    },
};
use chrono::NaiveDate;

fn parse(json: &str) -> ParsedCommand {
    ParsedCommand::from_json_text(json)
}

// ---------- offline: realistic model answers ----------

#[test]
fn urdu_credit_sale_is_complete() {
    let parsed = parse(
        r#"{"spoken_language":"ur","intent":"record_transaction","kind":"sale","amount":2500,
            "on_credit":true,"party_name":"\u0639\u0644\u06CC","description":"cloth"}"#,
    );
    assert_eq!(parsed.language.as_deref(), Some("ur"));
    assert_eq!(parsed.command.missing_info(), None);
    assert_eq!(parsed.command.amount_paisa(), Some(250_000));
    assert!(parsed.command.requires_confirmation());
    match &parsed.command {
        Command::RecordTransaction {
            kind,
            on_credit,
            party_name,
            ..
        } => {
            assert_eq!(*kind, TxKind::Sale);
            assert!(*on_credit);
            assert_eq!(party_name.as_deref(), Some("\u{0639}\u{0644}\u{06CC}"));
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn payment_received_from_a_named_customer() {
    let parsed = parse(
        r#"{"spoken_language":"ur","intent":"record_transaction","kind":"payment_received",
            "amount":1000,"on_credit":false,"party_name":"\u0639\u0644\u06CC"}"#,
    );
    assert_eq!(parsed.command.missing_info(), None);
    assert_eq!(parsed.command.amount_paisa(), Some(100_000));
}

#[test]
fn punjabi_cash_sale_needs_no_name() {
    let parsed = parse(
        r#"{"spoken_language":"pa","intent":"record_transaction","kind":"sale",
            "amount":500,"on_credit":null,"party_name":null}"#,
    );
    assert_eq!(parsed.language.as_deref(), Some("pa"));
    assert_eq!(parsed.command.missing_info(), None);
    assert_eq!(parsed.command.amount_paisa(), Some(50_000));
}

#[test]
fn pashto_expense_with_unused_null_fields() {
    let parsed = parse(
        r#"{"spoken_language":"ps","intent":"record_transaction","kind":"expense","amount":2000,
            "on_credit":false,"party_name":null,"description":null,"assignee_name":null,"title":null}"#,
    );
    assert_eq!(parsed.language.as_deref(), Some("ps"));
    assert_eq!(parsed.command.missing_info(), None);
}

#[test]
fn sindhi_payment_without_a_name_asks_for_it() {
    let parsed = parse(
        r#"{"spoken_language":"sd","intent":"record_transaction","kind":"payment_made",
            "amount":1500,"party_name":null}"#,
    );
    assert_eq!(parsed.language.as_deref(), Some("sd"));
    assert_eq!(parsed.command.missing_info(), Some(Missing::PartyName));
}

#[test]
fn task_assignment_keeps_its_due_date() {
    let parsed = parse(
        r#"{"spoken_language":"ur","intent":"assign_task","assignee_name":"Bilal",
            "title":"Deliver cloth to Lahore","due_date":"2026-11-23"}"#,
    );
    assert_eq!(parsed.command.missing_info(), None);
    assert_eq!(parsed.command.due_date(), NaiveDate::from_ymd_opt(2026, 11, 23));
}

#[test]
fn chatty_answers_with_code_fences_still_work() {
    let parsed = parse(
        "Sure! Here is the result:\n```json\n{\"spoken_language\":\"en\",\"intent\":\"help\"}\n```\nHope this helps.",
    );
    assert_eq!(parsed.command, Command::Help);
}

#[test]
fn employee_phone_numbers_are_normalized() {
    let parsed = parse(
        r#"{"spoken_language":"ur","intent":"add_employee","name":"Usman","phone":"+92 300 1234567"}"#,
    );
    assert_eq!(parsed.command.missing_info(), None);
    assert_eq!(
        parsed.command,
        Command::AddEmployee {
            name: Some("Usman".to_string()),
            phone: Some("923001234567".to_string()),
        }
    );
}

#[test]
fn spoken_words_instead_of_a_number_count_as_missing() {
    let parsed = parse(
        r#"{"intent":"record_transaction","kind":"sale","amount":"dhai hazaar","on_credit":false}"#,
    );
    assert_eq!(parsed.command.missing_info(), Some(Missing::Amount));
}

#[test]
fn impossible_amounts_are_rejected() {
    for amount in ["-500", "0", "1e15"] {
        let json = format!(
            r#"{{"intent":"record_transaction","kind":"sale","amount":{amount},"on_credit":false}}"#
        );
        let parsed = parse(&json);
        assert_eq!(parsed.command.amount_paisa(), None, "amount {amount}");
        assert_eq!(parsed.command.missing_info(), Some(Missing::Amount), "amount {amount}");
    }
}

#[test]
fn unsupported_spoken_language_is_ignored() {
    let parsed = parse(r#"{"spoken_language":"xx","intent":"help"}"#);
    assert_eq!(parsed.language, None);
    assert_eq!(parsed.command, Command::Help);
}

#[test]
fn language_changes_are_validated() {
    let bad = parse(r#"{"intent":"set_language","language":"klingon"}"#);
    assert_eq!(bad.command.missing_info(), Some(Missing::Language));

    let good = parse(r#"{"intent":"set_language","language":"ps"}"#);
    assert_eq!(good.command.missing_info(), None);
}

#[test]
fn only_data_changing_commands_need_confirmation() {
    let report = parse(r#"{"intent":"query_summary","period":"today"}"#);
    assert_eq!(report.command.missing_info(), None);
    assert!(!report.command.requires_confirmation());
    assert_eq!(
        report.command,
        Command::QuerySummary {
            period: Some(Period::Today)
        }
    );

    let sale = parse(r#"{"intent":"record_transaction","kind":"sale","amount":100}"#);
    assert!(sale.command.requires_confirmation());
}

// ---------- live: real model, real sentences ----------

struct Case {
    transcript: &'static str,
    what: &'static str,
    check: fn(&Command) -> bool,
}

fn near(a: &f64, expected: f64) -> bool {
    (*a - expected).abs() < 0.01
}

fn live_cases() -> Vec<Case> {
    vec![
        Case {
            transcript: "Ali ko dhai hazaar ka maal udhaar becha",
            what: "Roman Urdu: credit sale of 2500 to Ali",
            check: |c| {
                matches!(c, Command::RecordTransaction {
                    kind: TxKind::Sale, amount: Some(a), on_credit: true, party_name: Some(n), ..
                } if near(a, 2500.0) && n.to_lowercase().contains("ali"))
            },
        },
        Case {
            transcript: "علی سے ہزار روپے مل گئے",
            what: "Urdu script: Ali paid 1000",
            check: |c| {
                matches!(c, Command::RecordTransaction {
                    kind: TxKind::PaymentReceived, amount: Some(a), ..
                } if near(a, 1000.0))
            },
        },
        Case {
            transcript: "بجلی کا بل پندرہ سو روپے دیا",
            what: "Urdu: electricity bill 1500 (cash expense)",
            check: |c| {
                matches!(c, Command::RecordTransaction {
                    kind: TxKind::Expense, amount: Some(a), on_credit: false, ..
                } if near(a, 1500.0))
            },
        },
        Case {
            transcript: "اج پنج سو دا مال ویچیا",
            what: "Punjabi: sold goods for 500",
            check: |c| {
                matches!(c, Command::RecordTransaction {
                    kind: TxKind::Sale, amount: Some(a), ..
                } if near(a, 500.0))
            },
        },
        Case {
            transcript: "نن مې دوه زره روپۍ پلور وکړ",
            what: "Pashto: sale of 2000",
            check: |c| {
                matches!(c, Command::RecordTransaction {
                    kind: TxKind::Sale, amount: Some(a), ..
                } if near(a, 2000.0))
            },
        },
        Case {
            transcript: "اڄ ٽي سؤ رپيا جو مال وڪيو",
            what: "Sindhi: sold goods for 300",
            check: |c| {
                matches!(c, Command::RecordTransaction {
                    kind: TxKind::Sale, amount: Some(a), ..
                } if near(a, 300.0))
            },
        },
        Case {
            transcript: "Bilal ko kaho kal Lahore maal pohanchaye",
            what: "Task for Bilal due tomorrow (2026-11-23)",
            check: |c| {
                matches!(c, Command::AssignTask {
                    assignee_name: Some(n), title: Some(_), due_date: Some(d)
                } if n.to_lowercase().contains("bilal") && d == "2026-11-23")
            },
        },
        Case {
            transcript: "aaj ka hisab batao",
            what: "Today's report",
            check: |c| matches!(c, Command::QuerySummary { .. }),
        },
        Case {
            transcript: "Ali ka hisab batao",
            what: "Ali's account",
            check: |c| {
                matches!(c, Command::QueryParty { party_name: Some(n) }
                    if n.to_lowercase().contains("ali"))
            },
        },
        Case {
            transcript: "kitne paise hain",
            what: "Cash balance",
            check: |c| matches!(c, Command::QueryBalance),
        },
        Case {
            transcript: "naya mulazim add karo, Usman, 0300 1234567",
            what: "Add employee Usman with a phone number",
            check: |c| {
                matches!(c, Command::AddEmployee { name: Some(n), phone: Some(p) }
                    if n.to_lowercase().contains("usman") && p == "923001234567")
            },
        },
    ]
}

#[tokio::test]
#[ignore = "calls the real language model; run: cargo test --test intent_parsing live_ -- --ignored --nocapture"]
async fn live_model_understands_five_languages() {
    dotenvy::dotenv().ok();
    let config = Config::from_env().expect("the .env file must be complete to run the live test");

    let parser: Arc<dyn IntentParser> = match config.nlp_provider {
        NlpProvider::Anthropic => Arc::new(ClaudeClient::new(&config)),
        NlpProvider::OpenAiCompat => Arc::new(OpenAiCompatClient::new(&config)),
    };

    let ctx = ParseContext {
        today: NaiveDate::from_ymd_opt(2026, 11, 22).unwrap(),
        employee_names: vec!["Bilal".to_string()],
        party_names: vec!["Ali".to_string()],
        product_names: vec!["Sugar".to_string()],
    };

    // Free tiers allow only a few thousand tokens per minute, so calls are spaced out.
    let delay: u64 = std::env::var("LIVE_DELAY_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(16);

    let cases = live_cases();
    let total = cases.len();
    let mut passed = 0;

    for (i, case) in cases.iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(Duration::from_secs(delay)).await;
        }
        match parser.parse(case.transcript, &ctx).await {
            Ok(parsed) => {
                let ok = (case.check)(&parsed.command);
                if ok {
                    passed += 1;
                }
                println!(
                    "{}  {}\n      heard:  {}\n      result: {:?}\n",
                    if ok { "PASS" } else { "FAIL" },
                    case.what,
                    case.transcript,
                    parsed.command
                );
            }
            Err(e) => println!("ERROR {}\n      {e}\n", case.what),
        }
    }

    println!("Understood {passed} of {total} sentences.");
    assert!(
        passed * 10 >= total * 6,
        "only {passed} of {total} sentences were understood; try a stronger NLP_MODEL"
    );
}