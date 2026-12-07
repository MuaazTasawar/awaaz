use sqlx::PgPool;

use crate::{
    error::{AppError, Result},
    models::{
        party::Party,
        pending_action::ItemLine,
        product::{Product, ProductMatch},
        transaction::{party_delta_paisa, NewTransaction, Transaction},
        user::User,
    },
    nlp::{intent::StockMode, TxKind},
    services::ledger::{self, NewEntry, RecordedTransaction},
};

/// Largest stock quantity accepted in one entry (thousandths of a unit).
const MAX_QUANTITY_MILLI: i64 = 100_000_000_000_000;
const MAX_DESCRIPTION_CHARS: usize = 200;
const MAX_TRANSCRIPT_CHARS: usize = 2000;
const MAX_STOCK_LIST: i64 = 30;

/// A sale or purchase of goods, after it was saved.
#[derive(Debug, Clone)]
pub struct RecordedTrade {
    pub recorded: RecordedTransaction,
    /// The product with its stock after this entry.
    pub product: Product,
}

/// A manual stock change, after it was saved.
#[derive(Debug, Clone)]
pub struct AdjustedStock {
    pub product: Product,
    pub previous_milli: i64,
    pub delta_milli: i64,
}

/// A sale takes goods out of stock, a purchase of goods brings them in. Payments never touch stock.
pub fn stock_delta_milli(kind: TxKind, quantity_milli: i64) -> Option<i64> {
    match kind {
        TxKind::Sale => Some(-quantity_milli),
        TxKind::Expense => Some(quantity_milli),
        TxKind::PaymentReceived | TxKind::PaymentMade => None,
    }
}

fn validate_line(line: &ItemLine) -> Result<()> {
    let name_len = line.name.trim().chars().count();
    if !(2..=80).contains(&name_len) {
        return Err(AppError::BadRequest(
            "item name must be 2 to 80 characters".to_string(),
        ));
    }
    if line.quantity_milli < 0 || line.quantity_milli > MAX_QUANTITY_MILLI {
        return Err(AppError::BadRequest("invalid quantity".to_string()));
    }
    let unit_len = line.unit.trim().chars().count();
    if !(1..=20).contains(&unit_len) {
        return Err(AppError::BadRequest("invalid unit".to_string()));
    }
    Ok(())
}

fn clip(value: Option<String>, max_chars: usize) -> Option<String> {
    value
        .map(|v| v.trim().chars().take(max_chars).collect::<String>())
        .filter(|v| !v.is_empty())
}

/// Match a spoken item name to a product of this business.
pub async fn resolve_product(
    pool: &PgPool,
    business_id: uuid::Uuid,
    spoken: &str,
) -> Result<ProductMatch> {
    Ok(Product::resolve(pool, business_id, spoken).await?)
}

/// Names to hand to the language model so spoken item names match stored spellings.
pub async fn known_product_names(pool: &PgPool, business_id: uuid::Uuid) -> Result<Vec<String>> {
    Ok(Product::list_recent_names(pool, business_id, 100).await?)
}

/// Every product with its stock, by name.
pub async fn list_stock(pool: &PgPool, business_id: uuid::Uuid) -> Result<Vec<Product>> {
    Ok(Product::list(pool, business_id, MAX_STOCK_LIST).await?)
}

/// Save a sale or purchase of goods: the ledger entry, the customer or supplier balance, the
/// stock level and the stock movement, all in one database transaction. Either everything is
/// saved or nothing is. Selling more than the recorded stock is allowed (stock goes negative);
/// the caller warns the user.
pub async fn record_trade(
    pool: &PgPool,
    user: &User,
    entry: NewEntry,
    line: &ItemLine,
) -> Result<RecordedTrade> {
    ledger::validate_entry(&entry)?;
    validate_line(line)?;
    if line.quantity_milli == 0 {
        return Err(AppError::BadRequest("quantity must be more than zero".to_string()));
    }
    let delta = stock_delta_milli(entry.kind, line.quantity_milli).ok_or_else(|| {
        AppError::BadRequest("this kind of entry does not move stock".to_string())
    })?;
    let on_credit = ledger::effective_on_credit(entry.kind, entry.on_credit);
    let reason = if entry.kind == TxKind::Sale {
        "sale"
    } else {
        "purchase"
    };

    let mut tx = pool.begin().await?;

    let party_id = match entry.party_name.as_deref() {
        Some(name) => Some(Party::find_or_create(&mut *tx, user.business_id, name).await?.id),
        None => None,
    };

    let product =
        Product::find_or_create(&mut *tx, user.business_id, &line.name, &line.unit).await?;
    if product.unit != line.unit {
        // Dropping the transaction here rolls everything back.
        return Err(AppError::BadRequest(format!(
            "{} is counted in {}, not {}",
            product.name, product.unit, line.unit
        )));
    }

    let row = Transaction::insert(
        &mut *tx,
        &NewTransaction {
            business_id: user.business_id,
            party_id,
            user_id: user.id,
            kind: entry.kind,
            amount_paisa: entry.amount_paisa,
            on_credit,
            description: clip(entry.description, MAX_DESCRIPTION_CHARS),
            transcript: clip(entry.transcript, MAX_TRANSCRIPT_CHARS),
            occurred_on: entry.occurred_on,
        },
    )
    .await?;

    sqlx::query("UPDATE transactions SET product_id = $2, quantity_milli = $3, unit = $4 WHERE id = $1")
        .bind(row.id)
        .bind(product.id)
        .bind(line.quantity_milli)
        .bind(&line.unit)
        .execute(&mut *tx)
        .await?;

    let product = Product::add_stock(&mut *tx, product.id, delta).await?;

    sqlx::query(
        "INSERT INTO stock_movements (business_id, product_id, user_id, transaction_id, delta_milli, reason)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user.business_id)
    .bind(product.id)
    .bind(user.id)
    .bind(row.id)
    .bind(delta)
    .bind(reason)
    .execute(&mut *tx)
    .await?;

    let party = match party_id {
        Some(id) => {
            let party_delta = party_delta_paisa(entry.kind, on_credit, entry.amount_paisa);
            Some(Party::apply_delta(&mut *tx, id, party_delta).await?)
        }
        None => None,
    };

    let cash_balance_paisa = ledger::cash_balance(&mut *tx, user.business_id).await?;
    tx.commit().await?;

    Ok(RecordedTrade {
        recorded: RecordedTransaction {
            transaction: row,
            party,
            cash_balance_paisa,
        },
        product,
    })
}

/// Add a new product, restock without a purchase record, recount, or write off damaged goods.
/// Only owners may do this.
pub async fn apply_adjustment(
    pool: &PgPool,
    user: &User,
    mode: StockMode,
    line: &ItemLine,
) -> Result<AdjustedStock> {
    if !user.is_owner() {
        return Err(AppError::Unauthorized);
    }
    validate_line(line)?;

    let mut tx = pool.begin().await?;

    let product =
        Product::find_or_create(&mut *tx, user.business_id, &line.name, &line.unit).await?;
    if product.unit != line.unit {
        return Err(AppError::BadRequest(format!(
            "{} is counted in {}, not {}",
            product.name, product.unit, line.unit
        )));
    }

    // Lock the row so two changes at the same moment cannot overwrite each other.
    let previous: i64 = sqlx::query_scalar("SELECT stock_milli FROM products WHERE id = $1 FOR UPDATE")
        .bind(product.id)
        .fetch_one(&mut *tx)
        .await?;

    let overflow = || AppError::BadRequest("stock quantity is too large".to_string());
    let new_stock = match mode {
        StockMode::Set => line.quantity_milli,
        StockMode::Add => previous.checked_add(line.quantity_milli).ok_or_else(overflow)?,
        StockMode::Remove => previous.checked_sub(line.quantity_milli).ok_or_else(overflow)?,
    };
    let delta = new_stock - previous;

    let product = Product::set_stock(&mut *tx, product.id, new_stock).await?;

    let reason = match mode {
        StockMode::Set => "set",
        StockMode::Add => "add",
        StockMode::Remove => "remove",
    };
    sqlx::query(
        "INSERT INTO stock_movements (business_id, product_id, user_id, delta_milli, reason)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user.business_id)
    .bind(product.id)
    .bind(user.id)
    .bind(delta)
    .bind(reason)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(AdjustedStock {
        product,
        previous_milli: previous,
        delta_milli: delta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::test_support;
    use chrono::NaiveDate;

    fn kg(name: &str, quantity_milli: i64) -> ItemLine {
        ItemLine {
            name: name.to_string(),
            new_item: false,
            quantity_milli,
            unit: "kg".to_string(),
        }
    }

    fn entry(kind: TxKind, amount_paisa: i64, on_credit: bool, party: Option<&str>) -> NewEntry {
        NewEntry {
            kind,
            amount_paisa,
            on_credit,
            party_name: party.map(str::to_string),
            description: None,
            transcript: None,
            occurred_on: NaiveDate::from_ymd_opt(2026, 11, 22).unwrap(),
        }
    }

    #[test]
    fn sales_take_stock_out_and_purchases_bring_it_in() {
        assert_eq!(stock_delta_milli(TxKind::Sale, 10_000), Some(-10_000));
        assert_eq!(stock_delta_milli(TxKind::Expense, 10_000), Some(10_000));
        assert_eq!(stock_delta_milli(TxKind::PaymentReceived, 10_000), None);
        assert_eq!(stock_delta_milli(TxKind::PaymentMade, 10_000), None);
    }

    #[test]
    fn rejects_bad_item_lines() {
        assert!(validate_line(&kg("Sugar", 1_000)).is_ok());
        assert!(validate_line(&kg("Sugar", 0)).is_ok());
        assert!(validate_line(&kg("S", 1_000)).is_err());
        assert!(validate_line(&kg("Sugar", -1)).is_err());
        assert!(validate_line(&kg("Sugar", i64::MAX)).is_err());
        let mut no_unit = kg("Sugar", 1_000);
        no_unit.unit = String::new();
        assert!(validate_line(&no_unit).is_err());
    }

    #[tokio::test]
    async fn sales_and_purchases_move_stock() {
        let Some(pool) = test_support::pool().await else {
            return;
        };
        let (business, owner) = test_support::business_with_owner(&pool).await;

        // The owner counts 100 kg of sugar into a brand-new product.
        let counted = apply_adjustment(&pool, &owner, StockMode::Set, &kg("Sugar", 100_000))
            .await
            .unwrap();
        assert_eq!(counted.previous_milli, 0);
        assert_eq!(counted.delta_milli, 100_000);
        assert_eq!(counted.product.stock_milli, 100_000);
        assert_eq!(counted.product.unit, "kg");

        // The assignment's example: 10 kg of sugar at Rs 180 a kilo is a Rs 1,800 cash sale.
        // The name is spoken in lower case and still finds the same product.
        let sale = record_trade(
            &pool,
            &owner,
            entry(TxKind::Sale, 180_000, false, None),
            &kg("sugar", 10_000),
        )
        .await
        .unwrap();
        assert_eq!(sale.product.name, "Sugar");
        assert_eq!(sale.product.stock_milli, 90_000);
        assert_eq!(sale.recorded.cash_balance_paisa, 180_000);
        assert_eq!(sale.recorded.transaction.amount_paisa, 180_000);

        // The transaction remembers what was sold and how much.
        let linked: (Option<uuid::Uuid>, Option<i64>, Option<String>) = sqlx::query_as(
            "SELECT product_id, quantity_milli, unit FROM transactions WHERE id = $1",
        )
        .bind(sale.recorded.transaction.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(linked.0, Some(sale.product.id));
        assert_eq!(linked.1, Some(10_000));
        assert_eq!(linked.2.as_deref(), Some("kg"));

        // 50 kg bought on credit from a supplier: stock up, we owe them, no cash moves.
        let purchase = record_trade(
            &pool,
            &owner,
            entry(TxKind::Expense, 800_000, true, Some("Supplier Co")),
            &kg("Sugar", 50_000),
        )
        .await
        .unwrap();
        assert_eq!(purchase.product.stock_milli, 140_000);
        assert_eq!(purchase.recorded.party.as_ref().unwrap().balance_paisa, -800_000);
        assert_eq!(purchase.recorded.cash_balance_paisa, 180_000);

        // Selling more than is recorded is allowed and leaves the stock negative.
        let oversold = record_trade(
            &pool,
            &owner,
            entry(TxKind::Sale, 3_600_000, false, None),
            &kg("Sugar", 200_000),
        )
        .await
        .unwrap();
        assert_eq!(oversold.product.stock_milli, -60_000);

        // Naming the same product in another unit is refused and changes nothing.
        let litre = ItemLine {
            name: "Sugar".to_string(),
            new_item: false,
            quantity_milli: 1_000,
            unit: "litre".to_string(),
        };
        let wrong_unit = record_trade(&pool, &owner, entry(TxKind::Sale, 1_000, false, None), &litre).await;
        assert!(matches!(wrong_unit, Err(AppError::BadRequest(_))));
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM transactions WHERE business_id = $1")
            .bind(business.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 3);

        // A recount to zero, then adding and removing.
        let zero = apply_adjustment(&pool, &owner, StockMode::Set, &kg("Sugar", 0))
            .await
            .unwrap();
        assert_eq!(zero.product.stock_milli, 0);
        assert_eq!(zero.delta_milli, 60_000);
        let added = apply_adjustment(&pool, &owner, StockMode::Add, &kg("Sugar", 20_000))
            .await
            .unwrap();
        assert_eq!(added.product.stock_milli, 20_000);
        let removed = apply_adjustment(&pool, &owner, StockMode::Remove, &kg("Sugar", 5_000))
            .await
            .unwrap();
        assert_eq!(removed.product.stock_milli, 15_000);
        assert_eq!(removed.delta_milli, -5_000);

        // Every stock change left a movement row: 1 count + 3 trades + 3 adjustments.
        let movements: i64 = sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM stock_movements WHERE business_id = $1")
            .bind(business.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(movements, 7);

        // The stock list and the name matcher.
        let list = list_stock(&pool, business.id).await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].stock_milli, 15_000);
        let found = resolve_product(&pool, business.id, "SUGAR").await.unwrap();
        assert!(matches!(found, ProductMatch::One(ref p) if p.name == "Sugar"));
        let missing = resolve_product(&pool, business.id, "Rice").await.unwrap();
        assert!(matches!(missing, ProductMatch::NotFound));
        assert_eq!(known_product_names(&pool, business.id).await.unwrap(), vec!["Sugar".to_string()]);

        test_support::cleanup(&pool, business.id).await;
    }

    #[tokio::test]
    async fn only_owners_change_stock_and_names_can_be_ambiguous() {
        let Some(pool) = test_support::pool().await else {
            return;
        };
        let (business, owner) = test_support::business_with_owner(&pool).await;
        let employee = test_support::add_employee(&pool, business.id, "Bilal").await;

        let denied = apply_adjustment(&pool, &employee, StockMode::Add, &kg("Sugar", 1_000)).await;
        assert!(matches!(denied, Err(AppError::Unauthorized)));

        apply_adjustment(&pool, &owner, StockMode::Add, &kg("Basmati Rice", 10_000))
            .await
            .unwrap();
        apply_adjustment(&pool, &owner, StockMode::Add, &kg("Sela Rice", 10_000))
            .await
            .unwrap();

        let found = resolve_product(&pool, business.id, "rice").await.unwrap();
        assert!(matches!(found, ProductMatch::Many(ref v) if v.len() == 2));
        let found = resolve_product(&pool, business.id, "basmati rice").await.unwrap();
        assert!(matches!(found, ProductMatch::One(_)));

        test_support::cleanup(&pool, business.id).await;
    }
}