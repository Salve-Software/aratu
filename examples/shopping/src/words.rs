//! What the app says, in each of the languages that `Cargo.toml` names.

aratu::words! {
    shopping { en: "Shopping", ar: "التسوق" }
    settings { en: "Settings", ar: "الإعدادات" }
    add_an_item { en: "Add an item", ar: "أضف عنصرًا" }
    to_buy(count) {
        en: { zero: "Nothing to buy", one: "{count} to buy", other: "{count} to buy" },
        ar: {
            zero: "لا شيء للشراء",
            one: "عنصر واحد للشراء",
            two: "عنصران للشراء",
            few: "{count} عناصر للشراء",
            many: "{count} عنصرًا للشراء",
            other: "{count} عنصر للشراء",
        },
    }
    several(count, name) { en: "{count} × {name}", ar: "{count} × {name}" }

    edit { en: "Edit", ar: "تعديل" }
    item { en: "Item", ar: "العنصر" }
    name { en: "Name", ar: "الاسم" }
    how_many { en: "How many", ar: "الكمية" }
    remove { en: "Remove", ar: "إزالة" }

    hide_what_is_bought { en: "Hide what is bought", ar: "إخفاء ما تم شراؤه" }
    import_a_list { en: "Import a list", ar: "استيراد قائمة" }
    a_list_of_names {
        en: r#"A JSON list of names, like ["Milk", "Bread"]"#,
        ar: r#"قائمة أسماء بصيغة JSON، مثل ["حليب", "خبز"]"#,
    }
    import { en: "Import", ar: "استيراد" }
    items_added(count) {
        en: { one: "{count} item added", other: "{count} items added" },
        ar: {
            zero: "لم يُضف أي عنصر",
            one: "أُضيف عنصر واحد",
            two: "أُضيف عنصران",
            few: "أُضيفت {count} عناصر",
            many: "أُضيف {count} عنصرًا",
            other: "أُضيف {count} عنصر",
        },
    }
}
