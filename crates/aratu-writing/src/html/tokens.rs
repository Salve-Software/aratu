//! The tags and the letters of a page.

use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Token<'a> {
    Letters(Cow<'a, str>),
    Open(Tag<'a>),
    Close(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tag<'a> {
    pub(crate) name: String,
    attributes: &'a str,
}

const NAMED: [(&str, char); 14] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("ndash", '\u{2013}'),
    ("mdash", '\u{2014}'),
    ("lsquo", '\u{2018}'),
    ("rsquo", '\u{2019}'),
    ("ldquo", '\u{201c}'),
    ("rdquo", '\u{201d}'),
    ("bull", '\u{2022}'),
    ("hellip", '\u{2026}'),
    ("euro", '\u{20ac}'),
];

// The names of the letters from U+00A0 to U+00FF, in this order.
const FIRST_OF_LATIN: u32 = 0xa0;
const LATIN: &str = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr \
     deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest \
     Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc \
     Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute \
     THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave \
     iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc \
     uuml yacute thorn yuml";

const LONGEST_ENTITY: usize = 10;

pub(crate) fn entity_at(text: &str) -> Option<(char, usize)> {
    let inside = text.strip_prefix('&')?;
    let end = inside
        .bytes()
        .take(LONGEST_ENTITY)
        .position(|byte| byte == b';')?;
    let name = &inside[..end];
    let number = || {
        let digits = name.strip_prefix('#')?;
        let hexadecimal = digits.strip_prefix(['x', 'X']);
        let number =
            hexadecimal.map_or_else(|| digits.parse(), |digits| u32::from_str_radix(digits, 16));
        char::from_u32(number.ok()?)
    };
    let of_latin = || {
        let at = LATIN.split(' ').position(|known| known == name)?;
        char::from_u32(FIRST_OF_LATIN + at as u32)
    };
    let named = NAMED.iter().find(|(known, _)| *known == name);
    let named = named.map(|(_, letter)| *letter).or_else(of_latin);
    let letter = named.or_else(number)?;
    Some((letter, end + 2))
}

fn without_entities(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return text.into();
    }
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        plain.push_str(&rest[..at]);
        rest = &rest[at..];
        let (letter, taken) = entity_at(rest).unwrap_or(('&', 1));
        plain.push(letter);
        rest = &rest[taken..];
    }
    plain.push_str(rest);
    plain.into()
}

impl Tag<'_> {
    fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        let mut rest = self.attributes.trim_start();
        std::iter::from_fn(move || {
            let end = rest.find(|letter: char| letter == '=' || letter.is_whitespace());
            let (name, after) = rest.split_at(end.unwrap_or(rest.len()));
            let after = after.trim_start();
            let Some(value) = after.strip_prefix('=').map(str::trim_start) else {
                rest = after;
                return (!name.is_empty()).then_some((name, ""));
            };
            let quote = value.chars().next();
            let quote = quote.filter(|letter| matches!(letter, '"' | '\''));
            let value = &value[quote.map_or(0, char::len_utf8)..];
            let end = match quote {
                Some(quote) => value.find(quote),
                None => value.find(char::is_whitespace),
            };
            let (value, after) = value.split_at(end.unwrap_or(value.len()));
            rest = after
                .strip_prefix(['"', '\''])
                .unwrap_or(after)
                .trim_start();
            Some((name, value))
        })
    }

    pub(crate) fn attribute(&self, wanted: &str) -> Option<Cow<'_, str>> {
        let mut attributes = self.attributes();
        let found = attributes.find(|(name, _)| name.eq_ignore_ascii_case(wanted));
        found.map(|(_, value)| without_entities(value))
    }
}

// There is none before another tag begins.
fn end_of_tag(text: &str) -> Option<usize> {
    let mut quote = None;
    let end = text.find(|letter| {
        match (quote, letter) {
            (None, '>' | '<') => return true,
            (None, '"' | '\'') => quote = Some(letter),
            (Some(open), _) if open == letter => quote = None,
            _ => {}
        }
        false
    });
    end.filter(|end| text[*end..].starts_with('>'))
}

pub(crate) fn tag_at(text: &str) -> Option<(Token<'_>, usize)> {
    let inside = text.strip_prefix('<')?;
    let (inside, is_end) = match inside.strip_prefix('/') {
        Some(inside) => (inside, true),
        None => (inside, false),
    };
    if !inside.starts_with(|letter: char| letter.is_ascii_alphabetic()) {
        return None;
    }
    let end = end_of_tag(inside)?;
    let taken = text.len() - inside.len() + end + 1;
    let inside = inside[..end].trim_end_matches('/');
    let split = inside.find(char::is_whitespace).unwrap_or(inside.len());
    let (name, attributes) = inside.split_at(split);
    let name = name.to_ascii_lowercase();
    let token = if is_end {
        Token::Close(name)
    } else {
        Token::Open(Tag { name, attributes })
    };
    Some((token, taken))
}

pub(crate) fn tokens(page: &str) -> impl Iterator<Item = Token<'_>> {
    let mut rest = page;
    std::iter::from_fn(move || {
        loop {
            if rest.is_empty() {
                return None;
            }
            if let Some((token, taken)) = tag_at(rest) {
                rest = &rest[taken..];
                if let Token::Open(Tag { name, .. }) = &token
                    && matches!(name.as_str(), "style" | "script" | "head" | "title")
                {
                    rest = after_end_of(name, rest);
                    continue;
                }
                return Some(token);
            }
            if let Some(comment) = rest.strip_prefix("<!--") {
                rest = comment.split_once("-->").map_or("", |(_, after)| after);
                continue;
            }
            if rest.starts_with("<!") || rest.starts_with("<?") {
                rest = rest.split_once('>').map_or("", |(_, after)| after);
                continue;
            }
            let tag = rest
                .char_indices()
                .skip(1)
                .find(|(_, letter)| *letter == '<');
            let (letters, after) = rest.split_at(tag.map_or(rest.len(), |(at, _)| at));
            rest = after;
            return Some(Token::Letters(without_entities(letters)));
        }
    })
}

fn after_end_of<'a>(name: &str, page: &'a str) -> &'a str {
    let mut rest = page;
    while let Some(at) = rest.find("</") {
        rest = &rest[at..];
        match tag_at(rest) {
            Some((Token::Close(end), taken)) if end == name => return &rest[taken..],
            _ => rest = &rest[2..],
        }
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(text: &str) -> Token<'_> {
        Token::Letters(text.into())
    }

    #[test]
    fn a_page_is_tags_and_letters() {
        let page = "<!DOCTYPE html><html><head><title>No</title></head><!-- no --><P Class=x>1 &lt; 2&nbsp;&#8364;</p><style>p { }</style>a < b";
        let mut read = tokens(page);
        assert!(matches!(read.next(), Some(Token::Open(tag)) if tag.name == "html"));
        assert!(matches!(read.next(), Some(Token::Open(tag)) if tag.name == "p"));
        assert_eq!(read.next(), Some(letters("1 < 2\u{a0}\u{20ac}")));
        assert_eq!(read.next(), Some(Token::Close("p".into())));
        assert_eq!(read.collect::<Vec<_>>(), [letters("a "), letters("< b")]);
    }

    #[test]
    fn attributes_are_found_however_they_are_written() {
        let page = r#"<a data-x='1 > 0' HREF="https://a.b/?q=1&amp;r=2" hidden title=now>"#;
        let Some((Token::Open(tag), taken)) = tag_at(page) else {
            panic!("a tag");
        };
        assert_eq!(taken, page.len());
        for (name, wanted) in [
            ("href", Some("https://a.b/?q=1&r=2")),
            ("data-x", Some("1 > 0")),
            ("title", Some("now")),
            ("hidden", Some("")),
            ("none", None),
        ] {
            assert_eq!(tag.attribute(name).as_deref(), wanted, "{name}");
        }
    }

    #[test]
    fn letters_have_names() {
        for (named, letter) in [
            ("&nbsp;", '\u{a0}'),
            ("&eacute;", '\u{e9}'),
            ("&Eacute;", '\u{c9}'),
            ("&times;", '\u{d7}'),
            ("&yuml;", '\u{ff}'),
            ("&euro;", '\u{20ac}'),
            ("&#x2713;", '\u{2713}'),
        ] {
            assert_eq!(entity_at(named), Some((letter, named.len())), "{named}");
        }
        assert_eq!(LATIN.split(' ').count(), 0x60);
    }

    #[test]
    fn what_is_no_tag_is_letters() {
        for text in ["1 < 2", "<3", "a <", "<", "&", "&nothing;", "&#xffffffff;"] {
            assert_eq!(
                tokens(text)
                    .map(|token| match token {
                        Token::Letters(letters) => letters.into_owned(),
                        _ => panic!("{text}"),
                    })
                    .collect::<String>(),
                text
            );
        }
    }
}
