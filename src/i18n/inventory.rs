//! Every word the bot says about stock, in Urdu, Punjabi, Pashto, Sindhi and English.
//! Kept apart from the main word tables so a native speaker can review these lines on their own.

use super::{fill, money, Lang};
use crate::{
    models::{
        pending_action::ItemLine,
        product::{format_quantity, Product},
    },
    nlp::intent::StockMode,
};

pub struct InvWords {
    pub item: &'static str,
    pub quantity: &'static str,
    pub rate: &'static str,
    pub stock_title: &'static str,
    pub add: &'static str,
    pub remove: &'static str,
    pub set_to: &'static str,
    pub current: &'static str,
    pub in_stock: &'static str,
    pub out_of_stock: &'static str,
    pub negative_stock: &'static str,
    pub ask_item: &'static str,
    pub ask_quantity: &'static str,
    pub ask_unit: &'static str,
    pub unit_mismatch: &'static str,
    pub product_unknown: &'static str,
    pub no_products: &'static str,
    pub stock_updated: &'static str,
}

static EN: InvWords = InvWords {
    item: "Item",
    quantity: "Quantity",
    rate: "Rate",
    stock_title: "Stock",
    add: "Add",
    remove: "Remove",
    set_to: "Set to",
    current: "Current stock",
    in_stock: "in stock",
    out_of_stock: "out of stock",
    negative_stock: "⚠ {name}: not enough stock was recorded, it is now {qty}. Please check your stock count.",
    ask_item: "Which item? Please say the name.",
    ask_quantity: "How much quantity? Please say the number.",
    ask_unit: "In which unit: kilo, litre, piece, packet or dozen?",
    unit_mismatch: "{name} is counted in {unit}. Please say the quantity in {unit}.",
    product_unknown: "There is no item named {name} in your stock.",
    no_products: "Your stock list is empty.",
    stock_updated: "Stock updated ✅",
};

static UR: InvWords = InvWords {
    item: "چیز",
    quantity: "مقدار",
    rate: "ریٹ",
    stock_title: "اسٹاک",
    add: "اضافہ",
    remove: "کمی",
    set_to: "اسٹاک برابر",
    current: "موجودہ اسٹاک",
    in_stock: "موجود",
    out_of_stock: "ختم",
    negative_stock: "⚠ {name}: ریکارڈ میں اسٹاک کم تھا، اب {qty} ہے۔ براہ کرم اپنا اسٹاک چیک کریں۔",
    ask_item: "کون سی چیز؟ نام بتائیں۔",
    ask_quantity: "کتنی مقدار؟ عدد بتائیں۔",
    ask_unit: "کس پیمانے میں: کلو، لیٹر، عدد، پیکٹ یا درجن؟",
    unit_mismatch: "{name} {unit} میں گنی جاتی ہے۔ براہ کرم مقدار {unit} میں بتائیں۔",
    product_unknown: "آپ کے اسٹاک میں {name} نام کی کوئی چیز نہیں۔",
    no_products: "آپ کی اسٹاک لسٹ خالی ہے۔",
    stock_updated: "اسٹاک اپڈیٹ ہو گیا ✅",
};

static PA: InvWords = InvWords {
    item: "چیز",
    quantity: "مقدار",
    rate: "ریٹ",
    stock_title: "اسٹاک",
    add: "ودھا",
    remove: "گھٹا",
    set_to: "اسٹاک ایناں",
    current: "موجودہ اسٹاک",
    in_stock: "موجود",
    out_of_stock: "ختم",
    negative_stock: "⚠ {name}: ریکارڈ وچ اسٹاک گھٹ سی، ہن {qty} اے۔ مہربانی کر کے اپنا اسٹاک چیک کرو۔",
    ask_item: "کہڑی چیز؟ ناں دسو۔",
    ask_quantity: "کنی مقدار؟ عدد دسو۔",
    ask_unit: "کس پیمانے وچ: کلو، لیٹر، عدد، پیکٹ یا درجن؟",
    unit_mismatch: "{name} {unit} وچ گنی جاندی اے۔ مہربانی کر کے مقدار {unit} وچ دسو۔",
    product_unknown: "تہاڈے اسٹاک وچ {name} ناں دی کوئی چیز نہیں۔",
    no_products: "تہاڈی اسٹاک لسٹ خالی اے۔",
    stock_updated: "اسٹاک اپڈیٹ ہو گیا ✅",
};

static PS: InvWords = InvWords {
    item: "جنس",
    quantity: "مقدار",
    rate: "نرخ",
    stock_title: "سټاک",
    add: "زیاتول",
    remove: "کمول",
    set_to: "سټاک جوړ",
    current: "اوسنی سټاک",
    in_stock: "شته",
    out_of_stock: "ختم",
    negative_stock: "⚠ {name}: په ریکارډ کې سټاک کم و، اوس {qty} دی. مهرباني وکړئ خپل سټاک وګورئ۔",
    ask_item: "کومه جنس؟ نوم ووایاست۔",
    ask_quantity: "څومره مقدار؟ شمېره ووایاست۔",
    ask_unit: "په کوم پیمانه: کیلو، لیتر، دانه، پاکټ یا درجن؟",
    unit_mismatch: "{name} په {unit} کې شمېرل کېږي. مهرباني وکړئ مقدار په {unit} ووایاست۔",
    product_unknown: "ستاسو په سټاک کې د {name} په نوم جنس نشته۔",
    no_products: "ستاسو د سټاک لیست خالي دی۔",
    stock_updated: "سټاک تازه شو ✅",
};

static SD: InvWords = InvWords {
    item: "شيءِ",
    quantity: "مقدار",
    rate: "ريٽ",
    stock_title: "اسٽاڪ",
    add: "واڌارو",
    remove: "گھٽتائي",
    set_to: "اسٽاڪ برابر",
    current: "موجوده اسٽاڪ",
    in_stock: "موجود",
    out_of_stock: "ختم",
    negative_stock: "⚠ {name}: رڪارڊ ۾ اسٽاڪ گھٽ هو، هاڻي {qty} آهي. مهرباني ڪري پنهنجو اسٽاڪ چيڪ ڪريو.",
    ask_item: "ڪهڙي شيءِ؟ نالو ٻڌايو.",
    ask_quantity: "ڪيتري مقدار؟ انگ ٻڌايو.",
    ask_unit: "ڪهڙي ماپ ۾: ڪلو، ليٽر، دانو، پيڪيٽ يا درجن؟",
    unit_mismatch: "{name} {unit} ۾ ڳڻيو وڃي ٿو. مهرباني ڪري مقدار {unit} ۾ ٻڌايو.",
    product_unknown: "توهان جي اسٽاڪ ۾ {name} نالي ڪا شيءِ ناهي.",
    no_products: "توهان جي اسٽاڪ لسٽ خالي آهي.",
    stock_updated: "اسٽاڪ اپڊيٽ ٿي ويو ✅",
};

pub fn words(l: Lang) -> &'static InvWords {
    match l {
        Lang::Ur => &UR,
        Lang::Pa => &PA,
        Lang::Ps => &PS,
        Lang::Sd => &SD,
        Lang::En => &EN,
        Lang::Hi => &super::more::HI_INV,
        Lang::Sk => &super::more::SKR_INV,
    }
}

/// Price per unit from a total: 180_000 paisa for 10_000 thousandths of a kg is 18_000 paisa a kg.
pub fn rate_paisa(total_paisa: i64, quantity_milli: i64) -> Option<i64> {
    if quantity_milli <= 0 || total_paisa <= 0 {
        return None;
    }
    let total = total_paisa as i128 * 1000;
    let quantity = quantity_milli as i128;
    Some(((total + quantity / 2) / quantity) as i64)
}

/// The item part of a read-back: name, quantity and the rate that follows from the total.
pub fn item_lines(l: Lang, item: &ItemLine, total_paisa: i64) -> Vec<String> {
    let w = words(l);
    let mark = if item.new_item { " 🆕" } else { "" };
    let mut lines = vec![
        format!("{}: {}{}", w.item, item.name, mark),
        format!(
            "{}: {}",
            w.quantity,
            format_quantity(item.quantity_milli, &item.unit)
        ),
    ];
    if let Some(rate) = rate_paisa(total_paisa, item.quantity_milli) {
        lines.push(format!("{}: {}/{}", w.rate, money(l, rate), item.unit));
    }
    lines
}

/// What the bot reads back before a manual stock change.
pub fn adjust_confirm_text(
    l: Lang,
    mode: StockMode,
    item: &ItemLine,
    current_milli: Option<i64>,
    save_question: &str,
) -> String {
    let w = words(l);
    let mark = if item.new_item { " 🆕" } else { "" };
    let quantity = format_quantity(item.quantity_milli, &item.unit);
    let change = match mode {
        StockMode::Add => format!("{}: +{}", w.add, quantity),
        StockMode::Remove => format!("{}: -{}", w.remove, quantity),
        StockMode::Set => format!("{}: {}", w.set_to, quantity),
    };

    let mut lines = vec![format!("{}: {}{}", w.stock_title, item.name, mark), change];
    if let Some(current) = current_milli {
        lines.push(format!(
            "{}: {}",
            w.current,
            format_quantity(current, &item.unit)
        ));
    }
    lines.push(String::new());
    lines.push(save_question.to_string());
    lines.join("\n")
}

/// "Sugar: 90 kg in stock", "Sugar: out of stock", or a warning when the recorded stock ran short.
pub fn stock_line(l: Lang, product: &Product) -> String {
    let w = words(l);
    let quantity = format_quantity(product.stock_milli, &product.unit);
    if product.stock_milli < 0 {
        fill(w.negative_stock, &[("name", &product.name), ("qty", &quantity)])
    } else if product.stock_milli == 0 {
        format!("{}: {}", product.name, w.out_of_stock)
    } else {
        format!("{}: {} {}", product.name, quantity, w.in_stock)
    }
}

pub fn stock_updated(l: Lang) -> String {
    words(l).stock_updated.to_string()
}

pub fn product_unknown(l: Lang, name: &str) -> String {
    fill(words(l).product_unknown, &[("name", name)])
}

pub fn unit_mismatch(l: Lang, name: &str, unit: &str) -> String {
    fill(words(l).unit_mismatch, &[("name", name), ("unit", unit)])
}

/// Numbered list of all products with their stock.
pub fn stock_list(l: Lang, products: &[Product]) -> String {
    let w = words(l);
    if products.is_empty() {
        return w.no_products.to_string();
    }

    let mut lines = vec![format!("{}:", w.stock_title)];
    for (i, p) in products.iter().take(30).enumerate() {
        let flag = if p.stock_milli <= 0 {
            format!(" ⚠ {}", w.out_of_stock)
        } else {
            String::new()
        };
        lines.push(format!(
            "{}. {} — {}{}",
            i + 1,
            p.name,
            format_quantity(p.stock_milli, &p.unit),
            flag
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    const ALL: [Lang; 5] = [Lang::Ur, Lang::Pa, Lang::Ps, Lang::Sd, Lang::En];

    fn product(name: &str, stock_milli: i64) -> Product {
        Product {
            id: Uuid::new_v4(),
            business_id: Uuid::new_v4(),
            name: name.to_string(),
            unit: "kg".to_string(),
            stock_milli,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn line(new_item: bool) -> ItemLine {
        ItemLine {
            name: "Sugar".to_string(),
            new_item,
            quantity_milli: 10_000,
            unit: "kg".to_string(),
        }
    }

    #[test]
    fn templates_keep_their_placeholders() {
        for l in ALL {
            let w = words(l);
            assert!(w.negative_stock.contains("{name}") && w.negative_stock.contains("{qty}"), "{l:?}");
            assert!(w.unit_mismatch.contains("{name}") && w.unit_mismatch.contains("{unit}"), "{l:?}");
            assert!(w.product_unknown.contains("{name}"), "{l:?}");
        }
    }

    #[test]
    fn non_english_texts_really_contain_arabic_script() {
        for l in [Lang::Ur, Lang::Pa, Lang::Ps, Lang::Sd] {
            let w = words(l);
            for text in [w.item, w.ask_item, w.ask_quantity, w.ask_unit, w.stock_updated, w.no_products] {
                assert!(
                    text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)),
                    "{l:?} text has no Arabic-script letters: {text}"
                );
            }
        }
    }

    #[test]
    fn works_out_the_rate_from_the_total() {
        // 10 kg for Rs 1,800 is Rs 180 a kilo.
        assert_eq!(rate_paisa(180_000, 10_000), Some(18_000));
        // 3 kg for Rs 1,000 is Rs 333.33 a kilo.
        assert_eq!(rate_paisa(100_000, 3_000), Some(33_333));
        assert_eq!(rate_paisa(0, 1_000), None);
        assert_eq!(rate_paisa(1_000, 0), None);
    }

    #[test]
    fn item_lines_show_name_quantity_and_rate() {
        let lines = item_lines(Lang::En, &line(true), 180_000);
        assert_eq!(lines[0], "Item: Sugar 🆕");
        assert_eq!(lines[1], "Quantity: 10 kg");
        assert_eq!(lines[2], "Rate: Rs 180/kg");

        let known = item_lines(Lang::En, &line(false), 180_000);
        assert_eq!(known[0], "Item: Sugar");
    }

    #[test]
    fn stock_lines_cover_all_three_situations() {
        assert_eq!(stock_line(Lang::En, &product("Sugar", 90_000)), "Sugar: 90 kg in stock");
        assert_eq!(stock_line(Lang::En, &product("Sugar", 0)), "Sugar: out of stock");
        let negative = stock_line(Lang::En, &product("Sugar", -60_000));
        assert!(negative.contains("-60 kg"));
        assert!(negative.starts_with("⚠ Sugar"));
    }

    #[test]
    fn stock_change_read_back_shows_the_effect() {
        let add = adjust_confirm_text(Lang::En, StockMode::Add, &line(false), Some(20_000), "Save this?");
        assert!(add.contains("Stock: Sugar"));
        assert!(add.contains("Add: +10 kg"));
        assert!(add.contains("Current stock: 20 kg"));
        assert!(add.ends_with("Save this?"));

        let set = adjust_confirm_text(Lang::En, StockMode::Set, &line(true), None, "Save this?");
        assert!(set.contains("Sugar 🆕"));
        assert!(set.contains("Set to: 10 kg"));
        assert!(!set.contains("Current stock"));
    }

    #[test]
    fn stock_list_numbers_the_items_and_flags_empty_ones() {
        let text = stock_list(Lang::En, &[product("Rice", 5_000), product("Sugar", 0)]);
        assert!(text.contains("1. Rice — 5 kg"));
        assert!(text.contains("2. Sugar — 0 kg ⚠ out of stock"));
        assert_eq!(stock_list(Lang::En, &[]), "Your stock list is empty.");
    }
}