//! Hindi and Saraiki reply texts, plus the helpers for languages Whisper cannot detect.
//!
//! Hindi is a full translation. The Saraiki text is written in Saraiki-flavoured Arabic script
//! and should be reviewed by a native speaker before real customers use it.
//! Balochi speakers are understood by the language model but answered in Urdu: no reviewed
//! Balochi text exists, and an unreviewed translation is worse than a language they already read.

use super::{inventory::InvWords, Words};

/// Extra words that count as "yes", "no" and filler when the user answers a read-back.
/// No word here contains a Devanagari virama, which would split it when punctuation is stripped.
pub(super) const EXTRA_YES: &[&str] = &[
    "हाँ", "हां", "जी", "ठीक", "सही", "करो", "ओके", "ہا", "ہانجی",
];
pub(super) const EXTRA_NO: &[&str] = &["नहीं", "नही", "ना", "کائنی", "کانی", "نہ"];
pub(super) const EXTRA_FILLER: &[&str] = &["है", "हैं", "ہن"];

/// Whisper has no Saraiki or Balochi, so for those it names a neighbouring language.
/// The language model's verdict is accepted when that neighbour is plausible.
pub fn languages_agree(spoken: &str, heard: &str) -> bool {
    spoken == heard
        || match spoken {
            "skr" => matches!(heard, "ur" | "pa" | "sd"),
            "bal" => matches!(heard, "ur" | "ps" | "sd" | "fa"),
            _ => false,
        }
}

pub(super) static HI: Words = Words {
    rupee: "रुपये",
    sale: "बिक्री",
    expense: "खर्चा",
    received: "वसूली",
    paid: "भुगतान",
    credit: "उधार",
    amount: "रकम",
    name: "नाम",
    detail: "विवरण",
    task: "काम",
    assignee: "किसको",
    due_date: "आख़िरी तारीख",
    phone: "नंबर",
    yes: "हाँ",
    no: "नहीं",
    save_q: "क्या इसे सेव कर दूँ?",
    complete_q: "क्या यह काम पूरा हो गया?",
    add_emp_q: "क्या यह कर्मचारी जोड़ दूँ?",
    say_yes_no: "बटन दबाइए, या बोलकर हाँ या नहीं कहिए।",
    saved: "सेव हो गया ✅",
    cancelled: "रद्द कर दिया",
    cash: "नकद",
    you_get: "ग्राहकों से लेने हैं",
    you_give: "सप्लायर को देने हैं",
    owes_you: "{name} को आपको {amount} देने हैं",
    you_owe: "आपको {name} को {amount} देने हैं",
    settled: "{name}: हिसाब बराबर है",
    ask_amount: "कितनी रकम? कृपया रकम बताइए।",
    ask_name: "किस ग्राहक या सप्लायर का? नाम बताइए।",
    ask_assignee: "किस कर्मचारी को? नाम बताइए।",
    ask_task: "काम क्या है? बोलकर बताइए।",
    ask_emp_name: "कर्मचारी का नाम क्या है?",
    ask_emp_phone: "कर्मचारी का मोबाइल नंबर बताइए, एक-एक अंक करके।",
    ask_language: "कौन सी भाषा? उर्दू, पंजाबी, पश्तो, सिंधी, सरायकी, बलोची, हिंदी या अंग्रेज़ी बताइए।",
    choose: "कौन सा? पूरा नाम बताइए:",
    didnt: "माफ़ कीजिए, समझ नहीं आया। दोबारा बोलकर बताइए।",
    not_registered: "यह नंबर रजिस्टर नहीं है। अपने मालिक से कहिए कि आपको जोड़ें।",
    not_allowed: "माफ़ कीजिए, यह काम सिर्फ़ मालिक कर सकते हैं।",
    nothing_confirm: "पुष्टि के लिए कुछ बाकी नहीं है।",
    error: "कुछ गड़बड़ हो गई। दोबारा कोशिश कीजिए।",
    lang_changed: "भाषा हिंदी कर दी गई।",
    too_many: "जानकारी पूरी नहीं हो सकी। दोबारा शुरू कीजिए।",
    no_employee: "{name} नाम का कोई कर्मचारी नहीं है। पहले उन्हें जोड़िए।",
    no_task: "वह काम नहीं मिला।",
    no_open: "कोई खुला काम नहीं है।",
    party_unknown: "{name} का कोई रिकॉर्ड नहीं है।",
    task_assigned: "काम दे दिया ✅",
    notified_not: "{name} को संदेश नहीं जा सका। उन्हें खुद बता दीजिए।",
    task_notice: "{owner} की ओर से नया काम",
    task_done: "काम पूरा ✅",
    task_done_notice: "{who} ने काम पूरा कर दिया",
    employee_added: "{name} जुड़ गए ✅ अब वे यहाँ वॉइस नोट भेज सकते हैं।",
    employee_taken: "यह नंबर पहले से रजिस्टर है।",
    report_today: "आज की रिपोर्ट",
    report_week: "पिछले 7 दिन",
    report_month: "इस महीने",
    profit: "मुनाफ़ा",
    tasks_open: "खुले काम",
    tasks_overdue: "देर हो गई",
    tasks_done: "पूरे",
    top_collect: "सबसे ज़्यादा लेने हैं",
    top_pay: "सबसे ज़्यादा देने हैं",
    open_tasks_header: "खुले काम",
    no_tasks: "कोई खुला काम नहीं",
    overdue_mark: "देर",
    welcome: "आवाज़ में आपका स्वागत है, {name}! 🎙️\nअपनी भाषा में वॉइस नोट भेजिए।\nउदाहरण: “अली को ढाई हज़ार का माल उधार बेचा”।\nकभी भी “मदद” बोलिए।",
    help: "आप यह बोल सकते हैं:\n• बिक्री और खर्चा: “अली को 10 किलो चीनी 180 रुपये किलो उधार बेची”\n• वसूली: “अली से हज़ार रुपये मिल गए”\n• स्टॉक: “चीनी 50 किलो जोड़ो”, “चीनी कितनी बची है?”\n• काम: “बिलाल को कहो कल लाहौर माल पहुँचाए”\n• पूरा: “बिलाल का काम हो गया”\n• रिपोर्ट: “आज का हिसाब”, “अली का हिसाब”, “कितने पैसे हैं?”\n• कर्मचारी: “बिलाल को जोड़ो, 0300 1234567”\n• भाषा: “उर्दू में जवाब दो”",
};

pub(super) static SKR: Words = Words {
    rupee: "روپے",
    sale: "وکری",
    expense: "خرچہ",
    received: "وصولی",
    paid: "ادائیگی",
    credit: "اُدھار",
    amount: "رقم",
    name: "ناں",
    detail: "تفصیل",
    task: "کم",
    assignee: "کیں کوں",
    due_date: "آخری تاریخ",
    phone: "نمبر",
    yes: "ہاں",
    no: "نہیں",
    save_q: "کیا ایہہ محفوظ کر ڈیواں؟",
    complete_q: "کیا ایہہ کم مکمل تھی گیا؟",
    add_emp_q: "کیا ایہہ ملازم شامل کر ڈیواں؟",
    say_yes_no: "بٹن دباؤ، یا بول کے ہاں یا نہیں آکھو۔",
    saved: "محفوظ تھی گیا ✅",
    cancelled: "منسوخ کر ڈتا",
    cash: "کیش",
    you_get: "گاہکاں کنوں گھننے ہن",
    you_give: "سپلائراں کوں ڈیونے ہن",
    owes_you: "{name} نے تُساں کوں {amount} ڈیونے ہن",
    you_owe: "تُساں {name} کوں {amount} ڈیونے ہن",
    settled: "{name}: حساب برابر ہے",
    ask_amount: "کتنی رقم؟ مہربانی کر تے رقم دسو۔",
    ask_name: "کیں گاہک یا سپلائر دا؟ ناں دسو۔",
    ask_assignee: "کیں ملازم کوں؟ ناں دسو۔",
    ask_task: "کم کیا ہے؟ بول تے دسو۔",
    ask_emp_name: "ملازم دا ناں کیا ہے؟",
    ask_emp_phone: "ملازم دا موبائل نمبر دسو، اک اک ہندسہ کر تے۔",
    ask_language: "کیہڑی زبان؟ اردو، پنجابی، پشتو، سندھی، سرائیکی، بلوچی، ہندی یا انگریزی دسو۔",
    choose: "کیہڑا؟ پورا ناں دسو:",
    didnt: "معاف کرو، سمجھ کائنی آئی۔ ول بول تے دسو۔",
    not_registered: "ایہہ نمبر رجسٹر کائنی۔ اپنے مالک کوں آکھو جو تُساں کوں شامل کرے۔",
    not_allowed: "معاف کرو، ایہہ کم صرف مالک کر سگدے ہن۔",
    nothing_confirm: "تصدیق دے واسطے کجھ کائنی۔",
    error: "کجھ گڑبڑ تھی گئی۔ ول کوشش کرو۔",
    lang_changed: "زبان سرائیکی کر ڈتی گئی۔",
    too_many: "تفصیل پوری کائنی تھی سگی۔ ول شروع کرو۔",
    no_employee: "{name} ناں دا کوئی ملازم کائنی۔ پہلے اونکوں شامل کرو۔",
    no_task: "او کم کائنی لبھا۔",
    no_open: "کوئی کھلا کم کائنی۔",
    party_unknown: "{name} دا کوئی ریکارڈ کائنی۔",
    task_assigned: "کم ڈے ڈتا ✅",
    notified_not: "{name} کوں پیغام کائنی ونج سگیا۔ اونکوں آپ دس ڈیو۔",
    task_notice: "{owner} ولوں نواں کم",
    task_done: "کم مکمل ✅",
    task_done_notice: "{who} کم مکمل کر ڈتا",
    employee_added: "{name} شامل تھی گئے ✅ ہُن او ایتھے وائس نوٹ گھل سگدے ہن۔",
    employee_taken: "ایہہ نمبر پہلے توں رجسٹر ہے۔",
    report_today: "اج دی رپورٹ",
    report_week: "پچھلے 7 ڈینہ",
    report_month: "ایں مہینے",
    profit: "منافع",
    tasks_open: "کھلے کم",
    tasks_overdue: "دیر تھی گئی",
    tasks_done: "مکمل",
    top_collect: "سب کنوں ودھ گھننے ہن",
    top_pay: "سب کنوں ودھ ڈیونے ہن",
    open_tasks_header: "کھلے کم",
    no_tasks: "کوئی کھلا کم کائنی",
    overdue_mark: "دیر",
    welcome: "آواز وچ جی آیاں نوں، {name}! 🎙️\nاپنی زبان وچ وائس نوٹ گھلو۔\nمثال: “علی کوں اڈھائی ہزار دا مال اُدھار ویچیا”۔\nکدی وی “مدد” آکھو۔",
    help: "تُساں ایہہ بول سگدے او:\n• وکری تے خرچہ: “علی کوں 10 کلو چینی 180 روپے کلو اُدھار ویچی”\n• وصولی: “علی کنوں ہزار روپے مل گئے”\n• اسٹاک: “چینی 50 کلو ودھاؤ”، “چینی کتنی بچی ہے؟”\n• کم: “بلال کوں آکھو کل لاہور مال پچاوے”\n• مکمل: “بلال دا کم تھی گیا”\n• رپورٹ: “اج دا حساب”، “علی دا حساب”، “کتنے پیسے ہن؟”\n• ملازم: “بلال کوں شامل کرو، 0300 1234567”\n• زبان: “اردو وچ جواب ڈیو”",
};

pub(super) static HI_INV: InvWords = InvWords {
    item: "चीज़",
    quantity: "मात्रा",
    rate: "रेट",
    stock_title: "स्टॉक",
    add: "जोड़ें",
    remove: "घटाएँ",
    set_to: "स्टॉक बराबर",
    current: "मौजूदा स्टॉक",
    in_stock: "उपलब्ध",
    out_of_stock: "खत्म",
    negative_stock: "⚠ {name}: रिकॉर्ड में स्टॉक कम था, अब {qty} है। कृपया अपना स्टॉक जाँचिए।",
    ask_item: "कौन सी चीज़? नाम बताइए।",
    ask_quantity: "कितनी मात्रा? संख्या बताइए।",
    ask_unit: "किस माप में: किलो, लीटर, पीस, पैकेट या दर्जन?",
    unit_mismatch: "{name} {unit} में गिना जाता है। कृपया मात्रा {unit} में बताइए।",
    product_unknown: "आपके स्टॉक में {name} नाम की कोई चीज़ नहीं है।",
    no_products: "आपकी स्टॉक सूची खाली है।",
    stock_updated: "स्टॉक अपडेट हो गया ✅",
};

pub(super) static SKR_INV: InvWords = InvWords {
    item: "چیز",
    quantity: "مقدار",
    rate: "ریٹ",
    stock_title: "اسٹاک",
    add: "ودھاؤ",
    remove: "گھٹاؤ",
    set_to: "اسٹاک برابر",
    current: "موجودہ اسٹاک",
    in_stock: "موجود",
    out_of_stock: "ختم",
    negative_stock: "⚠ {name}: ریکارڈ وچ اسٹاک گھٹ ہا، ہُن {qty} ہے۔ مہربانی کر تے اپنا اسٹاک چیک کرو۔",
    ask_item: "کیہڑی چیز؟ ناں دسو۔",
    ask_quantity: "کتنی مقدار؟ عدد دسو۔",
    ask_unit: "کیہڑی ماپ وچ: کلو، لیٹر، عدد، پیکٹ یا درجن؟",
    unit_mismatch: "{name} {unit} وچ گنی ویندی ہے۔ مہربانی کر تے مقدار {unit} وچ دسو۔",
    product_unknown: "تُساں دے اسٹاک وچ {name} ناں دی کوئی چیز کائنی۔",
    no_products: "تُساں دی اسٹاک لسٹ خالی ہے۔",
    stock_updated: "اسٹاک اپڈیٹ تھی گیا ✅",
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{parse_yes_no, Lang};

    fn tables() -> Vec<(&'static str, &'static Words, &'static InvWords)> {
        vec![("hi", &HI, &HI_INV), ("skr", &SKR, &SKR_INV)]
    }

    #[test]
    fn templates_keep_their_placeholders() {
        for (code, w, inv) in tables() {
            assert!(w.owes_you.contains("{name}") && w.owes_you.contains("{amount}"), "{code} owes_you");
            assert!(w.you_owe.contains("{name}") && w.you_owe.contains("{amount}"), "{code} you_owe");
            assert!(w.settled.contains("{name}"), "{code} settled");
            assert!(w.no_employee.contains("{name}"), "{code} no_employee");
            assert!(w.party_unknown.contains("{name}"), "{code} party_unknown");
            assert!(w.notified_not.contains("{name}"), "{code} notified_not");
            assert!(w.employee_added.contains("{name}"), "{code} employee_added");
            assert!(w.welcome.contains("{name}"), "{code} welcome");
            assert!(w.task_notice.contains("{owner}"), "{code} task_notice");
            assert!(w.task_done_notice.contains("{who}"), "{code} task_done_notice");
            assert!(inv.negative_stock.contains("{name}") && inv.negative_stock.contains("{qty}"), "{code} negative_stock");
            assert!(inv.unit_mismatch.contains("{name}") && inv.unit_mismatch.contains("{unit}"), "{code} unit_mismatch");
            assert!(inv.product_unknown.contains("{name}"), "{code} product_unknown");
        }
    }

    #[test]
    fn button_titles_fit_whatsapps_limit() {
        for (code, w, _) in tables() {
            assert!(w.yes.chars().count() <= 20, "{code} yes");
            assert!(w.no.chars().count() <= 20, "{code} no");
        }
    }

    #[test]
    fn texts_use_the_right_script() {
        // Guards against a terminal that mangled the pasted text into question marks.
        for text in [HI.yes, HI.no, HI.didnt, HI.welcome, HI.help, HI.rupee, HI_INV.ask_item] {
            assert!(
                text.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c)),
                "Hindi text has no Devanagari letters: {text}"
            );
        }
        for text in [SKR.yes, SKR.no, SKR.didnt, SKR.welcome, SKR.help, SKR.rupee, SKR_INV.ask_item] {
            assert!(
                text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)),
                "Saraiki text has no Arabic-script letters: {text}"
            );
        }
    }

    #[test]
    fn the_new_codes_map_to_languages() {
        assert_eq!(Lang::from_code("hi"), Lang::Hi);
        assert_eq!(Lang::from_code("skr"), Lang::Sk);
        // Balochi is answered in Urdu.
        assert_eq!(Lang::from_code("bal"), Lang::Ur);
        assert_eq!(Lang::Hi.code(), "hi");
        assert_eq!(Lang::Sk.code(), "skr");
    }

    #[test]
    fn neighbouring_languages_stand_in_for_saraiki_and_balochi() {
        assert!(languages_agree("ur", "ur"));
        assert!(languages_agree("hi", "hi"));
        assert!(languages_agree("skr", "pa"));
        assert!(languages_agree("skr", "sd"));
        assert!(!languages_agree("skr", "ps"));
        assert!(languages_agree("bal", "fa"));
        assert!(languages_agree("bal", "ps"));
        assert!(!languages_agree("ur", "pa"));
        assert!(!languages_agree("hi", "ur"));
    }

    #[test]
    fn saraiki_no_is_understood() {
        assert_eq!(parse_yes_no("کائنی"), Some(false));
    }
}