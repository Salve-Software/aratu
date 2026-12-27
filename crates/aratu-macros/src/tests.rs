use proc_macro2::{TokenStream, TokenTree};

use crate::input::Input;
use crate::manifest::Manifest;
use crate::output;

fn written(languages: &str, words: &str) -> TokenStream {
    let input = format!("(aratu) ({languages}) {words}");
    let input: Input = syn::parse_str(&input).unwrap_or_else(|error| panic!("{error}: {words}"));
    output::words(&input, &Manifest::of_this_crate())
}

fn collect_problems(tokens: TokenStream, told: &mut Vec<String>) {
    let mut is_problem = false;
    for token in tokens {
        match token {
            TokenTree::Ident(name) if name == "compile_error" => is_problem = true,
            TokenTree::Group(group) if is_problem => {
                let text = syn::parse2::<syn::LitStr>(group.stream()).expect("what is wrong");
                told.push(text.value());
                is_problem = false;
            }
            TokenTree::Group(group) => collect_problems(group.stream(), told),
            _ => {}
        }
    }
}

fn problems(languages: &str, words: &str) -> Vec<String> {
    let mut told = Vec::new();
    collect_problems(written(languages, words), &mut told);
    told
}

const TWO: &str = r#""en", "pt-BR""#;

#[test]
fn words_that_each_language_says_have_no_problem() {
    let words = r#"
        #[must_use]
        shopping { en: "Shopping", pt-BR: "Compras" }
        bought(done, all) { "pt-BR": "{done} de {all}", en: "{all}: {done}" },
        pub books(count, shelf) {
            en: { zero: "No books in {shelf}", one: "One book in {shelf}", other: "{count} in {shelf}" },
            pt_BR: {
                zero: "Nenhum livro em {shelf}",
                one: "Um livro em {shelf}",
                other: "{count} livros em {shelf}",
            },
        }
    "#;
    assert_eq!(problems(TWO, words), [""; 0]);
    let code = written(TWO, words).to_string();
    for part in [
        "pub (crate) fn shopping () -> & 'static str",
        "pub (crate) fn bought (done : impl aratu :: Words , all : impl aratu :: Words)",
        "pub fn books (count : impl aratu :: Count , shelf : impl aratu :: Words)",
        r#"letters : "Shopping\u{2}: \u{1}No books in \u{2}One book"#,
    ] {
        assert!(code.contains(part), "{part}\n{code}");
    }
}

#[test]
fn a_language_that_lacks_a_word_is_told_with_what_to_write() {
    let told = problems(
        TWO,
        r#"save { en: "Save" } add { pt-BR: "Somar", en: "Add" }"#,
    );
    let expected = "`save` is not said in `pt-BR`, one of the `languages` in Cargo.toml: add \
                    `pt-BR: \"…\"`";
    assert_eq!(told, [expected]);
}

#[test]
fn a_language_that_the_app_does_not_have_is_told() {
    let told = problems(
        TWO,
        r#"save { en: "Save", pt-BR: "Salvar", fr: "Enregistrer", en: "Keep" }"#,
    );
    let expected = [
        "`fr` is none of the `languages` in Cargo.toml: en, pt-BR",
        "`save` is said in `en` already",
    ];
    assert_eq!(told, expected);
}

#[test]
fn a_value_that_one_language_leaves_out_is_told() {
    let words = r#"bought(done, all) { en: "{done} of {all}", pt-BR: "{done} comprados" }"#;
    let expected = "`{all}` is left out here, so nobody would see that value";
    assert_eq!(problems(TWO, words), [expected]);
    let told = problems(TWO, r#"bought { en: "{done} of 3", pt-BR: "Comprado" }"#);
    assert!(told[0].contains("as in `bought(done)"), "{told:?}");
}

#[test]
fn a_word_with_a_span_in_it_is_made_of_spans() {
    let words = r#"
        accept(name, terms: Span) { en: "{name}, read the {terms}", pt-BR: "{name}, leia os {terms}" }
        books(count, shelf: aratu::Span) {
            en: { one: "One in {shelf}", other: "{count} in {shelf}" },
            pt-BR: { zero: "Nada em {shelf}", one: "Um em {shelf}", other: "{count} em {shelf}" },
        }
    "#;
    assert_eq!(problems(TWO, words), [""; 0]);
    let code = written(TWO, words).to_string();
    for part in [
        "fn accept (name : impl aratu :: Words , terms : aratu :: Span) -> :: std :: vec :: Vec < aratu :: Span >",
        "with_spans (0usize , None , [aratu :: span (aratu :: Words :: into_words (name)) , terms])",
        "with_spans (1usize , Some (aratu :: Count :: count (count)) , [shelf])",
    ] {
        assert!(code.contains(part), "{part}\n{code}");
    }
}

#[test]
fn a_value_beside_a_span_is_shown_once() {
    let words = r#"accept(terms: Span) { en: "{terms}: {terms}", pt-BR: "{terms}" }"#;
    let told = "`{terms}` is twice in this text, and beside a `Span` each value is shown once";
    assert_eq!(problems(TWO, words), [told]);
}

#[test]
fn a_form_that_a_language_lacks_is_told_with_its_numbers() {
    let words = r#"books(count) {
        en: { other: "{count} books" },
        ru: { one: "{count} книга", other: "{count} книги" },
        ar: { zero: "لا كتب", one: "كتاب", two: "كتابان", few: "{count} كتب", other: "{count} كتاب" },
        ja: "{count}冊",
    }"#;
    let expected = [
        "`en` needs `one: \"…\"` too, for 1",
        "`ru` needs `few: \"…\"` too, for 2, 3, 4, 22",
        "`ru` needs `many: \"…\"` too, for 0, 5, 11, 20",
        "`ar` needs `many: \"…\"` too, for 11 to 99, 111",
    ];
    assert_eq!(problems(r#""en", "ru", "ar", "ja""#, words), expected);
}

#[test]
fn a_form_for_many_numbers_shows_them() {
    let words = r#"books(count) {
        en: { one: "One book", other: "Many books" },
        ru: { one: "Одна книга", few: "{count} книги", many: "{count} книг", other: "Книг: {count}" },
        fr: { one: "Un livre", other: "{count} livres" },
    }"#;
    let expected = [
        "`{count}` is left out here, but `other` is for all other numbers in `en`",
        "`{count}` is left out here, but `one` is for 1, 21, 31, 101 in `ru`",
        "`{count}` is left out here, but `one` is for 0 and 1 in `fr`",
    ];
    assert_eq!(problems(r#""en", "ru", "fr""#, words), expected);
    let words = r#"books(count) {
        fr: { zero: "Aucun livre", one: "Un livre", other: "{count} livres" },
    }"#;
    assert_eq!(
        problems(r#""fr""#, words),
        [""; 0],
        "it is for 1 alone then"
    );
}

#[test]
fn a_form_that_a_language_does_not_have_is_told() {
    let words =
        r#"books(count) { en: { one: "One", two: "Two", plural: "{count}", other: "{count}" } }"#;
    let expected = [
        "`en` has no form `two`, but `one`, `other`, and `zero` for none",
        "`en` has no form `plural`, but `one`, `other`, and `zero` for none",
    ];
    assert_eq!(problems(r#""en""#, words), expected);
}

#[test]
fn what_is_counted_is_so_in_each_language() {
    let words = r#"books(count) {
        en: { one: "One book", other: "{count} books" },
        pt-BR: "{count} livros",
    }"#;
    let told = "`books` is counted, and `pt-BR` says that in several forms: `pt-BR: { one: \"…\", \
                other: \"…\" }`";
    assert_eq!(problems(TWO, words), [told]);
    let words =
        r#"books { en: { one: "One book", other: "Books" }, pt-BR: { one: "a", other: "b" } }"#;
    let told = "`books` says how many there are, and needs to know it: `books(count)`";
    assert_eq!(problems(TWO, words), [told]);
}

#[test]
fn a_mistake_in_one_word_leaves_the_functions_of_all() {
    let words = r#"save { en "Save" } add(name) { en: "Add {name}", pt-BR: "Somar {name}" }"#;
    assert_eq!(problems(TWO, words).len(), 1);
    let code = written(TWO, words).to_string();
    assert!(code.contains("fn save ()") && code.contains("fn add (name"));
}
