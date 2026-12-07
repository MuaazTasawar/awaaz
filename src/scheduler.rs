//! Background work that runs without anyone sending a message:
//!   * the daily summary sent to each owner in the evening (Pakistan time)
//!   * housekeeping: expiring stale questions and deleting old de-duplication rows
//!
//! WhatsApp only lets a business send free-form text within about 24 hours of the person's
//! last message. For the evening summary we track that window. When it is closed, the summary
//! goes out as a pre-approved template message if one is configured, otherwise it is skipped.
//! Each owner gets at most one attempt per day, so a broken setup never causes a message storm.

use std::time::Duration;

use chrono::{NaiveDate, Timelike};
use sqlx::PgPool;
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::{
    error::Result,
    i18n::{self, Lang},
    models::{pending_action::PendingAction, user::User},
    nlp::{pakistan_now, Period},
    services::reports::{self, Digest},
    state::AppState,
};

/// How often the scheduler wakes up.
const TICK: Duration = Duration::from_secs(60);

/// Optional template used when the 24-hour window is closed.
#[derive(Debug, Clone)]
pub struct SchedulerSettings {
    /// Name of an approved WhatsApp template (DAILY_SUMMARY_TEMPLATE). None disables the fallback.
    pub template_name: Option<String>,
    /// Language code the template was approved in (DAILY_SUMMARY_TEMPLATE_LANG, default "en").
    pub template_lang: String,
}

impl SchedulerSettings {
    pub fn from_env() -> Self {
        let clean = |key: &str| {
            std::env::var(key)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        Self {
            template_name: clean("DAILY_SUMMARY_TEMPLATE"),
            template_lang: clean("DAILY_SUMMARY_TEMPLATE_LANG").unwrap_or_else(|| "en".to_string()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryOutcome {
    /// Sent as a normal message.
    Sent,
    /// Sent as a template message because the 24-hour window was closed.
    SentTemplate,
    /// Nothing happened today, so nothing was sent.
    Quiet,
    /// The window is closed and no template is configured.
    WindowClosed,
}

// ---------- the 24-hour window ----------

/// Record that this person just messaged us. Called for every incoming message.
pub async fn touch_user_activity(pool: &PgPool, user_id: Uuid) -> Result<()> {
    sqlx::query(
        "INSERT INTO user_activity (user_id, last_inbound_at) VALUES ($1, now())
         ON CONFLICT (user_id) DO UPDATE SET last_inbound_at = now()",
    )
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Can we still send this person a free-form message? (23 hours, one hour safety margin.)
pub async fn window_open(pool: &PgPool, user_id: Uuid) -> Result<bool> {
    let open: bool = sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM user_activity
             WHERE user_id = $1 AND last_inbound_at > now() - interval '23 hours'
         )",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(open)
}

// ---------- the daily summary ----------

/// Is it time (or past time) for today's summary?
pub fn is_summary_time(hour_now: u32, summary_hour: u32) -> bool {
    hour_now >= summary_hour
}

/// A day with nothing in it does not deserve a message.
pub fn worth_sending(digest: &Digest) -> bool {
    digest.summary.entries > 0 || digest.tasks.open > 0
}

/// Template parameters must be short single-line values, so the template carries the headline
/// numbers and the owner replies to see the full report.
pub fn template_params(digest: &Digest) -> Vec<String> {
    vec![
        i18n::money(Lang::En, digest.summary.sales_paisa),
        i18n::money(Lang::En, digest.summary.expenses_paisa),
        i18n::money(Lang::En, digest.summary.cash_balance_paisa),
    ]
}

/// Take today's summary slot for this owner. Returns true only the first time, even across
/// restarts, because the slot is stored in the database.
pub async fn claim_daily_slot(pool: &PgPool, user_id: Uuid, day: NaiveDate) -> Result<bool> {
    let result = sqlx::query(
        "INSERT INTO processed_messages (message_id) VALUES ($1) ON CONFLICT DO NOTHING",
    )
    .bind(format!("daily-summary:{user_id}:{day}"))
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

async fn send_summary(
    state: &AppState,
    settings: &SchedulerSettings,
    owner: &User,
    today: NaiveDate,
) -> Result<SummaryOutcome> {
    let digest = reports::build_digest(&state.db, owner.business_id, Period::Today, today).await?;
    if !worth_sending(&digest) {
        return Ok(SummaryOutcome::Quiet);
    }

    if window_open(&state.db, owner.id).await? {
        let text = i18n::digest(Lang::from_code(&owner.language), &digest, Period::Today);
        state.whatsapp.send_text(&owner.phone, &text).await?;
        return Ok(SummaryOutcome::Sent);
    }

    match settings.template_name.as_deref() {
        Some(name) => {
            state
                .whatsapp
                .send_template(&owner.phone, name, &settings.template_lang, &template_params(&digest))
                .await?;
            Ok(SummaryOutcome::SentTemplate)
        }
        None => Ok(SummaryOutcome::WindowClosed),
    }
}

/// One pass: housekeeping, then (if it is evening in Pakistan) the summaries that are still due.
pub async fn run_once(state: &AppState, settings: &SchedulerSettings) -> Result<()> {
    PendingAction::expire_stale(&state.db).await?;
    sqlx::query("DELETE FROM processed_messages WHERE received_at < now() - interval '7 days'")
        .execute(&state.db)
        .await?;

    let now = pakistan_now();
    if !is_summary_time(now.hour(), state.config.daily_summary_hour) {
        return Ok(());
    }
    let today = now.date_naive();

    for owner in User::list_owners(&state.db).await? {
        if !claim_daily_slot(&state.db, owner.id, today).await? {
            continue;
        }
        match send_summary(state, settings, &owner, today).await {
            Ok(outcome) => tracing::info!(owner = %owner.id, ?outcome, "daily summary handled"),
            Err(e) => tracing::warn!(owner = %owner.id, error = %e, "daily summary failed"),
        }
    }
    Ok(())
}

/// Start the scheduler in the background. It runs until the program stops.
pub fn spawn(state: AppState, settings: SchedulerSettings) -> JoinHandle<()> {
    tokio::spawn(async move {
        tracing::info!(
            hour = state.config.daily_summary_hour,
            template = ?settings.template_name,
            "scheduler started"
        );
        loop {
            if let Err(e) = run_once(&state, &settings).await {
                tracing::error!(error = %e, "scheduler tick failed");
            }
            tokio::time::sleep(TICK).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{ledger::Summary, reports::TaskStats, test_support};

    fn digest(entries: i64, open: i64) -> Digest {
        let day = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();
        Digest {
            summary: Summary {
                from: day,
                to: day,
                entries,
                sales_paisa: 350_000,
                credit_sales_paisa: 0,
                expenses_paisa: 30_000,
                credit_expenses_paisa: 0,
                received_paisa: 0,
                paid_paisa: 0,
                cash_balance_paisa: 320_000,
                receivable_paisa: 0,
                payable_paisa: 0,
            },
            tasks: TaskStats {
                open,
                overdue: 0,
                done_in_range: 0,
                created_in_range: 0,
            },
            top_receivables: vec![],
            top_payables: vec![],
        }
    }

    #[test]
    fn summary_time_is_at_or_after_the_hour() {
        assert!(!is_summary_time(20, 21));
        assert!(is_summary_time(21, 21));
        assert!(is_summary_time(23, 21));
        assert!(is_summary_time(0, 0));
    }

    #[test]
    fn quiet_days_are_not_sent() {
        assert!(!worth_sending(&digest(0, 0)));
        assert!(worth_sending(&digest(3, 0)));
        assert!(worth_sending(&digest(0, 2)));
    }

    #[test]
    fn template_parameters_are_short_single_lines() {
        let params = template_params(&digest(1, 0));
        assert_eq!(params, vec!["Rs 3,500", "Rs 300", "Rs 3,200"]);
        assert!(params.iter().all(|p| !p.contains('\n')));
    }

    #[tokio::test]
    async fn the_reply_window_follows_the_last_message() {
        let Some(pool) = test_support::pool().await else {
            return;
        };
        let (business, owner) = test_support::business_with_owner(&pool).await;

        // Never messaged: closed.
        assert!(!window_open(&pool, owner.id).await.unwrap());

        // Just messaged: open.
        touch_user_activity(&pool, owner.id).await.unwrap();
        assert!(window_open(&pool, owner.id).await.unwrap());

        // Last message was 30 hours ago: closed again.
        sqlx::query("UPDATE user_activity SET last_inbound_at = now() - interval '30 hours' WHERE user_id = $1")
            .bind(owner.id)
            .execute(&pool)
            .await
            .unwrap();
        assert!(!window_open(&pool, owner.id).await.unwrap());

        test_support::cleanup(&pool, business.id).await;
    }

    #[tokio::test]
    async fn each_owner_gets_one_summary_slot_per_day() {
        let Some(pool) = test_support::pool().await else {
            return;
        };
        let (business, owner) = test_support::business_with_owner(&pool).await;
        let day = NaiveDate::from_ymd_opt(2026, 11, 22).unwrap();

        assert!(claim_daily_slot(&pool, owner.id, day).await.unwrap());
        assert!(!claim_daily_slot(&pool, owner.id, day).await.unwrap());
        // The next day is a fresh slot.
        assert!(claim_daily_slot(&pool, owner.id, day.succ_opt().unwrap()).await.unwrap());

        sqlx::query("DELETE FROM processed_messages WHERE message_id LIKE $1")
            .bind(format!("daily-summary:{}:%", owner.id))
            .execute(&pool)
            .await
            .unwrap();
        test_support::cleanup(&pool, business.id).await;
    }
}