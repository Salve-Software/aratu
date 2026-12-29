# ADR-0126: The words of an app, checked in each language

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.0

---

## Context

`locale()` told an app the language of its user, and the words of the framework were in 21 languages
(ADR-0122). An app had to find its own way for its own words. Days, prices and numbers were put together
with `format!`, as in `format!("{} {}", month, day)`, which is wrong in half of the languages. The settings of iOS and Android, where a user chooses a language for
each app, offered none.

A translation is quickly made today, by a service or a model, and quickly has a word left out, or a value in
it, which nobody notices. So the compiler has to find that. What an app says is read where a frame
is made, as in a row of a list that is flung, so it may not be looked up, and no file is opened when the
app starts.

## Decision

**A word is a function, and its languages stand side by side.** `aratu::words!` in `src/words.rs` has
`bought(done, all) { en: "{done} of {all}", pt: "{done} de {all}" }`, and `words::bought(3, 10)` returns
it in the language of the user. Who adds a word sees all of its languages, and who adds a language finds
what lacks it by compiling.

**What is missing does not compile**: a word that one language lacks, a value that a text leaves out or
does not know, and a plural that a language needs. The message says which numbers it is for: "`ru` needs
`few: "…"` too, for 2, 3, 4, 22". A value that is a `Span`, for a link in the middle of a sentence, may
be in a text once.

**The plurals are the rules of CLDR, written by hand** as 27 functions, of which the macro takes the one
of each language. `zero` is allowed in each, for "Nothing to buy".

**For each language there is one text with all of its letters, and where each word starts.** The
languages of the app are compared with those of its user once. A word is then two reads of an array and
a part of a text. Nothing is allocated for one without values, and one that is not shown costs its
letters in the binary.

**The languages of an app are said once**, as `languages = ["en", "pt"]` in its `Cargo.toml`. The macro
reads them there, `aratu build` writes `CFBundleLocalizations` and `locales_config.xml`, and
`languages!()` gives them to `Config`. The name of the app, and why it asks for a permission, may be a
table with a text for each: `name = { en = "Shopping", pt = "Compras" }`.

**The best language is the first of the user's that the app has**, in the order of the settings. One in
another region will do (`pt-PT` for `pt-BR`), and one in another script only after all others. That is
what `Bundle` of Apple does. The region stays that of the user: an app in English writes prices on a
German phone as `en-DE`.

**A value whose letters run the other way is set apart** by the isolates of Unicode, as a name in Latin
letters in a sentence in Arabic. Else its brackets and the words around it change places.

**Days, numbers and money come from the system once, and are filled in by Rust.** The system turns
`EEEE d MMMM` into the pattern of the language (`dateFormatFromTemplate`, `getBestDateTimePattern`).
Three numbers that it writes tell the signs, the groups and the digits. From then on no call leaves Rust,
so a row that is flung waits for no formatter of the system. A test writes English that is in the code,
so that it says the same on each computer.

## Alternatives Considered

- **A file for each language**, as `strings.xml`, `.arb`, `.xcstrings` and Fluent have it. It is right
  where translators work with tools that know the format. A developer has to open as many files as there are
  languages for one word, and what differs between them shows when the app runs: a symbol that a string
  catalog of Apple generates shows its key where a translation is missing, Compose takes any number of
  arguments of any type (`vararg formatArgs: Any`), and Flutter writes what was not translated to a file
  only if it is asked to.
- **`rust-i18n`.** Its `t!("key", name = …)` looks a text up by its key when it runs, and an unknown key
  is what is shown.
- **`i18n-embed-fl`.** `fl!` checks the name of a message and of its values as the app is compiled, but
  only against the language that the others fall back on.
- **`leptos_i18n`** checks each language as this does, and is made for `leptos`.
- **ICU for plurals and dates.** The crates of ICU4X have data for each language in the binary, and the
  systems have it already. The 27 rules are 285 lines, and were compared with the ICU of macOS: 221
  languages with 1,320 numbers each, 291,720 answers, and none differs.
- **A `match` on the count in the app.** Everybody writes `if count == 1`, which is right in English and
  wrong in Russian, Polish and Arabic.
- **The languages in the code** and not in `Cargo.toml`. `aratu build` would have to compile the app and
  run it to know them.

## Consequences

### Positive

- A language is added by compiling until nothing is missing.
- What a user sees when choosing a language for the app is right without a file for each system.
- A new app has `languages = ["en"]`: before, one in English wrote its days in German on the phone of a
  German.

### Negative

- All languages are in the binary of every user. A thousand words of 20 letters are 20 kB for each
  language, and no store leaves out those that a phone does not need.
- `src/words.rs` is long with ten languages. **Mitigation:** an app may have several `words!`, as one for
  each screen.
- Each app builds one crate more, `aratu-macros`: 1.3 s on a MacBook M4 with nothing else to build. `syn`
  and `quote`, which it needs, were built already for `serde` and `thiserror`.
- Dates are of the Gregorian calendar, with the years of the Buddhist one in Thai. A user in Iran or
  Saudi Arabia who chose another calendar in the settings does not see it.
- An app does not change its language while it runs: Android opens it again, and iOS ends it. There is no
  function to change it from inside of the app, which has a place in the settings of iOS and of Android
  13 and later. On Android 11 and 12 the app follows the phone.
- `text(5)` writes the digits of Rust in each language, and `number(5, 0)` those of the user.

## Prior Art

- [Plural rules of CLDR](https://cldr.unicode.org/index/cldr-spec/plural-rules): which form a
  language has for each number.
- [Generated symbols of a string catalog](https://developer.apple.com/forums/thread/815229),
  [`pluralStringResource`](https://developer.android.com/reference/kotlin/androidx/compose/ui/res/pluralStringResource.composable)
  in Compose, [Internationalizing Flutter apps](https://docs.flutter.dev/ui/internationalization)
  and [`fl!`](https://docs.rs/i18n-embed-fl/0.10.0/src/i18n_embed_fl/lib.rs.html) in Rust, whose
  limits are in the alternatives above.

## References

- ADR-0122: words of the framework in one table
- ADR-0127: from right to left
- ADR-0132: the clock of the user
- `crates/aratu-macros`, `crates/aratu-ui/src/language`, `crates/aratu-ui/src/written`
