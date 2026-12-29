//! What is written in a field, and what its buttons do.

use std::ops::Range;
use std::rc::Rc;

use aratu_ui::{
    Boxes, Composition, FieldEdit, Haptic, Keeper, KeptBox, Key, Modifiers, Selection, Signal,
    StyledInput, haptic, signal, untrack,
};

use crate::RichText;
use crate::history::{History, Moment, Step};
use crate::line::{Line, LineKind};
use crate::mark::{Mark, Style};
use crate::shown::{Composing, composer};
use crate::typing::Typed;

/// A text that is being written, with what is selected in it. The same one is for the `rich_area` that
/// shows it and for its `format_bar`, or the buttons of the app that change it.
#[derive(Clone, Copy)]
pub struct Editor {
    text: Signal<RichText>,
    selection: Signal<Selection>,
    chosen: Signal<Option<(usize, Style)>>,
    composing: Signal<Composing>,
    history: Signal<History>,
}

impl Editor {
    /// Begins with a text, or with Markdown in a `RichText::from_markdown`.
    pub fn new(text: impl Into<RichText>) -> Self {
        Self::of(signal(text.into()))
    }

    /// Edits the text of a signal, such as a `persisted` one.
    pub fn of(text: Signal<RichText>) -> Self {
        Self {
            text,
            selection: signal(Selection::default()),
            chosen: signal(None),
            composing: signal(None),
            history: signal(History::default()),
        }
    }

    /// Returns the text. Reactive.
    pub fn text(self) -> RichText {
        self.text.get()
    }

    /// Puts another text there, with the caret at its end and nothing to undo.
    pub fn set_text(self, text: impl Into<RichText>) {
        let text = text.into();
        let end = text.len();
        self.history.update(|history| *history = History::default());
        self.text.set(text);
        self.select([end; 2]);
    }

    /// Returns what is selected, in bytes of `text().plain()`. Reactive.
    pub fn selection(self) -> Range<usize> {
        self.selection.with(Selection::range)
    }

    fn moment(self) -> Moment {
        let selection = self.selection.get_untracked();
        Moment {
            text: self.text.get_untracked(),
            selection: [selection.anchor, selection.caret],
        }
    }

    fn select(self, [anchor, caret]: [usize; 2]) {
        self.selection.set(Selection {
            anchor,
            caret,
            composing: None,
        });
    }

    fn change(self, change: impl FnOnce(&mut RichText, Range<usize>)) {
        let before = self.moment();
        let mut text = before.text.clone();
        let [one, other] = before.selection;
        change(&mut text, one.min(other)..one.max(other));
        if text != before.text {
            self.history
                .update(|history| history.note(before, &text, Step::Whole, false));
            self.text.set(text);
        }
    }

    // The style that was chosen for what is typed next, for as long as the caret stays there.
    fn chosen_at(self, caret: usize) -> Option<Style> {
        let chosen = self.chosen.get().filter(|(at, _)| *at == caret);
        chosen.map(|(_, style)| style)
    }

    fn style_at(self, range: &Range<usize>) -> Style {
        let chosen = self.chosen_at(range.start);
        chosen.unwrap_or_else(|| self.text.with(|text| text.style_for_typing(range)))
    }

    /// Returns whether what is selected has a style, or what is typed next. Reactive.
    pub fn has(self, mark: &Mark) -> bool {
        let range = self.selection();
        if range.is_empty() {
            self.style_at(&range).has(mark)
        } else {
            self.text.with(|text| text.is_marked(range, mark))
        }
    }

    /// Gives a style to what is selected, or takes it if all of it has it. With nothing selected, what is
    /// typed next has it.
    pub fn toggle(self, mark: &Mark) {
        let range = self.selection.with_untracked(Selection::range);
        let is_on = untrack(|| self.has(mark));
        if range.is_empty() {
            let mut style = untrack(|| self.style_at(&range));
            style.set(mark, !is_on);
            return self.chosen.set(Some((range.start, style)));
        }
        self.change(|text, range| {
            if is_on {
                text.unmark(range, mark);
            } else {
                text.mark(range, mark);
            }
        });
    }

    /// Returns the address of the link that what is selected begins in, or that the caret is in. Reactive.
    pub fn link(self) -> Option<String> {
        let range = self.selection();
        let link_of = |text: &RichText| {
            let style = text.styles_in(&range).next().cloned();
            let around = || text.style_around(range.start);
            let link = style.or_else(around)?.link?;
            Some(link.to_string())
        };
        self.text.with(link_of)
    }

    /// Returns what the first line of what is selected is. Reactive.
    pub fn line(self) -> LineKind {
        let range = self.selection();
        self.text.with(|text| text.kind_at(range.start))
    }

    /// Makes the lines of what is selected headings, items or quotes, or plain ones if they are that.
    pub fn toggle_line(self, kind: LineKind) {
        self.change(|text, range| {
            let is_one = |line: &Rc<Line>| line.kind.is_like(kind);
            let are_all = text.lines()[text.lines_in(&range)].iter().all(is_one);
            text.set_kind(range, if are_all { LineKind::Plain } else { kind });
        });
    }

    /// Makes the lines of what is selected this.
    pub fn set_line(self, kind: LineKind) {
        self.change(|text, range| text.set_kind(range, kind));
    }

    /// Puts the items that are selected a level deeper, in the one before them.
    pub fn indent(self) {
        self.change(|text, range| text.shift(&range, 1));
    }

    /// Takes the items that are selected a level out.
    pub fn outdent(self) {
        self.change(|text, range| text.shift(&range, -1));
    }

    /// Puts a text in the place of what is selected, and the caret after it.
    pub fn insert(self, text: impl Into<RichText>) {
        let new = text.into();
        let start = self.selection.with_untracked(Selection::range).start;
        self.put(start, new);
    }

    fn put(self, start: usize, new: RichText) {
        let end = start + new.len();
        self.change(|text, range| text.replace(start..range.end, new));
        self.select([end; 2]);
    }

    /// Returns what was typed after a sign, up to the caret, as `an` after `@an`. Reactive.
    pub fn typed_after(self, sign: char) -> Option<String> {
        self.after(sign).map(|(_, typed)| typed)
    }

    fn after(self, sign: char) -> Option<(usize, String)> {
        let range = self.selection();
        let is_open = |text: &RichText| {
            let place = text.place_of(range.start);
            let before = &text.lines()[place.line].text[..place.byte];
            let at = before.rfind(sign)?;
            let is_word = before[..at]
                .chars()
                .next_back()
                .is_none_or(char::is_whitespace);
            let typed = &before[at + sign.len_utf8()..];
            let is_one_word = !typed.contains(char::is_whitespace);
            let start = range.start - place.byte + at;
            let is_free = text.object_at(start).is_none();
            (is_word && is_one_word && is_free).then(|| (start, typed.to_owned()))
        };
        self.text.with(is_open).filter(|_| range.is_empty())
    }

    /// Puts what stands for something in the place of the sign and of what was typed after it, as the name
    /// of a person for `@an`. It is one letter to the caret, and goes with one press.
    pub fn mention(self, sign: char, name: &str, id: &str) {
        let start = untrack(|| self.after(sign)).map(|(start, _)| start);
        let start = start.unwrap_or(self.selection.with_untracked(Selection::range).start);
        let mut new = RichText::styled(name, &Style::standing_for(id));
        new.replace(new.len()..new.len(), " ");
        self.put(start, new);
    }

    /// Returns whether there is something to undo. Reactive.
    pub fn can_undo(self) -> bool {
        let now = self.text.get();
        self.history.with(|history| history.has_past(&now))
    }

    /// Returns whether there is something that was undone. Reactive.
    pub fn can_redo(self) -> bool {
        let now = self.text.get();
        self.history.with(|history| history.has_undone(&now))
    }

    pub fn undo(self) {
        self.go_to(History::undo);
    }

    pub fn redo(self) {
        self.go_to(History::redo);
    }

    // What was typed changed nothing, and the field has it.
    fn show_again(self) {
        self.text.update(|_| {});
    }

    fn go_to(self, step: impl FnOnce(&mut History, Moment) -> Option<Moment>) {
        let (now, mut moment) = (self.moment(), None);
        self.history.update(|history| moment = step(history, now));
        if let Some(moment) = moment {
            self.text.set(moment.text);
            self.select(moment.selection);
        }
    }

    pub(crate) fn compose(self) -> impl FnMut() -> Composition {
        let text = move || self.text.get();
        let boxes = Rc::new(self);
        composer(text, |_| Vec::new(), boxes, move || self.composing.get())
    }

    pub(crate) fn selected(self) -> Signal<Selection> {
        self.selection
    }
}

fn step_of(edit: &FieldEdit) -> Step {
    if edit.typed.is_empty() {
        Step::Deleted {
            until: edit.range.start,
        }
    } else if edit.range.is_empty() && edit.typed != "\n" {
        Step::Letters {
            until: edit.range.start + edit.typed.len(),
        }
    } else {
        Step::Whole
    }
}

// The first letter of a word begins a step of its own, so that words go one by one.
fn goes_on(text: &RichText, edit: &FieldEdit) -> bool {
    if edit.typed.is_empty() {
        return true;
    }
    let place = text.place_of(edit.range.start);
    let before = &text.lines()[place.line].text[..place.byte];
    let is_after_a_blank = before.chars().next_back().is_none_or(char::is_whitespace);
    !is_after_a_blank || edit.typed.starts_with(char::is_whitespace)
}

impl Keeper for Editor {
    fn edit(&self, edit: FieldEdit) -> Option<usize> {
        let before = self.moment();
        let caret = edit.range.start;
        let chosen = untrack(|| self.chosen_at(caret));
        let Typed {
            text,
            caret,
            next,
            before_shorthand,
        } = before.text.typed(&edit, chosen);
        let after = caret.unwrap_or(edit.range.start + edit.typed.len());
        self.composing.set(None);
        self.chosen.set(next.map(|next| (after, next)));
        if text == before.text {
            self.show_again();
            return caret;
        }
        let goes_on = goes_on(&before.text, &edit);
        self.history.update(|history| match before_shorthand {
            Some(signs) => {
                let at = edit.range.start + edit.typed.len();
                history.note(before, &signs, step_of(&edit), goes_on);
                let signs = Moment {
                    text: signs,
                    selection: [at; 2],
                };
                history.note(signs, &text, Step::Whole, false);
            }
            None => history.note(before, &text, step_of(&edit), goes_on),
        });
        self.text.set(text);
        caret
    }

    fn compose(&self, at: usize, text: &str) {
        let style = untrack(|| self.style_at(&(at..at)));
        let words = (!text.is_empty()).then(|| RichText::styled(text, &style));
        self.composing.set(words.map(|words| (at, words)));
    }

    fn press(&self, key: Key, modifiers: Modifiers) -> bool {
        match (key, modifiers.command, modifiers.shift) {
            (Key::Character('b'), true, false) => self.toggle(&Mark::Bold),
            (Key::Character('i'), true, false) => self.toggle(&Mark::Italic),
            (Key::Character('u'), true, false) => self.toggle(&Mark::Underline),
            (Key::Character('x'), true, true) => self.toggle(&Mark::Strike),
            (Key::Character('z'), true, false) => self.undo(),
            (Key::Character('z'), true, true) | (Key::Character('y'), true, false) => self.redo(),
            (Key::Tab, false, is_back) => {
                if !untrack(|| self.line()).is_item() {
                    return false;
                }
                if is_back {
                    self.outdent();
                } else {
                    self.indent();
                }
            }
            _ => return false,
        }
        true
    }

    fn copy(&self, part: Range<usize>) -> String {
        self.text.with_untracked(|text| text.slice(part).to_html())
    }

    fn paste(&self, html: &str) {
        self.insert(RichText::from_html(html));
    }

    fn steps(&self) -> StyledInput {
        untrack(|| StyledInput {
            can_undo: self.can_undo(),
            can_redo: self.can_redo(),
        })
    }
}

impl Boxes for Editor {
    fn all(&self) -> Vec<KeptBox> {
        self.text.with_untracked(RichText::boxes)
    }

    fn tap(&self, line: usize) {
        haptic(Haptic::Light);
        self.change(|text, _| text.check(line));
    }
}
