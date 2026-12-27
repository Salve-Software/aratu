//! The languages that the `Cargo.toml` of an app has, in the one place where they are said.

use std::path::PathBuf;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::Error;

const KEY: &str = "package.metadata.aratu.languages";

pub(crate) struct Manifest {
    file: PathBuf,
    text: String,
}

impl Manifest {
    pub(crate) fn of_this_crate() -> Self {
        let folder = std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default();
        let file = PathBuf::from(folder).join("Cargo.toml");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        Self { file, text }
    }

    pub(crate) fn languages(&self) -> syn::Result<Vec<String>> {
        let languages = value_of(KEY, &self.text).map(|value| texts_in(&value));
        let languages = languages.unwrap_or_default();
        let odd = languages.iter().find(|tag| !is_tag(tag));
        let told = match odd {
            Some(odd) => format!(
                "`{odd}` in the `languages` of Cargo.toml is no language: one is written as `en`, \
                 `pt-BR` or `zh-Hant`"
            ),
            None if languages.is_empty() => "Cargo.toml has to say which languages the app has: \
                 `languages = [\"en\", \"pt\"]` under `[package.metadata.aratu]`. The first is for \
                 who reads none of them"
                .to_owned(),
            None => return Ok(languages),
        };
        Err(Error::new(Span::call_site(), told))
    }

    // Has the compiler read the file, so that cargo builds the crate again when it changes.
    pub(crate) fn followed(&self) -> Option<TokenStream> {
        let file = self.file.to_str().filter(|_| !self.text.is_empty())?;
        Some(quote!(
            const _: &[u8] = include_bytes!(#file);
        ))
    }
}

fn is_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or_default();
    let is_language = (2..=3).contains(&language.len());
    let is_part = |part: &str| {
        (2..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
    };
    is_language && language.bytes().all(|byte| byte.is_ascii_lowercase()) && parts.all(is_part)
}

fn value_of(key: &str, manifest: &str) -> Option<String> {
    let mut lines = manifest.lines().map(without_comment);
    let mut table = String::new();
    while let Some(line) = lines.next() {
        if let Some(header) = line.strip_prefix('[') {
            table = bare(header.trim_matches(['[', ']']));
        } else if let Some((name, value)) = line.split_once('=')
            && [&*table, &bare(name)].join(".") == key
        {
            let mut value = value.trim().to_owned();
            while value.starts_with('[') && !value.ends_with(']') {
                value.push_str(lines.next()?);
            }
            return Some(value);
        }
    }
    None
}

fn without_comment(line: &str) -> &str {
    let mut quote = None;
    let comment = line.char_indices().find(|(_, letter)| {
        match (quote, letter) {
            (None, '"' | '\'') => quote = Some(*letter),
            (Some(open), letter) if open == *letter => quote = None,
            _ => {}
        }
        quote.is_none() && *letter == '#'
    });
    line[..comment.map_or(line.len(), |(at, _)| at)].trim()
}

fn bare(key: &str) -> String {
    key.replace([' ', '\t', '"', '\''], "")
}

fn texts_in(list: &str) -> Vec<String> {
    let inside = list.trim_matches(['[', ']']).split(',');
    let texts = inside.map(|text| text.trim().trim_matches(['"', '\'']).trim());
    texts
        .filter(|text| !text.is_empty())
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn languages(text: &str) -> syn::Result<Vec<String>> {
        let manifest = Manifest {
            file: PathBuf::new(),
            text: text.into(),
        };
        manifest.languages()
    }

    #[test]
    fn the_languages_are_found_in_each_way_to_write_them() {
        for manifest in [
            "[package.metadata.aratu]\nname = \"A\"\nlanguages = [\"en\", \"pt-BR\"]",
            "[package.metadata.aratu] # the app\nlanguages = [ # two\n  'en',\n  \"pt-BR\", # Brazil\n]\n",
            "[package]\nmetadata.aratu.languages = [\"en\",\"pt-BR\"]",
            "[package.metadata]\naratu.\"languages\" = [\"en\", \"pt-BR\",]",
        ] {
            let found = languages(manifest).expect(manifest);
            assert_eq!(found, ["en", "pt-BR"], "{manifest}");
        }
    }

    #[test]
    fn a_manifest_without_languages_is_told_what_to_write() {
        for manifest in [
            "",
            "[package.metadata.aratu]\nlanguages = []",
            "[package.metadata.other]\nlanguages = [\"en\"]",
            "[package.metadata.aratu]\n# languages = [\"en\"]",
        ] {
            let told = languages(manifest).expect_err(manifest).to_string();
            assert!(told.contains("under `[package.metadata.aratu]`"), "{told}");
        }
    }

    #[test]
    fn what_is_no_language_is_refused() {
        for odd in ["English", "e", "pt_BR", "EN", "pt-Brazilian1"] {
            let manifest = format!("[package.metadata.aratu]\nlanguages = [\"en\", \"{odd}\"]");
            let told = languages(&manifest).expect_err(odd).to_string();
            assert!(told.starts_with(&format!("`{odd}` in the")), "{told}");
        }
    }
}
