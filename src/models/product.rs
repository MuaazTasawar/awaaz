use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgExecutor, PgPool};
use uuid::Uuid;

use crate::models::party::normalize_party_name;

const PRODUCT_COLUMNS: &str = "id, business_id, name, unit, stock_milli, created_at, updated_at";

/// Largest quantity accepted in one entry, in the spoken unit. Guards against misheard numbers.
pub const MAX_QUANTITY: f64 = 1.0e9;

/// A product the shop buys or sells. `stock_milli` is thousandths of `unit`:
/// 10 kg of sugar is 10_000, and half a kilo is 500.
#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Product {
    pub id: Uuid,
    pub business_id: Uuid,
    pub name: String,
    pub unit: String,
    pub stock_milli: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Result of looking a spoken product name up among a business's products.
#[derive(Debug)]
pub enum ProductMatch {
    NotFound,
    One(Product),
    /// Several products fit ("rice" when both "Basmati Rice" and "Sela Rice" exist).
    Many(Vec<Product>),
}

impl Product {
    /// Find the product by name or create it. Safe when two voice notes arrive at once.
    /// Pass a transaction connection (`&mut *tx`) to do this inside a transaction.
    pub async fn find_or_create<'e, E>(
        executor: E,
        business_id: Uuid,
        name: &str,
        unit: &str,
    ) -> Result<Product, sqlx::Error>
    where
        E: PgExecutor<'e>,
    {
        let sql = format!(
            "INSERT INTO products (business_id, name, normalized_name, unit)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (business_id, normalized_name) DO UPDATE SET name = products.name
             RETURNING {PRODUCT_COLUMNS}"
        );
        sqlx::query_as::<_, Product>(&sql)
            .bind(business_id)
            .bind(collapse_spaces(name))
            .bind(normalize_party_name(name))
            .bind(unit)
            .fetch_one(executor)
            .await
    }

    /// Add `delta_milli` (negative to take stock out) and return the updated product.
    pub async fn add_stock<'e, E>(
        executor: E,
        id: Uuid,
        delta_milli: i64,
    ) -> Result<Product, sqlx::Error>
    where
        E: PgExecutor<'e>,
    {
        let sql = format!(
            "UPDATE products
             SET stock_milli = stock_milli + $2, updated_at = now()
             WHERE id = $1
             RETURNING {PRODUCT_COLUMNS}"
        );
        sqlx::query_as::<_, Product>(&sql)
            .bind(id)
            .bind(delta_milli)
            .fetch_one(executor)
            .await
    }

    /// Replace the stock level (a recount) and return the updated product.
    pub async fn set_stock<'e, E>(
        executor: E,
        id: Uuid,
        new_milli: i64,
    ) -> Result<Product, sqlx::Error>
    where
        E: PgExecutor<'e>,
    {
        let sql = format!(
            "UPDATE products
             SET stock_milli = $2, updated_at = now()
             WHERE id = $1
             RETURNING {PRODUCT_COLUMNS}"
        );
        sqlx::query_as::<_, Product>(&sql)
            .bind(id)
            .bind(new_milli)
            .fetch_one(executor)
            .await
    }

    pub async fn find(pool: &PgPool, id: Uuid) -> Result<Option<Product>, sqlx::Error> {
        let sql = format!("SELECT {PRODUCT_COLUMNS} FROM products WHERE id = $1");
        sqlx::query_as::<_, Product>(&sql)
            .bind(id)
            .fetch_optional(pool)
            .await
    }

    /// Match a spoken name to this business's products: exact (after normalizing) first,
    /// then "contains" in either direction ("rice" matches "Basmati Rice").
    pub async fn resolve(
        pool: &PgPool,
        business_id: Uuid,
        spoken: &str,
    ) -> Result<ProductMatch, sqlx::Error> {
        let normalized = normalize_party_name(spoken);
        if normalized.chars().count() < 2 {
            return Ok(ProductMatch::NotFound);
        }

        let exact_sql = format!(
            "SELECT {PRODUCT_COLUMNS} FROM products
             WHERE business_id = $1 AND normalized_name = $2"
        );
        if let Some(product) = sqlx::query_as::<_, Product>(&exact_sql)
            .bind(business_id)
            .bind(normalized.as_str())
            .fetch_optional(pool)
            .await?
        {
            return Ok(ProductMatch::One(product));
        }

        let fuzzy_sql = format!(
            "SELECT {PRODUCT_COLUMNS} FROM products
             WHERE business_id = $1
               AND char_length(normalized_name) >= 2
               AND (strpos(normalized_name, $2) > 0 OR strpos($2, normalized_name) > 0)
             ORDER BY updated_at DESC
             LIMIT 5"
        );
        let mut rows = sqlx::query_as::<_, Product>(&fuzzy_sql)
            .bind(business_id)
            .bind(normalized.as_str())
            .fetch_all(pool)
            .await?;

        Ok(match rows.len() {
            0 => ProductMatch::NotFound,
            1 => ProductMatch::One(rows.remove(0)),
            _ => ProductMatch::Many(rows),
        })
    }

    /// All products by name, for the "show me all my stock" answer.
    pub async fn list(
        pool: &PgPool,
        business_id: Uuid,
        limit: i64,
    ) -> Result<Vec<Product>, sqlx::Error> {
        let sql = format!(
            "SELECT {PRODUCT_COLUMNS} FROM products
             WHERE business_id = $1
             ORDER BY normalized_name
             LIMIT $2"
        );
        sqlx::query_as::<_, Product>(&sql)
            .bind(business_id)
            .bind(limit)
            .fetch_all(pool)
            .await
    }

    /// Names of the most recently used products. Handed to the language model so spoken
    /// names ("cheeni") are matched to the way they are already stored ("Sugar").
    pub async fn list_recent_names(
        pool: &PgPool,
        business_id: Uuid,
        limit: i64,
    ) -> Result<Vec<String>, sqlx::Error> {
        sqlx::query_scalar::<_, String>(
            "SELECT name FROM products
             WHERE business_id = $1
             ORDER BY updated_at DESC
             LIMIT $2",
        )
        .bind(business_id)
        .bind(limit)
        .fetch_all(pool)
        .await
    }
}

fn collapse_spaces(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------- units ----------

/// How a spoken unit maps onto the unit a product is counted in:
/// base_quantity = spoken_quantity * mul / div. Example: 500 gram = 0.5 kg (mul 1, div 1000).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitSpec {
    pub base: &'static str,
    pub mul: i64,
    pub div: i64,
}

/// (spoken word, base unit, multiply, divide). Words are compared after normalizing spelling,
/// so Roman, Urdu-script and Devanagari forms all work.
const UNITS: &[(&str, &str, i64, i64)] = &[
    ("kg", "kg", 1, 1),
    ("kgs", "kg", 1, 1),
    ("kilo", "kg", 1, 1),
    ("kilos", "kg", 1, 1),
    ("kilogram", "kg", 1, 1),
    ("kilograms", "kg", 1, 1),
    ("کلو", "kg", 1, 1),
    ("کیلو", "kg", 1, 1),
    ("کلوگرام", "kg", 1, 1),
    ("किलो", "kg", 1, 1),
    ("gram", "kg", 1, 1000),
    ("grams", "kg", 1, 1000),
    ("gm", "kg", 1, 1000),
    ("g", "kg", 1, 1000),
    ("گرام", "kg", 1, 1000),
    ("ग्राम", "kg", 1, 1000),
    ("maund", "kg", 40, 1),
    ("mann", "kg", 40, 1),
    ("من", "kg", 40, 1),
    ("मन", "kg", 40, 1),
    ("litre", "litre", 1, 1),
    ("litres", "litre", 1, 1),
    ("liter", "litre", 1, 1),
    ("liters", "litre", 1, 1),
    ("ltr", "litre", 1, 1),
    ("l", "litre", 1, 1),
    ("لیٹر", "litre", 1, 1),
    ("لٹر", "litre", 1, 1),
    ("लीटर", "litre", 1, 1),
    ("ml", "litre", 1, 1000),
    ("millilitre", "litre", 1, 1000),
    ("milliliter", "litre", 1, 1000),
    ("piece", "piece", 1, 1),
    ("pieces", "piece", 1, 1),
    ("pcs", "piece", 1, 1),
    ("pc", "piece", 1, 1),
    ("number", "piece", 1, 1),
    ("nag", "piece", 1, 1),
    ("dana", "piece", 1, 1),
    ("عدد", "piece", 1, 1),
    ("دانہ", "piece", 1, 1),
    ("نگ", "piece", 1, 1),
    ("पीस", "piece", 1, 1),
    ("dozen", "piece", 12, 1),
    ("darjan", "piece", 12, 1),
    ("درجن", "piece", 12, 1),
    ("दर्जन", "piece", 12, 1),
    ("packet", "packet", 1, 1),
    ("packets", "packet", 1, 1),
    ("pack", "packet", 1, 1),
    ("پیکٹ", "packet", 1, 1),
    ("पैकेट", "packet", 1, 1),
    ("box", "box", 1, 1),
    ("boxes", "box", 1, 1),
    ("dabba", "box", 1, 1),
    ("ڈبہ", "box", 1, 1),
    ("ڈبے", "box", 1, 1),
    ("bag", "bag", 1, 1),
    ("bags", "bag", 1, 1),
    ("bori", "bag", 1, 1),
    ("بوری", "bag", 1, 1),
    ("بیگ", "bag", 1, 1),
    ("carton", "carton", 1, 1),
    ("cartons", "carton", 1, 1),
    ("peti", "carton", 1, 1),
    ("پیٹی", "carton", 1, 1),
    ("کارٹن", "carton", 1, 1),
    ("bottle", "bottle", 1, 1),
    ("bottles", "bottle", 1, 1),
    ("botal", "bottle", 1, 1),
    ("بوتل", "bottle", 1, 1),
    ("meter", "meter", 1, 1),
    ("metre", "meter", 1, 1),
    ("meters", "meter", 1, 1),
    ("میٹر", "meter", 1, 1),
    ("मीटर", "meter", 1, 1),
];

/// Understand a spoken or written unit. None when it is not one we know.
pub fn unit_spec(spoken: &str) -> Option<UnitSpec> {
    let key = normalize_party_name(spoken.trim().trim_end_matches('.'));
    if key.is_empty() {
        return None;
    }
    UNITS
        .iter()
        .find(|(alias, ..)| normalize_party_name(alias) == key)
        .map(|&(_, base, mul, div)| UnitSpec { base, mul, div })
}

/// A quantity in the spoken unit, converted to thousandths of the base unit.
/// 500 gram becomes 500 (0.5 kg), 2 dozen becomes 24_000 (24 pieces). None for negative,
/// not-a-number or absurdly large values. Zero is allowed here; callers decide if it makes sense.
pub fn to_base_milli(quantity: f64, spec: &UnitSpec) -> Option<i64> {
    if !quantity.is_finite() || quantity < 0.0 || quantity > MAX_QUANTITY {
        return None;
    }
    let milli = quantity * 1000.0 * spec.mul as f64 / spec.div as f64;
    Some(milli.round() as i64)
}

/// "10 kg", "2.5 kg", "0.25 litre", "-3 kg".
pub fn format_quantity(milli: i64, unit: &str) -> String {
    let sign = if milli < 0 { "-" } else { "" };
    let abs = milli.unsigned_abs();
    let whole = abs / 1000;
    let frac = abs % 1000;

    let number = if frac == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{frac:03}").trim_end_matches('0').to_string()
    };
    format!("{sign}{number} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_spoken_units() {
        assert_eq!(unit_spec("kilo").unwrap().base, "kg");
        assert_eq!(unit_spec("  KG. ").unwrap().base, "kg");
        assert_eq!(unit_spec("\u{06A9}\u{0644}\u{0648}").unwrap().base, "kg");
        assert_eq!(unit_spec("darjan").unwrap().base, "piece");
        assert_eq!(unit_spec("bori").unwrap().base, "bag");
        assert_eq!(unit_spec("liter").unwrap().base, "litre");
        assert!(unit_spec("furlong").is_none());
        assert!(unit_spec("").is_none());
    }

    #[test]
    fn converts_to_base_units() {
        let kg = unit_spec("kg").unwrap();
        assert_eq!(to_base_milli(10.0, &kg), Some(10_000));
        assert_eq!(to_base_milli(2.5, &kg), Some(2_500));

        let gram = unit_spec("gram").unwrap();
        assert_eq!(to_base_milli(500.0, &gram), Some(500));

        let dozen = unit_spec("dozen").unwrap();
        assert_eq!(to_base_milli(2.0, &dozen), Some(24_000));

        let maund = unit_spec("maund").unwrap();
        assert_eq!(to_base_milli(1.0, &maund), Some(40_000));

        let ml = unit_spec("ml").unwrap();
        assert_eq!(to_base_milli(250.0, &ml), Some(250));
    }

    #[test]
    fn rejects_impossible_quantities() {
        let kg = unit_spec("kg").unwrap();
        assert_eq!(to_base_milli(-1.0, &kg), None);
        assert_eq!(to_base_milli(f64::NAN, &kg), None);
        assert_eq!(to_base_milli(1.0e12, &kg), None);
        assert_eq!(to_base_milli(0.0, &kg), Some(0));
    }

    #[test]
    fn formats_quantities() {
        assert_eq!(format_quantity(10_000, "kg"), "10 kg");
        assert_eq!(format_quantity(2_500, "kg"), "2.5 kg");
        assert_eq!(format_quantity(250, "litre"), "0.25 litre");
        assert_eq!(format_quantity(1_001, "kg"), "1.001 kg");
        assert_eq!(format_quantity(-3_000, "kg"), "-3 kg");
        assert_eq!(format_quantity(0, "piece"), "0 piece");
    }
}