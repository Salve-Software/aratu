//! Checks that each language says each word, and writes a function for each of them.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{Error, Ident, LitStr, Visibility};

use crate::input::{Input, Said, Translation, Value, Word};
use crate::manifest::Manifest;
use crate::plurals::{Form, Kind, NAMES, Rule};
use crate::text::{MOST_VALUES, Text};

const NONE: Form = Form {
    name: "zero",
    numbers: "0",
    kind: Kind::OneNumber,
};
const ONE: Form = Form {
    name: "one",
    numbers: "1",
    kind: Kind::OneNumber,
};
const NONE_AND_ONE: &str = "0 and 1";

#[derive(Default)]
struct Problems(Option<Error>);

impl Problems {
    fn add(&mut self, problem: Error) {
        match &mut self.0 {
            Some(all) => all.combine(problem),
            None => self.0 = Some(problem),
        }
    }

    fn tell(&mut self, span: Span, told: String) {
        self.add(Error::new(span, told));
    }
}

// All that is said in one language, one text after the other.
struct Edition {
    language: String,
    rule: &'static Rule,
    letters: String,
    starts: Vec<u32>,
}

impl Edition {
    fn of(language: String) -> Self {
        Self {
            rule: Rule::of(&language),
            language,
            letters: String::new(),
            starts: vec![0],
        }
    }

    fn add(&mut self, text: &str) {
        self.letters.push_str(text);
        self.starts.push(self.letters.len() as u32);
    }

    fn is_in(&self, language: &str) -> bool {
        self.language.eq_ignore_ascii_case(language)
    }
}

pub(crate) fn words(input: &Input, manifest: &Manifest) -> TokenStream {
    let mut problems = Problems::default();
    let languages = languages_of(input, manifest, &mut problems);
    let mut editions: Vec<_> = languages.into_iter().map(Edition::of).collect();
    let root = &input.root;
    let first = input.words.first().map(|word| word.name.to_string());
    let store = format_ident!("WORDS_FROM_{}", first.unwrap_or_default().to_uppercase());
    let mut functions = Vec::new();
    let mut at = 0;
    for word in &input.words {
        check_languages(word, &editions, &mut problems);
        add_to(&mut editions, word, &mut problems);
        functions.push(function(word, (root, &store), at));
        at += if word.is_counted() { NAMES.len() } else { 1 };
    }
    let problems = problems.0.map(Error::into_compile_error);
    let follows = manifest.followed();
    let languages = editions.iter().map(|edition| &edition.language);
    let texts = editions.iter().map(|edition| {
        let (letters, starts) = (&edition.letters, &edition.starts);
        let plural = Ident::new(edition.rule.function, Span::call_site());
        quote!(#root::Translation {
            letters: #letters,
            starts: &[#(#starts),*],
            plural: #root::plurals::#plural,
        })
    });
    quote! {
        #problems
        #follows
        static #store: #root::Translations = #root::Translations {
            languages: &[#(#languages),*],
            texts: &[#(#texts),*],
        };
        #(#functions)*
    }
}

fn languages_of(input: &Input, manifest: &Manifest, problems: &mut Problems) -> Vec<String> {
    if !input.languages_of_test.is_empty() {
        return input.languages_of_test.clone();
    }
    manifest.languages().unwrap_or_else(|problem| {
        problems.add(problem);
        let said = input.words.iter().flat_map(|word| &word.translations);
        let mut said: Vec<_> = said.map(|said| said.language.clone()).collect();
        said.sort_unstable();
        said.dedup();
        said
    })
}

fn function(word: &Word, (root, store): (&TokenStream, &Ident), at: usize) -> TokenStream {
    let (attributes, name) = (&word.attributes, &word.name);
    let visibility = match &word.visibility {
        Visibility::Inherited => quote!(pub(crate)),
        own => quote!(#own),
    };
    let names: Vec<_> = word.values.iter().map(|value| &value.name).collect();
    let values = word.values.iter().enumerate().map(|(place, value)| {
        let name = &value.name;
        match &value.kind {
            _ if value.is_span => quote!(#name: #root::Span),
            Some(kind) => quote!(#name: #kind),
            None if place == 0 && word.is_counted() => quote!(#name: impl #root::Count),
            None => quote!(#name: impl #root::Words),
        }
    });
    let head = quote!(#(#attributes)* #visibility fn #name(#(#values),*));
    if word.has_spans() {
        let (count, others) = match word.values.split_first().filter(|_| word.is_counted()) {
            Some((Value { name, .. }, others)) => {
                (quote!(Some(#root::Count::count(#name))), others)
            }
            None => (quote!(None), &word.values[..]),
        };
        let spans = others.iter().map(|Value { name, is_span, .. }| {
            if *is_span {
                quote!(#name)
            } else {
                quote!(#root::span(#root::Words::into_words(#name)))
            }
        });
        return quote! {
            #head -> ::std::vec::Vec<#root::Span> {
                #store.with_spans(#at, #count, [#(#spans),*])
            }
        };
    }
    match names.split_first() {
        None => quote!(#head -> &'static str { #store.text(#at) }),
        Some((count, others)) if word.is_counted() => quote! {
            #head -> ::std::string::String {
                #store.counted(#at, #root::Count::count(#count), &[#(&#others),*])
            }
        },
        Some(_) => quote! {
            #head -> ::std::string::String { #store.with_values(#at, &[#(&#names),*]) }
        },
    }
}

fn check_languages(word: &Word, editions: &[Edition], problems: &mut Problems) {
    let name = &word.name;
    if let Some(problem) = &word.problem {
        return problems.add(problem.clone());
    }
    if let Some(more) = word.values.get(MOST_VALUES) {
        let told = format!("a word has at most {MOST_VALUES} values");
        problems.tell(more.name.span(), told);
    }
    if word.is_counted() && word.values.is_empty() {
        let told =
            format!("`{name}` says how many there are, and needs to know it: `{name}(count)`");
        problems.tell(name.span(), told);
    }
    for (at, said) in word.translations.iter().enumerate() {
        let language = &said.language;
        let is_same = |before: &Translation| before.language.eq_ignore_ascii_case(language);
        if !editions.iter().any(|edition| edition.is_in(language)) {
            let all: Vec<_> = editions.iter().map(|edition| &*edition.language).collect();
            let all = all.join(", ");
            let told = format!("`{language}` is none of the `languages` in Cargo.toml: {all}");
            problems.tell(said.span, told);
        } else if word.translations[..at].iter().any(is_same) {
            let told = format!("`{name}` is said in `{language}` already");
            problems.tell(said.span, told);
        }
    }
    for edition in editions {
        if word.said_in(edition).is_none() {
            let language = &edition.language;
            let told = format!(
                "`{name}` is not said in `{language}`, one of the `languages` in Cargo.toml: add \
                 `{language}: \"…\"`"
            );
            problems.tell(name.span(), told);
        }
    }
}

fn add_to(editions: &mut [Edition], word: &Word, problems: &mut Problems) {
    let values: Vec<_> = (word.values.iter().take(MOST_VALUES))
        .map(|value| value.name.to_string())
        .collect();
    let can_be_read = !(word.is_counted() && values.is_empty());
    for edition in editions {
        let said = word.said_in(edition).filter(|_| can_be_read);
        let mut reader = Reader {
            name: &word.name,
            values: &values,
            has_spans: word.has_spans(),
            edition,
            problems,
        };
        if word.is_counted() {
            let forms = said.map(|said| reader.forms(said)).unwrap_or_default();
            for form in &forms {
                edition.add(form);
            }
        } else {
            let text = match said {
                Some(Said::Always(text)) => reader.text(text, None),
                _ => String::new(),
            };
            edition.add(&text);
        }
    }
}

impl Word {
    fn is_counted(&self) -> bool {
        let by_count = |said: &Translation| matches!(said.said, Said::ByCount(..));
        self.translations.iter().any(by_count)
    }

    fn has_spans(&self) -> bool {
        self.values.iter().any(|value| value.is_span)
    }

    fn said_in(&self, edition: &Edition) -> Option<&Said> {
        let mut said = self.translations.iter();
        let said = said.find(|said| edition.is_in(&said.language));
        said.map(|said| &said.said)
    }
}

// Reads what a word is in one language.
struct Reader<'a> {
    name: &'a Ident,
    values: &'a [String],
    has_spans: bool,
    edition: &'a Edition,
    problems: &'a mut Problems,
}

impl Reader<'_> {
    fn text(&mut self, text: &LitStr, form: Option<&Form>) -> String {
        let read = match Text::read(text, self.values) {
            Ok(read) => read,
            Err(problem) => {
                self.problems.add(problem);
                return String::new();
            }
        };
        let is_for_one = form.is_some_and(|form| form.kind == Kind::OneNumber);
        let is_missed = |place: &&usize| **place > 0 || !is_for_one;
        if let Some(&place) = read.unused_values.iter().find(is_missed) {
            let (value, language) = (&self.values[place], &self.edition.language);
            let told = match form.filter(|_| place == 0) {
                Some(Form { name, numbers, .. }) => format!(
                    "`{{{value}}}` is left out here, but `{name}` is for {numbers} in `{language}`"
                ),
                None => format!("`{{{value}}}` is left out here, so nobody would see that value"),
            };
            self.problems.tell(text.span(), told);
        }
        let is_twice = |place: &usize| {
            let mark = char::from(*place as u8 + 1);
            read.letters.matches(mark).count() > 1
        };
        let mut places = 0..self.values.len();
        if let Some(place) = places.find(is_twice).filter(|_| self.has_spans) {
            let told = format!(
                "`{{{}}}` is twice in this text, and beside a `Span` each value is shown once",
                self.values[place]
            );
            self.problems.tell(text.span(), told);
        }
        read.letters
    }

    fn forms(&mut self, said: &Said) -> [String; NAMES.len()] {
        let mut forms = Default::default();
        let (name, rule, language) = (self.name, self.edition.rule, &self.edition.language);
        match said {
            Said::ByCount(span, given) => self.each_form(*span, given, &mut forms),
            Said::Always(text) if rule.has_one_form() => {
                forms[NAMES.len() - 1] = self.text(text, rule.forms.first());
            }
            Said::Always(text) => {
                let needed = rule.needed().map(|form| format!("{}: \"…\"", form.name));
                let needed = needed.collect::<Vec<_>>().join(", ");
                let told = format!(
                    "`{name}` is counted, and `{language}` says that in several forms: \
                     `{language}: {{ {needed} }}`"
                );
                self.problems.tell(text.span(), told);
            }
        }
        forms
    }

    fn each_form(
        &mut self,
        span: Span,
        given: &[(Ident, LitStr)],
        forms: &mut [String; NAMES.len()],
    ) {
        let (rule, language) = (self.edition.rule, &self.edition.language);
        let is_given = |wanted: &str| given.iter().any(|(name, _)| name == wanted);
        for (at, (name, text)) in given.iter().enumerate() {
            let own = rule.form(&name.to_string());
            let Some(form) = own.or((name == NONE.name).then_some(&NONE)) else {
                let has = rule.forms.iter().map(|form| format!("`{}`", form.name));
                let has = has.collect::<Vec<_>>().join(", ");
                let told =
                    format!("`{language}` has no form `{name}`, but {has}, and `zero` for none");
                self.problems.tell(name.span(), told);
                continue;
            };
            if given[..at].iter().any(|(before, _)| before == name) {
                self.problems
                    .tell(name.span(), format!("`{name}` is here already"));
            }
            let is_for_one = is_given(NONE.name) && form.numbers == NONE_AND_ONE;
            let form = if is_for_one { &ONE } else { form };
            let read = self.text(text, Some(form));
            let place = NAMES.iter().position(|name| *name == form.name);
            if let Some(place) = place.filter(|_| form.kind != Kind::Fractions) {
                forms[place] = read;
            }
        }
        for form in rule.needed().filter(|form| !is_given(form.name)) {
            let (name, numbers) = (form.name, form.numbers);
            let told = format!("`{language}` needs `{name}: \"…\"` too, for {numbers}");
            self.problems.tell(span, told);
        }
    }
}
