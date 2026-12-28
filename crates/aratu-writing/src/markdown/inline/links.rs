//! The addresses that links have in Markdown.

use crate::html::tokens::entity_at;

const MOST_PARENTHESES: usize = 32;

// The letter that `\*` or `&amp;` stands for, and how much it takes.
pub(super) fn written_at(rest: &str) -> Option<(char, usize)> {
    let Some(after) = rest.strip_prefix('\\') else {
        return entity_at(rest);
    };
    let sign = after.chars().next();
    let sign = sign.filter(char::is_ascii_punctuation)?;
    Some((sign, 2))
}

fn as_meant(written: &str) -> String {
    let mut meant = String::with_capacity(written.len());
    let mut rest = written;
    while let Some(letter) = rest.chars().next() {
        let found = matches!(letter, '\\' | '&').then(|| written_at(rest));
        let (letter, taken) = found.flatten().unwrap_or((letter, letter.len_utf8()));
        meant.push(letter);
        rest = &rest[taken..];
    }
    meant
}

// The letters that may be signs, as none is that comes after a `\`.
fn signs(text: &str) -> impl Iterator<Item = (usize, char)> {
    let mut is_after_one = false;
    text.char_indices().filter(move |(_, letter)| {
        let is_free = !is_after_one || !letter.is_ascii_punctuation();
        is_after_one = is_free && *letter == '\\';
        is_free
    })
}

fn end_of_address(rest: &str) -> Option<usize> {
    let mut open = 0;
    for (at, letter) in signs(rest) {
        match letter {
            '(' if open == MOST_PARENTHESES => return None,
            '(' => open += 1,
            ')' if open == 0 => return Some(at),
            ')' => open -= 1,
            ' ' | '\t' => return Some(at),
            _ => {}
        }
    }
    None
}

fn after_title(rest: &str) -> &str {
    let mut letters = signs(rest);
    let quote = letters
        .next()
        .filter(|(_, sign)| matches!(sign, '"' | '\''));
    let end = quote.and_then(|(_, quote)| letters.find(|(_, letter)| *letter == quote));
    end.map_or(rest, |(end, _)| rest[end + 1..].trim_start())
}

pub(super) fn address_at(rest: &str) -> Option<(String, usize)> {
    let inside = rest.strip_prefix('(')?;
    let (address, after) = if let Some(inside) = inside.strip_prefix('<') {
        let (end, _) = signs(inside).find(|(_, letter)| matches!(letter, '<' | '>'))?;
        (&inside[..end], inside[end..].strip_prefix('>')?)
    } else {
        inside.split_at(end_of_address(inside)?)
    };
    let after = after_title(after.trim_start()).strip_prefix(')')?;
    Some((as_meant(address), rest.len() - after.len()))
}

fn has_scheme(address: &str) -> bool {
    let is_of_one = |letter: char| letter.is_ascii_alphanumeric() || "+.-".contains(letter);
    let is_scheme = |scheme: &str| {
        (2..=32).contains(&scheme.len())
            && scheme.starts_with(|first: char| first.is_ascii_alphabetic())
            && scheme.chars().all(is_of_one)
    };
    let parts = address.split_once(':');
    parts.is_some_and(|(scheme, _)| is_scheme(scheme))
}

fn is_mail(address: &str) -> bool {
    let is_of_one = |letter: char| letter.is_alphanumeric() || "+.-_".contains(letter);
    let is_part = |part: &str| !part.is_empty() && part.chars().all(is_of_one);
    let parts = address.split_once('@');
    parts.is_some_and(|(name, place)| is_part(name) && is_part(place))
}

pub(super) fn address_in_brackets(rest: &str) -> Option<(&str, String)> {
    let inside = rest.strip_prefix('<')?;
    let end = inside.find(|letter: char| letter.is_whitespace() || "<>".contains(letter))?;
    let words = &inside[..end];
    let address = if has_scheme(words) {
        words.to_owned()
    } else {
        format!("mailto:{words}")
    };
    let is_one = inside[end..].starts_with('>') && (has_scheme(words) || is_mail(words));
    is_one.then_some((words, address))
}
