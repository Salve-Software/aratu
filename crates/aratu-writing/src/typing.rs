//! What a text becomes as somebody types: where lists go on and end, and what a few signs turn into.

mod signs;

use std::ops::Range;

use aratu_ui::FieldEdit;

use crate::RichText;
use crate::addresses::{address_in, is_address};
use crate::line::{DEEPEST, Line, LineKind};
use crate::mark::{Mark, Style};
use signs::{Signed, kind_of_line, words_with_signs};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Typed {
    pub(crate) text: RichText,
    pub(crate) caret: Option<usize>,
    pub(crate) next: Option<Style>,
    pub(crate) before_shorthand: Option<RichText>,
}

impl Typed {
    fn as_typed(text: RichText) -> Self {
        Self {
            text,
            caret: None,
            next: None,
            before_shorthand: None,
        }
    }

    fn with_caret(text: RichText, caret: usize) -> Self {
        Self {
            caret: Some(caret),
            ..Self::as_typed(text)
        }
    }
}

impl RichText {
    fn change_line(&mut self, at: usize, change: impl Fn(&mut Line)) {
        let line = self.place_of(at).line;
        self.change_lines(line..line + 1, change);
    }

    // An item is at most one level deeper than the one before it.
    pub(crate) fn shift(&mut self, range: &Range<usize>, by: i8) {
        for line in self.lines_in(range) {
            let above = line.checked_sub(1).map(|above| &self.lines()[above]);
            let above = above.filter(|above| above.kind.is_item());
            let most = above.map_or(0, |above| above.level + 1).min(DEEPEST);
            self.change_lines(line..line + 1, |line| {
                if line.kind.is_item() {
                    line.level = line.level.saturating_add_signed(by).min(most);
                }
            });
        }
    }

    fn step_out(&mut self, at: usize) {
        self.change_line(at, |line| match line.level {
            0 => line.become_a(LineKind::Plain),
            _ => line.level -= 1,
        });
    }

    // That of the letter before, or of the first one that is replaced.
    pub(crate) fn style_for_typing(&self, range: &Range<usize>) -> Style {
        let place = self.place_of(range.start);
        let line = &self.lines()[place.line];
        let first = place.byte + usize::from(!range.is_empty());
        let around = line.style_before(first);
        let goes_on = range.is_empty()
            && place.byte > 0
            && place.byte < line.text.len()
            && line.style_before(place.byte + 1) == around;
        match around {
            Some(style) if goes_on => style.clone(),
            Some(style) => style.of_what_follows(),
            None => Style::default(),
        }
    }

    fn with_link_before(&self, at: usize) -> Option<Self> {
        let place = self.place_of(at);
        let line = &self.lines()[place.line];
        let before = &line.text[..place.byte];
        let word = before.rfind(char::is_whitespace).map_or(0, |blank| {
            blank + before[blank..].chars().next().map_or(0, char::len_utf8)
        });
        let address = address_in(&before[word..]).filter(|_| line.kind != LineKind::Code)?;
        let start = at - place.byte + word;
        let range = start + address.start..start + address.end;
        let is_plain = |style: &Style| style.link.is_none() && !style.has(&Mark::Code);
        let is_free = self.styles_in(&range).all(is_plain);
        let link = Mark::link(&before[word..][address]);
        let mut text = self.clone();
        text.mark(range, &link);
        is_free.then_some(text)
    }

    pub(crate) fn typed(&self, edit: &FieldEdit, style: Option<Style>) -> Typed {
        let FieldEdit { range, typed, .. } = edit;
        if typed.is_empty() {
            return self.without(edit);
        }
        let ends_a_word = range.is_empty() && matches!(typed.as_str(), " " | "\n");
        let linked = ends_a_word.then(|| self.with_link_before(range.start));
        match linked.flatten() {
            Some(linked) => Typed {
                before_shorthand: Some(self.written(range, typed, style.clone()).text),
                ..linked.written(range, typed, style)
            },
            None => self.written(range, typed, style),
        }
    }

    fn written(&self, range: &Range<usize>, typed: &str, style: Option<Style>) -> Typed {
        let mut style = style.unwrap_or_else(|| self.style_for_typing(range));
        let mut text = self.clone();
        if typed == "\n" {
            text.replace(range.clone(), "");
            return text.with_line_broken(range.start, &style);
        }
        let place = self.place_of(range.start);
        let line = &self.lines()[place.line];
        let kind = line.kind;
        if typed == "\t" && kind.is_item() {
            text.shift(range, 1);
            return Typed::with_caret(text, range.end);
        }
        if is_address(typed) {
            let words = self.slice(range.clone()).plain();
            if !words.is_empty() && !words.contains('\n') && address_in(&words).is_none() {
                text.mark(range.clone(), &Mark::link(typed));
                return Typed::with_caret(text, range.end);
            }
            style.set(&Mark::link(typed), true);
        }
        let mut new = RichText::styled(typed, &style);
        if kind != LineKind::Plain {
            new.set_kind(0..new.len(), kind.of_what_goes_on());
        }
        let whole = self.whole(range.clone());
        text.replace(whole.clone(), new);
        let caret = whole.start + typed.len();
        let signs = format!("{}{typed}", &line.text[..place.byte]);
        let start = range.start - place.byte;
        let kind_said = signs.strip_suffix(' ').and_then(kind_of_line);
        if let Some(kind) = kind_said.filter(|_| kind == LineKind::Plain) {
            let before_shorthand = Some(text.clone());
            text.replace(start..caret, "");
            text.change_line(start, |line| line.become_a(kind));
            return Typed {
                before_shorthand,
                ..Typed::with_caret(text, start)
            };
        }
        if let Some(signed) = words_with_signs(&signs).filter(|_| whole == *range) {
            let around = start + signed.words.start - signed.sign..caret;
            if kind != LineKind::Code && text.has_no_code(&around) {
                return text.with_signs_taken(start, &signed, caret);
            }
        }
        if whole == *range {
            Typed::as_typed(text)
        } else {
            Typed::with_caret(text, caret)
        }
    }

    fn has_no_code(&self, range: &Range<usize>) -> bool {
        self.styles_in(range).all(|style| !style.has(&Mark::Code))
    }

    fn with_signs_taken(mut self, start: usize, signed: &Signed, caret: usize) -> Typed {
        let Signed { mark, sign, words } = signed;
        let before_shorthand = Some(self.clone());
        let next = self.style_for_typing(&(caret..caret));
        self.replace(caret - sign..caret, "");
        let words = start + words.start..start + words.end;
        self.mark(words.clone(), mark);
        self.replace(words.start - sign..words.start, "");
        Typed {
            before_shorthand,
            next: Some(next),
            ..Typed::with_caret(self, words.end - sign)
        }
    }

    // Back from the start of an item it is an item no more, and only then joins the line above.
    fn without(&self, edit: &FieldEdit) -> Typed {
        let mut text = self.clone();
        let FieldEdit { range, from, .. } = edit;
        let [above, own] = [range.start, range.end].map(|at| self.place_of(at));
        let is_back_from_the_start = *from == range.end && own.byte == 0 && range.len() < 2;
        let kind = self.lines()[own.line].kind;
        let goes_up = above.line < own.line && {
            let above = &self.lines()[above.line];
            !kind.is_item() && above.kind == LineKind::Plain && above.text.is_empty()
        };
        if is_back_from_the_start && kind != LineKind::Plain && !goes_up {
            text.step_out(range.end);
            return Typed::with_caret(text, range.end);
        }
        let whole = self.whole(range.clone());
        text.replace(whole.clone(), "");
        if whole == *range {
            Typed::as_typed(text)
        } else {
            Typed::with_caret(text, whole.start)
        }
    }

    fn with_line_broken(mut self, at: usize, style: &Style) -> Typed {
        let place = self.place_of(at);
        let line = &self.lines()[place.line];
        let (kind, level) = (line.kind, line.level);
        let (is_start, is_end) = (place.byte == 0, place.byte == line.text.len());
        let is_heading = matches!(kind, LineKind::Heading(_));
        let ends_a_heading = is_heading && is_end;
        let next_style = (!ends_a_heading).then(|| style.of_what_follows());
        if is_start && is_end && kind != LineKind::Plain {
            self.step_out(at);
            return Typed {
                next: next_style,
                ..Typed::with_caret(self, at)
            };
        }
        let mut next = Line::new(kind, level);
        next.become_a(if is_end {
            kind.of_what_follows()
        } else {
            kind.of_what_goes_on()
        });
        self.replace(at..at, RichText::of(vec![Line::default(), next]));
        if is_start && is_heading {
            self.change_line(at, |line| line.become_a(LineKind::Plain));
        }
        Typed {
            next: next_style,
            ..Typed::as_typed(self)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mark;

    // `|` is the caret, and `[` and `]` are the ends of what is selected.
    fn read(written: &str) -> (RichText, Range<usize>) {
        let plain = |text: &RichText| text.plain();
        let mut text = RichText::from_markdown(written);
        let mut find = |sign: &str| {
            let at = plain(&text).find(sign)?;
            text.replace(at..at + sign.len(), "");
            Some(at)
        };
        if let Some(caret) = find("|") {
            return (text, caret..caret);
        }
        let start = find("<<").expect("a caret");
        let end = find(">>").expect("an end");
        (text, start..end)
    }

    fn typing(written: &str, typed: &str) -> String {
        let (text, range) = read(written);
        let edit = FieldEdit {
            from: range.end,
            range,
            typed: typed.to_owned(),
        };
        text.typed(&edit, None).text.to_markdown()
    }

    fn back(written: &str) -> String {
        let (text, caret) = read(written);
        let edit = FieldEdit {
            range: caret.start.saturating_sub(1)..caret.start,
            typed: String::new(),
            from: caret.start,
        };
        text.typed(&edit, None).text.to_markdown()
    }

    #[test]
    fn a_list_goes_on_and_ends_in_an_empty_item() {
        assert_eq!(typing("- one|", "\n"), "- one\n- ");
        assert_eq!(typing("- on|e", "\n"), "- on\n- e");
        assert_eq!(typing("- one\n- |", "\n"), "- one\n\n");
        assert_eq!(typing("1. one|\n2. two", "\n"), "1. one\n2. \n3. two");
        assert_eq!(typing("- [x] one|", "\n"), "- [x] one\n- [ ] ");
        assert_eq!(typing("- one\n    - |", "\n"), "- one\n- ");
        assert_eq!(typing("> one|", "\n"), "> one\n> ");
    }

    #[test]
    fn a_heading_is_one_line() {
        assert_eq!(typing("# Title|", "\n"), "# Title\n");
        assert_eq!(typing("# Ti|tle", "\n"), "# Ti\n# tle");
        assert_eq!(typing("one\n# |Title", "\n"), "one\n\n# Title");
    }

    #[test]
    fn back_from_the_start_of_an_item_it_is_none() {
        assert_eq!(back("one\n- |two"), "one  \ntwo");
        assert_eq!(back("- one\n    - |two"), "- one\n- two");
        assert_eq!(back("- |one"), "one");
        assert_eq!(back("one\n\n# |Title"), "one\n# Title");
        assert_eq!(back("one\n# |Title"), "one  \nTitle");
        assert_eq!(back("one\n|two"), "onetwo");
    }

    #[test]
    fn signs_and_a_blank_at_the_start_say_what_a_line_is() {
        for (signs, wanted) in [("#", "# "), ("-", "- "), ("1.", "1. "), (">", "> ")] {
            let mut text = RichText::from("one\n");
            text.replace(4..4, signs);
            let at = 4 + signs.len();
            let edit = FieldEdit {
                range: at..at,
                typed: " ".into(),
                from: at,
            };
            let typed = text.typed(&edit, None);
            assert_eq!(typed.text.to_markdown(), format!("one\n{wanted}"));
            assert_eq!(typed.caret, Some(4));
            let before = typed
                .before_shorthand
                .expect("the signs, for who wants them");
            assert_eq!(before.plain(), format!("one\n{signs} "));
        }
        assert_eq!(typing("- -|", " "), "- -&#32;", "not in a list");
    }

    #[test]
    fn what_is_typed_has_the_style_of_the_letter_before() {
        assert_eq!(typing("a **bold|** c", "er"), "a **bolder** c");
        assert_eq!(typing("a |**bold** c", "x"), "a x**bold** c");
        assert_eq!(typing("a **<<bold>>** c", "x"), "a **x** c");
        assert_eq!(typing("[li|nk](to)", "x"), "[lixnk](to)");
        assert_eq!(
            typing("[link|](to)", "x"),
            "[link](to)x",
            "after a link it is no link"
        );
        let (text, _) = read("**bold**|");
        let edit = FieldEdit {
            range: 4..4,
            typed: "x".into(),
            from: 4,
        };
        let plain = text.typed(&edit, Some(Style::default())).text;
        assert_eq!(
            plain.to_markdown(),
            "**bold**x",
            "or the one that was chosen"
        );
    }

    #[test]
    fn a_line_that_is_broken_goes_on_in_its_style() {
        let is_bold = |written: &str| {
            let (text, range) = read(written);
            let edit = FieldEdit {
                from: range.end,
                range,
                typed: "\n".into(),
            };
            let next = text.typed(&edit, None).next;
            next.is_some_and(|next| next.has(&Mark::Bold))
        };
        assert!(is_bold("**bold|**") && is_bold("- **bo|ld**"));
        assert!(is_bold("# **Ti|tle**") && !is_bold("# **Title|**"));
        assert!(!is_bold("**bold** and|"));
        let (text, range) = read("[li|nk](to)");
        let style = text.style_for_typing(&range);
        let next = text.with_line_broken(range.start, &style).next;
        assert_eq!(next, Some(Style::default()), "a link ends there");
    }

    #[test]
    fn an_address_becomes_a_link() {
        let link = "[https://a.b](https://a.b)";
        let typing_after = |plain: &str, typed: &str| {
            let text = RichText::from(plain);
            let at = text.len();
            let edit = FieldEdit {
                range: at..at,
                typed: typed.into(),
                from: at,
            };
            text.typed(&edit, None)
        };
        let after = |plain, typed| typing_after(plain, typed).text.to_markdown();
        assert_eq!(after("See https://a.b", " "), format!("See {link}&#32;"));
        assert_eq!(after("(https://a.b).", "\n"), format!("({link}).\n"));
        assert_eq!(after("See ", "https://a.b"), format!("See {link}"));
        let before = typing_after("https://a.b", " ").before_shorthand;
        assert_eq!(before, Some("https://a.b ".into()), "for who wants no link");
        assert_eq!(
            typing("See **<<this>>**.", "https://a.b"),
            "See [**this**](https://a.b)."
        );
        assert_eq!(typing("<<x>>", "https://a.b"), "[x](https://a.b)");
        assert_eq!(typing("[see](to) it|", " "), "[see](to) it&#32;");
        assert_eq!(
            typing("`https://a.b`|", " "),
            "` https://a.b  `",
            "not in code"
        );
    }

    #[test]
    fn a_tab_in_an_item_puts_it_a_level_deeper() {
        assert_eq!(typing("- one\n- tw|o", "\t"), "- one\n    - two");
        assert_eq!(typing("on|e", "\t"), "on\te");
    }

    #[test]
    fn an_item_is_at_most_one_level_deeper_than_the_one_before() {
        let mut text = RichText::from_markdown("- one\n- two\n- three\n\nfour");
        let all = 0..text.len();
        text.shift(&all, 1);
        assert_eq!(text.to_markdown(), "- one\n    - two\n    - three\n\nfour");
        text.shift(&(12..12), 1);
        text.shift(&(12..12), 1);
        assert_eq!(
            text.to_markdown(),
            "- one\n    - two\n        - three\n\nfour"
        );
        text.shift(&all, -1);
        assert_eq!(text.to_markdown(), "- one\n- two\n    - three\n\nfour");
    }

    #[test]
    fn a_name_goes_with_one_press() {
        let mut text = RichText::from("Ask ");
        text.replace(4..4, RichText::styled("@Ana", &Style::standing_for("7")));
        let edit = FieldEdit {
            range: 7..8,
            typed: String::new(),
            from: 8,
        };
        let typed = text.typed(&edit, None);
        assert_eq!(
            (typed.text.plain().as_str(), typed.caret),
            ("Ask ", Some(4))
        );
        text.mark(0..3, &Mark::Bold);
        let edit = FieldEdit {
            range: 8..8,
            typed: "!".into(),
            from: 8,
        };
        assert_eq!(
            text.typed(&edit, None).text.slice(8..9),
            RichText::from("!")
        );
    }
}
