use crate::{
    Config, Date, Headless, Locale, background, column, locale, number, rich, run, signal, span,
    spawn, text, write_words,
};

write_words! { (crate) ("en", "pt-BR", "ru", "ar")
    save { en: "Save", pt-BR: "Salvar", ru: "Сохранить", ar: "حفظ" }
    bought(done, all) {
        en: "{done} of {all}",
        pt-BR: "{done} de {all}",
        ru: "{done} из {all}",
        ar: "{done} من {all}",
    }
    books(count, shelf) {
        en: { zero: "Nothing in {shelf}", one: "One book in {shelf}", other: "{count} books in {shelf}" },
        pt-BR: { one: "{count} livro em {shelf}", other: "{count} livros em {shelf}" },
        ru: { one: "{shelf}: {count} книга", few: "{shelf}: {count} книги", many: "{shelf}: {count} книг" },
        ar: {
            zero: "{shelf}: لا كتب",
            one: "{shelf}: كتاب واحد",
            two: "{shelf}: كتابان",
            few: "{shelf}: {count} كتب",
            many: "{shelf}: {count} كتابًا",
            other: "{shelf}: {count} كتاب",
        },
    }
    lent(count, shelf: Span, name) {
        en: { one: "{name} has one from {shelf}", other: "{name} has {count} from {shelf}" },
        pt-BR: {
            zero: "Nada de {shelf} está com {name}",
            one: "Um de {shelf} está com {name}",
            other: "{count} de {shelf} estão com {name}",
        },
        ru: {
            one: "{shelf}, {name}: {count}",
            few: "{shelf}, {name}: {count}",
            many: "{shelf}, {name}: {count}",
        },
        ar: {
            zero: "{name}: {count} من {shelf}",
            one: "{name}: {count} من {shelf}",
            two: "{name}: {count} من {shelf}",
            few: "{name}: {count} من {shelf}",
            many: "{name}: {count} من {shelf}",
            other: "{name}: {count} من {shelf}",
        },
    }
}

mod of_another_crate {
    use crate::write_words;

    write_words! { (crate) ("en", "de")
        close { en: "Close", de: "Schließen" }
    }
}

fn opened_in(tag: &str) -> Headless {
    Headless::set_locale(tag);
    let left = signal(2_u32);
    Headless::new(400.0, 400.0, 1.0, move || {
        column()
            .child(text(save()))
            .child(text(save))
            .child(text(bought(3, "10")))
            .child(text(move || books(left.get(), "A")).on_tap(move || left.set(5)))
    })
}

#[test]
fn an_app_says_its_words_in_the_language_of_its_user() {
    let mut app = opened_in("en-GB");
    assert_eq!(app.read(), ["Save", "Save", "3 of 10", "2 books in A"]);
    app.tap("2 books");
    assert!(app.find("5 books in A").is_some());
    drop(app);
    let app = opened_in("pt-PT");
    assert_eq!(app.read(), ["Salvar", "Salvar", "3 de 10", "2 livros em A"]);
    drop(app);
    assert_eq!(opened_in("fr").read()[0], "Save", "it has no French");
}

#[test]
#[cfg_attr(
    not(target_vendor = "apple"),
    ignore = "it is about what an iPhone does itself"
)]
fn what_is_counted_has_the_form_of_its_number() {
    let forms = |tag: &str, counts: &[u64]| -> Vec<String> {
        let _app = opened_in(tag);
        counts.iter().map(|count| books(*count, "№ 1")).collect()
    };
    assert_eq!(
        forms("en", &[0, 1, 21]),
        ["Nothing in № 1", "One book in № 1", "21 books in № 1"]
    );
    assert_eq!(
        forms("pt-BR", &[0, 1_000_000]),
        ["0 livro em № 1", "1.000.000 livros em № 1"]
    );
    assert_eq!(
        forms("ru", &[21, 3, 11]),
        ["№ 1: 21 книга", "№ 1: 3 книги", "№ 1: 11 книг"]
    );
    let arabic = forms("ar", &[0, 1, 2, 3, 11, 100]);
    let endings = [
        "لا كتب",
        "كتاب واحد",
        "كتابان",
        "3 كتب",
        "11 كتابًا",
        "100 كتاب",
    ];
    for (said, ending) in arabic.iter().zip(endings) {
        assert!(said.ends_with(ending), "{said}");
    }
}

#[test]
fn what_is_below_nothing_is_counted_too() {
    let _app = opened_in("en");
    assert_eq!(books(-1, "A"), "One book in A");
    assert_eq!(books(-3_i8, "A"), "-3 books in A");
    assert!(books(u128::MAX, "A").ends_with(" books in A"));
}

#[test]
fn a_value_that_runs_the_other_way_is_set_apart() {
    let _app = opened_in("ar");
    assert_eq!(bought("C++", 3), "\u{2068}C++\u{2069} من 3");
    drop(opened_in("en"));
    Headless::set_locale("en");
    let _app = opened_in("en");
    assert_eq!(bought("دانا", "Ana"), "\u{2068}دانا\u{2069} of Ana");
}

#[test]
fn a_value_with_a_style_of_its_own_stands_where_its_language_has_it() {
    let taps = signal(0);
    let count = signal(2);
    for (tag, sentences) in [
        (
            "en",
            ["Ana has 2 from the hall", "Ana has one from the hall"],
        ),
        (
            "pt-BR",
            ["2 de the hall estão com Ana", "Um de the hall está com Ana"],
        ),
    ] {
        Headless::set_locale(tag);
        count.set(2);
        let mut app = Headless::new(400.0, 100.0, 1.0, move || {
            let shelf = move || span("the hall").on_tap(move || taps.update(|taps| *taps += 1));
            rich(move || lent(count.get(), shelf(), "Ana"))
        });
        assert!(app.find(sentences[0]).is_some(), "{:?}", app.read());
        app.tap("the hall");
        count.set(1);
        app.settle();
        assert!(app.find(sentences[1]).is_some(), "{:?}", app.read());
    }
    assert_eq!(taps.get(), 2);
}

#[test]
fn days_are_in_the_language_of_the_app_and_not_of_the_phone() {
    Headless::set_locale(Locale {
        first_weekday: 6,
        ..Locale::from("de-DE")
    });
    let _app = Headless::new(400.0, 400.0, 1.0, || text(locale().tag));
    assert_eq!(locale().tag, "de-DE", "the app did not tell its languages");
    assert_eq!(save(), "Save");
    assert_eq!((locale().tag, locale().first_weekday), ("en-DE".into(), 6));
    assert_eq!(of_another_crate::close(), "Schließen", "it has other ones");
    assert_eq!(save(), "Save");
}

#[test]
fn what_works_on_another_thread_speaks_the_language_of_the_app() {
    let said = signal(Vec::new());
    for tag in ["pt-BR", "en", "ar-EG"] {
        Headless::set_locale(tag);
        let mut app = Headless::new(400.0, 400.0, 1.0, move || {
            spawn(async move {
                let work = || format!("{} {}", save(), Date::today().written("MMMM"));
                let made = background(work).await;
                said.update(|said| said.push(made));
            });
            text(save())
        });
        app.settle();
    }
    let [portuguese, english, arabic] = &said.get()[..] else {
        panic!("{:?}", said.get());
    };
    assert!(portuguese.starts_with("Salvar "), "{portuguese}");
    assert!(english.starts_with("Save "), "{english}");
    assert!(arabic.starts_with("حفظ "), "{arabic}");
}

#[test]
fn a_test_that_opens_no_app_says_words_in_english() {
    assert_eq!((save(), books(2, "A")), ("Save", "2 books in A".into()));
    assert_eq!(number(1_234.5, 1), "1,234.5");
}

#[test]
fn an_app_tells_its_languages_before_it_says_a_word() {
    let open = |languages| {
        let config = Config {
            languages,
            ..Config::default()
        };
        run(config, || text(locale().tag))
    };
    Headless::set_locale("de-DE");
    assert_eq!(Headless::launch(|| open(&[])).read(), ["de-DE"]);
    assert_eq!(Headless::launch(|| open(&["ar", "en"])).read(), ["ar-DE"]);
    assert_eq!(Headless::launch(|| open(&["en", "de"])).read(), ["de-DE"]);
}
