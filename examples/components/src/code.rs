//! Rust in a few colors.

use aratu::components::theme;
use aratu::{Element, FontFamily, Rgba, Span, light_dark, rich, span};

const KEYWORDS: [&str; 24] = [
    "as", "async", "await", "const", "else", "enum", "fn", "for", "if", "impl", "in", "let",
    "match", "mod", "move", "mut", "pub", "return", "self", "static", "struct", "type", "use",
    "while",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Plain,
    Comment,
    Keyword,
    Literal,
    Type,
    Function,
}

pub(crate) fn code(source: &'static str) -> Element {
    let color_of = |light, dark| light_dark(Rgba::hex(light), Rgba::hex(dark));
    let keyword = color_of(0x9333ea, 0xc4a0ff);
    let literal = color_of(0xb45309, 0xf0b46c);
    let kind = color_of(0x1d4ed8, 0x8fb4ff);
    let function = color_of(0x0f766e, 0x5fd3c3);
    let spans = move || {
        let colored = |(kind_of, words): (Kind, &str)| -> Span {
            span(words).color(match kind_of {
                Kind::Plain => theme::text(),
                Kind::Comment => theme::muted_text(),
                Kind::Keyword => keyword(),
                Kind::Literal => literal(),
                Kind::Type => kind(),
                Kind::Function => function(),
            })
        };
        parts(source).into_iter().map(colored).collect::<Vec<_>>()
    };
    rich(spans).font(&FontFamily::MONOSPACED).font_size(12.5)
}

fn parts(source: &str) -> Vec<(Kind, &str)> {
    let mut parts: Vec<(Kind, usize, usize)> = Vec::new();
    let mut at = 0;
    while at < source.len() {
        let (kind, length) = first_part(&source[at..]);
        match parts.last_mut() {
            Some((last, _, end)) if *last == kind => *end += length,
            _ => parts.push((kind, at, at + length)),
        }
        at += length;
    }
    let words = |(kind, from, to): (Kind, usize, usize)| (kind, &source[from..to]);
    parts.into_iter().map(words).collect()
}

fn first_part(source: &str) -> (Kind, usize) {
    let first = source.chars().next().unwrap_or_default();
    let is_in_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    let end_of =
        |is_in: &dyn Fn(char) -> bool| source.find(|letter| !is_in(letter)).unwrap_or(source.len());
    if source.starts_with("//") {
        (Kind::Comment, end_of(&|letter| letter != '\n'))
    } else if first == '"' {
        let end = source[1..].find('"').map_or(source.len(), |end| end + 2);
        (Kind::Literal, end)
    } else if first.is_ascii_digit() {
        (Kind::Literal, end_of(&is_in_word))
    } else if is_in_word(first) {
        let end = end_of(&is_in_word);
        let word = &source[..end];
        let kind = if KEYWORDS.contains(&word) {
            Kind::Keyword
        } else if first.is_uppercase() {
            Kind::Type
        } else if source[end..].starts_with(['(', '!']) {
            Kind::Function
        } else {
            Kind::Plain
        };
        (kind, end)
    } else {
        (Kind::Plain, first.len_utf8())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_part_of_the_code_has_its_kind_and_nothing_is_lost() {
        let source = "// Ação\nlet total = sum(\"a, b\", 1_000) + Size::SMALL;\n";
        let parts = parts(source);
        let whole: String = parts.iter().map(|(_, words)| *words).collect();
        assert_eq!(whole, source);
        for (kind, words) in [
            (Kind::Comment, "// Ação"),
            (Kind::Keyword, "let"),
            (Kind::Function, "sum"),
            (Kind::Literal, "\"a, b\""),
            (Kind::Literal, "1_000"),
            (Kind::Type, "Size"),
        ] {
            assert!(parts.contains(&(kind, words)), "{words}");
        }
    }

    #[test]
    fn code_that_ends_in_the_middle_of_a_text_is_shown_to_its_end() {
        assert_eq!(parts("\"open"), [(Kind::Literal, "\"open")]);
        assert_eq!(parts(""), []);
    }
}
