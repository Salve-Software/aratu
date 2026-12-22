use std::ops::Range;
use std::time::{Duration, Instant};

use aratu_reactive::Signal;
use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_shell::{EditState, Key, Keyboard, Modifiers, TextInput};
use aratu_text::{Paragraph, Position};
use rustc_hash::FxHashMap;
use unicode_segmentation::UnicodeSegmentation;

use super::Host;
use super::bindings::Binding;
use super::handles::Handles;
use super::labels::Label;
use super::nodes::NodeRef;
use super::placing::{intersection, snap};
use crate::clock;
use crate::editing::{Editing, Unit};
use crate::element::fields::{FieldSpec, Submit};

/// How long the caret shows, and then how long it hides, while nothing is typed.
const BLINK: Duration = Duration::from_millis(530);
pub(crate) const CARET_WIDTH: f32 = 2.0;
/// What a secure field shows in place of each character.
const MASK: &str = "\u{2022}";
/// The line under what an input method is composing, and how far down the line box it sits.
const MARK_HEIGHT: f32 = 1.0;
const MARK_LEVEL: f32 = 0.86;

/// The quads of one kind of mark over a field's text, as many as it ever needed at once.
struct Marks {
    quads: Vec<QuadId>,
    style: QuadStyle,
    restyled: bool,
}

impl Marks {
    fn new(color: Rgba) -> Self {
        Self {
            quads: Vec::new(),
            style: QuadStyle::fill(color),
            restyled: false,
        }
    }

    /// Gives the marks another color, from the next time they are placed.
    fn recolor(&mut self, color: Rgba) {
        self.style = QuadStyle::fill(color);
        self.restyled = true;
    }

    /// Puts a quad on each rectangle; a press on one is a press on the text, `words`.
    fn place(
        &mut self,
        scene: &mut Scene,
        nodes: &mut FxHashMap<(LayerId, QuadId), usize>,
        (layer, words): (LayerId, usize),
        rects: &[Rect],
        scale: f32,
    ) {
        let quads = &mut scene[layer].quads;
        if std::mem::take(&mut self.restyled) {
            for quad in &self.quads {
                quads.set_style(*quad, self.style);
            }
        }
        while self.quads.len() < rects.len() {
            let quad = quads.insert(Rect::default(), self.style);
            nodes.insert((layer, quad), words);
            self.quads.push(quad);
        }
        let rects = rects.iter().map(|rect| snap(*rect, scale));
        let rects = rects.chain(std::iter::repeat(Rect::default()));
        for (quad, rect) in self.quads.iter().zip(rects) {
            quads.set_rect(*quad, rect);
        }
    }

    fn remove(
        self,
        scene: &mut Scene,
        nodes: &mut FxHashMap<(LayerId, QuadId), usize>,
        layer: LayerId,
    ) {
        for quad in self.quads {
            scene[layer].quads.remove(quad);
            nodes.remove(&(layer, quad));
        }
    }
}

/// A text field: its signal, if it writes, the edit in progress, its text's node and marks over it.
pub(super) struct Field {
    value: Option<Signal<String>>,
    focused: Option<Signal<bool>>,
    editing: Editing,
    upstream: bool,
    goal: Option<f32>,
    composing: String,
    marked: Option<Range<usize>>,
    placeholder: String,
    on_submit: Option<Submit>,
    keyboard: Keyboard,
    secure: bool,
    multiline: bool,
    ink: Rgba,
    tint: Option<Rgba>,
    inside: Option<usize>,
    words: usize,
    layer: LayerId,
    selection: Marks,
    caret: Marks,
    mark: Marks,
}

impl Field {
    /// Whether the field takes writing; one that does not is only selected and copied.
    pub(super) fn writes(&self) -> bool {
        self.value.is_some()
    }

    /// Where an edit of the field goes, with the text it leaves.
    fn written(&self) -> Option<(Signal<String>, String)> {
        Some((self.value?, self.editing.text.clone()))
    }

    pub(super) fn placeholder(&self) -> &str {
        &self.placeholder
    }

    pub(super) fn tint(&self) -> Rgba {
        self.tint.unwrap_or(self.ink)
    }

    pub(super) fn is_secure(&self) -> bool {
        self.secure
    }

    pub(super) fn is_multiline(&self) -> bool {
        self.multiline
    }

    pub(super) fn selection(&self) -> Range<usize> {
        self.editing.selection()
    }

    /// Where the caret is in the text.
    pub(super) fn cursor(&self) -> Position {
        Position {
            byte: self.editing.cursor,
            upstream: self.upstream,
        }
    }

    pub(super) fn word_at(&self, at: usize) -> Range<usize> {
        self.editing.word_at(at)
    }

    /// Selects from a byte to another, where the caret goes.
    pub(super) fn select(&mut self, anchor: usize, cursor: usize) {
        (self.editing.anchor, self.editing.cursor) = (anchor, cursor);
        self.upstream = cursor > anchor;
    }

    /// Selects from a byte to a place, where the caret goes; `false` when it was so.
    pub(super) fn extend(&mut self, anchor: usize, to: Position) -> bool {
        let before = (self.editing.anchor, self.editing.cursor);
        self.editing.anchor = anchor;
        self.editing.place(to.byte, true);
        self.upstream = to.upstream;
        before != (self.editing.anchor, self.editing.cursor)
    }

    pub(super) fn move_to(&mut self, to: Position) -> bool {
        let before = (self.editing.cursor, self.upstream);
        self.editing.place(to.byte, false);
        self.upstream = to.upstream;
        before != (self.editing.cursor, self.upstream)
    }

    /// Takes the end of the selection the caret is at to a place, but never to the other end.
    pub(super) fn pull_to(&mut self, to: Position) -> bool {
        let (before, upstream) = (self.editing.clone(), self.upstream);
        let pulled = self.extend(before.anchor, to);
        if self.editing.selection().is_empty() {
            (self.editing, self.upstream) = (before, upstream);
            return false;
        }
        pulled
    }

    /// What the field holds as others may read it: masked when it is secure.
    pub(super) fn readable(&self) -> String {
        self.masked(&self.editing.text)
    }

    /// Where the selection starts and where the cursor is, in UTF-16 units of `readable`.
    pub(super) fn selected_in_utf16(&self) -> [usize; 2] {
        let shown = self.readable();
        let place = |at| shown[..self.shown_index(at)].encode_utf16().count();
        [self.editing.anchor, self.editing.cursor].map(place)
    }

    fn masked(&self, text: &str) -> String {
        match self.secure {
            true => MASK.repeat(text.graphemes(true).count()),
            false => text.to_owned(),
        }
    }

    /// Where an offset in the text is in what the label shows of it.
    fn shown_index(&self, at: usize) -> usize {
        match self.secure {
            true => self.editing.text[..at].graphemes(true).count() * MASK.len(),
            false => at,
        }
    }

    /// Where an offset in what the label shows is in the text.
    fn typed_index(&self, at: usize) -> usize {
        if self.editing.text.is_empty() {
            return 0;
        }
        match self.secure {
            true => self
                .editing
                .text
                .grapheme_indices(true)
                .nth(at / MASK.len())
                .map_or(self.editing.text.len(), |(start, _)| start),
            false => at,
        }
    }

    /// Where the caret is in what the label shows, after a composition at the cursor.
    fn shown_cursor(&self) -> Position {
        if self.shows_placeholder() {
            return Position::default();
        }
        let composing = self.masked(&self.composing).len();
        Position {
            byte: self.shown_index(self.editing.cursor) + composing,
            upstream: self.upstream,
        }
    }

    fn shows_placeholder(&self) -> bool {
        self.editing.text.is_empty() && self.composing.is_empty()
    }

    /// What the label shows: the text with the composition at the cursor, or the placeholder.
    fn shown(&self) -> String {
        if self.shows_placeholder() {
            return self.placeholder.clone();
        }
        let mut shown = self.masked(&self.editing.text);
        let composing = self.masked(&self.composing);
        shown.insert_str(self.shown_index(self.editing.cursor), &composing);
        shown
    }

    /// The part of what the label shows that is selected.
    fn selected(&self) -> Range<usize> {
        let selection = self.editing.selection();
        match self.composing.is_empty() {
            true => self.shown_index(selection.start)..self.shown_index(selection.end),
            false => 0..0,
        }
    }

    /// The part of what the label shows that is being composed.
    fn composed(&self) -> Range<usize> {
        match (&self.marked, self.composing.is_empty()) {
            (None, true) => 0..0,
            (Some(marked), true) => self.shown_index(marked.start)..self.shown_index(marked.end),
            (_, false) => self.shown_index(self.editing.cursor)..self.shown_cursor().byte,
        }
    }

    /// The text itself, with a composition at the cursor in it, for the input method.
    fn state(&self) -> EditState {
        if self.composing.is_empty() {
            return EditState {
                text: self.editing.text.clone(),
                anchor: self.editing.anchor,
                cursor: self.editing.cursor,
                composing: self.marked.clone(),
            };
        }
        let start = self.editing.cursor;
        let cursor = start + self.composing.len();
        let mut text = self.editing.text.clone();
        text.insert_str(start, &self.composing);
        EditState {
            text,
            anchor: cursor,
            cursor,
            composing: Some(start..cursor),
        }
    }

    /// Text as the field takes it: its own line breaks, or blanks when it has a single line.
    fn accepted(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\n");
        text.replace(['\r', '\n'], if self.multiline { "\n" } else { " " })
    }

    /// Ends what an input method was composing, and with it the way up or down of the caret.
    pub(super) fn settle(&mut self) {
        self.composing.clear();
        self.marked = None;
        self.upstream = false;
        self.goal = None;
    }
}

/// What an edit leaves for after the host is released.
#[derive(Default)]
pub(crate) struct Edited {
    pub(crate) write: Option<(Signal<String>, String)>,
    pub(crate) submit: Option<usize>,
    pub(crate) copy: Option<String>,
}

fn faint(ink: Rgba) -> Rgba {
    let Rgba([red, green, blue, alpha]) = ink;
    Rgba::new(red, green, blue, (u16::from(alpha) * 2 / 5) as u8)
}

/// Adds a rectangle to others, or to the last when it goes on right under it.
fn stack(rects: &mut Vec<Rect>, rect: Rect) {
    match rects.last_mut() {
        Some(above)
            if (above.x, above.w) == (rect.x, rect.w)
                && (above.y + above.h - rect.y).abs() < 0.01 =>
        {
            above.h += rect.h;
        }
        _ => rects.push(rect),
    }
}

/// Where a key takes the caret of a text laid out in rows.
#[derive(Clone, Copy)]
enum Way {
    RowStart,
    RowEnd,
    Up,
    Down,
}

/// The place `way` of a caret, and how far across to stay when it goes up or down again.
fn follow(
    way: Way,
    paragraph: &Paragraph,
    text: &str,
    from: Position,
    goal: Option<f32>,
) -> (Position, Option<f32>) {
    let [x, top, height] = paragraph.caret(text, from);
    let middle = top + height / 2.0;
    match way {
        Way::RowStart => (paragraph.position_at(text, f32::MIN, middle), None),
        Way::RowEnd => (paragraph.position_at(text, f32::MAX, middle), None),
        Way::Up | Way::Down => {
            let goal = goal.unwrap_or(x);
            let (_, bottom) = paragraph.extent();
            let y = match way {
                Way::Up => middle - height,
                _ => middle + height,
            };
            let to = match () {
                () if y < 0.0 => 0.into(),
                () if y >= bottom => text.len().into(),
                () => paragraph.position_at(text, goal, y),
            };
            (to, Some(goal))
        }
    }
}

/// The text fields, the one that is written in, and what follows from that.
pub(super) struct Fields {
    pub(super) by_node: FxHashMap<usize, Field>,
    pub(super) focused: Option<usize>,
    pub(super) told: Option<Option<usize>>,
    pub(super) abandoned: Option<Signal<bool>>,
    pub(super) summons: bool,
    pub(super) blink_from: Instant,
    pub(super) stale: bool,
    pub(super) revision: u64,
    pub(super) selecting: Option<usize>,
    pub(super) revealing: bool,
    pub(super) covered: f32,
    pub(super) handles: Handles,
}

impl Default for Fields {
    fn default() -> Self {
        Self {
            by_node: FxHashMap::default(),
            focused: None,
            told: Some(None),
            abandoned: None,
            summons: false,
            blink_from: clock::now(),
            stale: false,
            revision: 0,
            selecting: None,
            revealing: false,
            covered: 0.0,
            handles: Handles::default(),
        }
    }
}

impl Host {
    /// Makes a field of a node whose only child is its text, or a scroll element with it inside.
    pub(super) fn add_field(&mut self, node: usize, spec: FieldSpec, bindings: &mut Vec<Binding>) {
        let (text, read) = spec.shows.split(String::new());
        let is_followed = read.is_some();
        bindings.extend(read.map(|read| Binding::Field(node, read)));
        bindings.extend(spec.inks.map(|inks| Binding::FieldInk(node, inks)));
        bindings.extend(spec.focused.map(|focused| Binding::Focus(node, focused)));
        let child = self
            .nodes
            .tree
            .children(node)
            .next()
            .expect("a field has text");
        let inside = self.labels.of_node[child].is_none().then_some(child);
        let words = inside.map_or(Some(child), |inside| {
            self.nodes.tree.children(inside).next()
        });
        let words = words.expect("a field scrolls its text");
        let label = self.labels.of_node[words].and_then(|label| self.labels.all[label].as_ref());
        let tint = spec.tint.unwrap_or(spec.ink);
        let Rgba([red, green, blue, _]) = tint;
        self.fields.by_node.insert(
            node,
            Field {
                value: spec.writes,
                focused: spec.focused,
                editing: Editing::default(),
                upstream: false,
                goal: None,
                composing: String::new(),
                marked: None,
                placeholder: spec.placeholder,
                on_submit: spec.on_submit,
                keyboard: spec.keyboard,
                secure: spec.secure,
                multiline: spec.multiline,
                ink: spec.ink,
                tint: spec.tint,
                inside,
                words,
                layer: label.expect("mounted label").layer,
                selection: Marks::new(Rgba::new(red, green, blue, 64)),
                caret: Marks::new(tint),
                mark: Marks::new(spec.ink),
            },
        );
        if !is_followed {
            self.field_value(node, text);
        }
    }

    pub(super) fn remove_field(&mut self, scene: &mut Scene, node: usize) {
        let Some(field) = self.fields.by_node.remove(&node) else {
            return;
        };
        for marks in [field.selection, field.caret, field.mark] {
            marks.remove(scene, &mut self.boxes.by_quad, field.layer);
        }
        self.fields
            .selecting
            .take_if(|selecting| *selecting == node);
        if self.fields.focused == Some(node) {
            self.leave_field();
            self.fields.abandoned = field.focused;
        }
    }

    /// A field and its text as it is laid out.
    pub(super) fn field_and_label(&self, node: usize) -> Option<(&Field, &Label)> {
        let field = self.fields.by_node.get(&node)?;
        let label = self.labels.of_node[field.words]?;
        Some((field, self.labels.all[label].as_ref()?))
    }

    /// The color of a field's text changed, and with it those of the marks that take after it.
    pub(super) fn field_ink(&mut self, node: usize, ink: Rgba) {
        let Some(field) = self
            .fields
            .by_node
            .get_mut(&node)
            .filter(|field| field.ink != ink)
        else {
            return;
        };
        field.ink = ink;
        let tint = field.tint();
        let Rgba([red, green, blue, _]) = tint;
        field.selection.recolor(Rgba::new(red, green, blue, 64));
        field.caret.recolor(tint);
        field.mark.recolor(ink);
        self.show_field(node);
    }

    /// The value the field edits changed; from outside it replaces the edit in progress.
    pub(super) fn field_value(&mut self, node: usize, text: String) {
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        if field.editing.text != text {
            field.editing.replace_text(text);
            field.settle();
        }
        self.show_field(node);
    }

    fn show_field(&mut self, node: usize) {
        let Some(field) = self.fields.by_node.get(&node) else {
            return;
        };
        let (shown, words) = (field.shown(), field.words);
        let ink = match field.shows_placeholder() {
            true => faint(field.ink),
            false => field.ink,
        };
        self.set_text(words, shown);
        self.set_ink(words, ink);
        self.touch_fields();
    }

    /// Shows the focused field as it was just edited, with its caret on and in sight.
    pub(super) fn show_edited(&mut self, node: usize) {
        self.fields.blink_from = clock::now();
        self.fields.revealing = true;
        self.show_field(node);
    }

    /// Something about the fields or their focus changed.
    pub(super) fn touch_fields(&mut self) {
        self.fields.stale = true;
        self.fields.revision = self.fields.revision.wrapping_add(1);
    }

    /// The field under a point, if any.
    pub(super) fn field_at(&self, scene: &Scene, x: f32, y: f32) -> Option<usize> {
        let hit = scene.hit_test(x, y)?;
        let node = self.boxes.by_quad.get(&(hit.layer, hit.quad)).copied();
        let mut nodes = self.ancestors(node);
        nodes.find(|node| self.fields.by_node.contains_key(node))
    }

    /// The place in a field's text nearest to a point of the window.
    pub(super) fn position_under(&self, node: usize, [x, y]: [f32; 2]) -> Position {
        let Some((field, label)) = self.field_and_label(node) else {
            return Position::default();
        };
        let pane = self.panes.of_layer.get(&field.layer);
        let point = pane.and_then(|pane| self.content_at(*pane, [x, y]));
        let [x, y] = point.unwrap_or([x, y]);
        let [left, top] = label.origin;
        let paragraph = &label.paragraph;
        let shown = paragraph.position_at(&label.content, x - left, y - top);
        Position {
            byte: field.typed_index(shown.byte),
            ..shown
        }
    }

    /// Places a caret, or selects a word or a line; a finger's tap on a read-only field is a tap.
    pub(super) fn press_field(
        &mut self,
        scene: &Scene,
        at: [f32; 2],
        presses: u32,
        touch: bool,
    ) -> bool {
        let Some(node) = self.field_at(scene, at[0], at[1]) else {
            return false;
        };
        let at = self.position_under(node, at);
        let field = self.fields.by_node.get_mut(&node).expect("a field");
        field.settle();
        if touch && presses == 1 && !field.writes() {
            field.editing.place(at.byte, false);
            if self.fields.focused == Some(node) {
                self.leave_field();
            }
            return false;
        }
        match presses {
            2 => {
                let word = field.editing.word_at(at.byte);
                field.editing.select(word);
            }
            3.. => {
                let line = field.editing.line_at(at.byte);
                field.editing.select(line);
            }
            _ => {
                field.editing.place(at.byte, false);
                field.upstream = at.upstream;
            }
        }
        self.fields.focused = Some(node);
        self.show_edited(node);
        true
    }

    /// Takes the end of a selection to a place, as the pointer that began it moves.
    pub(super) fn select_to(&mut self, node: usize, to: Position) {
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        if field.extend(field.editing.anchor, to) {
            self.show_edited(node);
        }
    }

    pub(super) fn leave_field(&mut self) {
        self.put_handles_away();
        if self.fields.focused.take().is_some() {
            self.touch_fields();
        }
    }

    /// Has a field focused or not, as its signal says.
    pub(super) fn want_focus(&mut self, node: usize, wanted: bool) {
        match (wanted, self.fields.focused == Some(node)) {
            (true, false) => self.focus_field(node),
            (false, true) => self.leave_field(),
            _ => {}
        }
        self.fields.told = None;
    }

    /// The signals of the fields with what to say, if another has the focus than was told.
    pub(super) fn refocused(&mut self) -> Vec<(Signal<bool>, bool)> {
        if self.fields.told.replace(self.fields.focused) == Some(self.fields.focused) {
            return Vec::new();
        }
        let left = self.fields.abandoned.take().map(|signal| (signal, false));
        let fields = self.fields.by_node.iter();
        let told = fields.filter_map(|(node, field)| {
            let signal = field.focused?;
            Some((signal, self.fields.focused == Some(*node)))
        });
        told.chain(left).collect()
    }

    /// Focuses a field with its cursor at the end, as its signal or an assistive technology asks.
    pub(super) fn focus_field(&mut self, node: usize) {
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        field.settle();
        self.put_handles_away();
        let field = self.fields.by_node.get_mut(&node).expect("a field");
        let end = field.editing.text.len();
        field.editing.place(end, false);
        self.fields.focused = Some(node);
        self.fields.summons = field.writes();
        self.show_edited(node);
    }

    /// Where a key takes the caret of a field, in its text, and how far across it aims.
    fn way_from(&self, node: usize, way: Way) -> Option<(Position, Option<f32>)> {
        let (field, label) = self.field_and_label(node)?;
        let (paragraph, text) = (&label.paragraph, label.content.as_str());
        let (to, goal) = follow(way, paragraph, text, field.shown_cursor(), field.goal);
        let byte = field.typed_index(to.byte);
        Some((Position { byte, ..to }, goal))
    }

    /// Applies a key to the focused field; one that takes no writing only moves and copies.
    pub(super) fn key_field(&mut self, key: Key, modifiers: Modifiers) -> Edited {
        let mut edited = Edited::default();
        let Some(node) = self.fields.focused else {
            return edited;
        };
        let writes = matches!(key, Key::Backspace | Key::Delete | Key::Enter)
            || (modifiers.command && key == Key::Character('x'));
        if writes && !self.fields.by_node[&node].writes() {
            return edited;
        }
        self.put_handles_away();
        let field = self
            .fields
            .by_node
            .get_mut(&node)
            .expect("the focused field");
        let goal = field.goal;
        if !field.composing.is_empty() || field.marked.is_some() {
            field.settle();
            self.show_field(node);
        }
        let [start, end] = [Way::RowStart, Way::RowEnd].map(|way| self.way_from(node, way));
        let line = match (start, end) {
            (Some((start, _)), Some((end, _))) => start.byte..end.byte,
            _ => 0..0,
        };
        let (many, extend) = (self.fields.by_node[&node].multiline, modifiers.shift);
        let rows = match (many && !modifiers.command, key) {
            (true, Key::Up) => Some(Way::Up),
            (true, Key::Down) => Some(Way::Down),
            _ => None,
        };
        let way = rows.and_then(|way| self.way_from(node, way));
        let field = self
            .fields
            .by_node
            .get_mut(&node)
            .expect("the focused field");
        let before = field.editing.text.clone();
        let whole = Unit::Line(0..before.len());
        let row_end = end.is_some_and(|(end, _)| end.upstream);
        let by = match (modifiers.command, modifiers.alt) {
            (true, _) => Unit::Line(line.clone()),
            (false, true) => Unit::Word,
            (false, false) => Unit::Grapheme,
        };
        let goes_to_end = key == Key::End || (key == Key::Right && modifiers.command);
        (field.goal, field.upstream) = (None, goes_to_end && row_end);
        let editing = &mut field.editing;
        match key {
            Key::Up | Key::Down if way.is_some() => {
                let (to, across) = way.expect("just looked");
                editing.place(to.byte, extend);
                (field.goal, field.upstream) = (goal.or(across), to.upstream);
            }
            Key::Backspace => editing.backspace(by),
            Key::Delete => editing.delete(by),
            Key::Left => editing.left(by, extend),
            Key::Right => editing.right(by, extend),
            Key::Up => editing.left(whole, extend),
            Key::Down => editing.right(whole, extend),
            Key::Home => editing.left(Unit::Line(line), extend),
            Key::End => editing.right(Unit::Line(line), extend),
            Key::Character('a') if modifiers.command => editing.select(0..before.len()),
            Key::Character('c' | 'x') if modifiers.command && field.secure => return edited,
            Key::Character('c') if modifiers.command => {
                edited.copy = Some(editing.selected().to_owned());
            }
            Key::Character('x') if modifiers.command => {
                edited.copy = Some(editing.selected().to_owned());
                editing.insert("");
            }
            Key::Enter if many && !modifiers.command => editing.insert("\n"),
            Key::Enter => edited.submit = Some(node),
            Key::Escape => {
                self.leave_field();
                return edited;
            }
            Key::Tab | Key::Character(_) => return edited,
        }
        if field.editing.text != before {
            edited.write = field.written();
        }
        self.show_edited(node);
        edited
    }

    /// The focused field, if it takes writing.
    pub(super) fn writing(&self) -> Option<usize> {
        self.fields
            .focused
            .filter(|node| self.fields.by_node[node].writes())
    }

    /// Puts typed or committed text in the focused field.
    pub(super) fn type_field(&mut self, text: &str) -> Edited {
        let Some(node) = self.writing() else {
            return Edited::default();
        };
        self.put_handles_away();
        let field = self
            .fields
            .by_node
            .get_mut(&node)
            .expect("the focused field");
        field.settle();
        let text = field.accepted(text);
        field.editing.insert(&text);
        let write = field.written();
        self.show_edited(node);
        Edited {
            write,
            ..Edited::default()
        }
    }

    /// Replaces all a field holds, focused or not, as an assistive technology writes in it.
    pub(super) fn write_field(&mut self, target: NodeRef, text: &str) -> Edited {
        let (node, holds) = (target.node, self.holds(target));
        let field = self
            .fields
            .by_node
            .get_mut(&node)
            .filter(|field| holds && field.writes());
        let Some(field) = field else {
            return Edited::default();
        };
        field.settle();
        let text = field.accepted(text);
        field.editing.select(0..field.editing.text.len());
        field.editing.insert(&text);
        let write = field.written();
        match self.fields.focused == Some(node) {
            true => {
                self.put_handles_away();
                self.show_edited(node);
            }
            false => self.show_field(node),
        }
        Edited {
            write,
            ..Edited::default()
        }
    }

    /// Shows what an input method composes at the cursor, in place of the selection.
    pub(super) fn compose_field(&mut self, text: &str) -> Edited {
        let Some(node) = self.writing() else {
            return Edited::default();
        };
        self.put_handles_away();
        let field = self
            .fields
            .by_node
            .get_mut(&node)
            .expect("the focused field");
        let mut write = None;
        if !text.is_empty() && !field.editing.selection().is_empty() {
            field.editing.insert("");
            write = field.written();
        }
        field.composing = text.to_owned();
        self.show_edited(node);
        Edited {
            write,
            ..Edited::default()
        }
    }

    /// Takes what an input method says the focused field holds; of a read-only one, the selection.
    pub(super) fn restore_field(&mut self, state: EditState) -> Edited {
        let Some(node) = self.fields.focused else {
            return Edited::default();
        };
        let field = self
            .fields
            .by_node
            .get_mut(&node)
            .expect("the focused field");
        let text = match field.multiline {
            true => state.text,
            false => state.text.replace(['\r', '\n'], " "),
        };
        if !field.writes() && field.editing.text != text {
            return Edited::default();
        }
        field.settle();
        let changed = field.value.filter(|_| field.editing.text != text);
        let write = changed.map(|value| (value, text.clone()));
        let before = field.editing.selection();
        field.editing.restore(text, state.anchor, state.cursor);
        let moved = field.editing.selection() != before;
        let text = &field.editing.text;
        field.marked = state
            .composing
            .filter(|range| text.get(range.clone()).is_some_and(|part| !part.is_empty()));
        match write.is_some() {
            true => self.put_handles_away(),
            false if moved => self.selected_elsewhere(),
            false => {}
        }
        self.show_edited(node);
        Edited {
            write,
            ..Edited::default()
        }
    }

    #[cfg(test)]
    pub(super) fn rewind_fields(&mut self) {
        let fields = self
            .fields
            .by_node
            .values()
            .filter_map(|field| field.inside);
        for inside in fields.collect::<Vec<_>>() {
            if let Some(pane) = self.panes.of_node[inside] {
                self.scroll_to(pane, 0.0);
            }
        }
    }

    /// The focused field for the platform's input method: where its caret is and what it holds.
    pub(super) fn text_input(&self) -> Option<TextInput> {
        let node = self.fields.focused?;
        let (field, label) = self.field_and_label(node)?;
        let (outer, around) = match field.inside {
            Some(inside) => (self.panes[self.panes.of_node[inside]?].parent, inside),
            None => (*self.panes.of_layer.get(&field.layer)?, field.words),
        };
        let text = self.shown_rect(outer, self.nodes.frames[around]);
        Some(TextInput {
            caret: self.caret_area()?,
            frame: [text.x, text.y, text.w, text.h],
            size: label.paragraph.size(),
            state: field.state(),
            keyboard: field.keyboard,
            secure: field.secure,
            multiline: field.multiline,
            read_only: !field.writes(),
            menu: self.menu_area(),
            loupe: self.loupe_area(),
        })
    }

    pub(super) fn take_submit(&mut self, node: usize) -> Option<(Submit, String)> {
        let field = self.fields.by_node.get_mut(&node)?;
        let handler = field.on_submit.take()?;
        Some((handler, field.editing.text.clone()))
    }

    pub(super) fn give_back_submit(&mut self, node: usize, handler: Submit) {
        if let Some(field) = self.fields.by_node.get_mut(&node) {
            field.on_submit = Some(handler);
        }
    }

    fn caret_shows(&self, now: Instant) -> bool {
        let phase = now
            .saturating_duration_since(self.fields.blink_from)
            .as_millis()
            / BLINK.as_millis();
        phase.is_multiple_of(2)
    }

    /// When the caret next shows or hides, while a field that takes writing has the focus.
    pub(super) fn next_blink(&self, now: Instant) -> Option<Instant> {
        self.writing()?;
        let since = now
            .saturating_duration_since(self.fields.blink_from)
            .as_millis();
        let phases = since / BLINK.as_millis() + 1;
        let next = BLINK.as_millis() * phases;
        Some(self.fields.blink_from + Duration::from_millis(next as u64))
    }

    /// The caret of the focused field, where its text is laid out, and the layer of that.
    pub(super) fn caret_rect(&self) -> Option<(LayerId, Rect)> {
        let node = self.fields.focused?;
        let (field, label) = self.field_and_label(node)?;
        let (_, at) = self.line_shown_at(node, field.shown_cursor())?;
        let x = (at.x - CARET_WIDTH / 2.0).max(label.origin[0]);
        Some((field.layer, Rect::new(x, at.y, CARET_WIDTH, at.h)))
    }

    /// Where a field shows its text in the window: its scroll element, or its text within its pane.
    pub(super) fn field_shown(&self, node: usize) -> Option<Rect> {
        let field = self.fields.by_node.get(&node)?;
        let pane = *self.panes.of_layer.get(&field.layer)?;
        let window = Rect::new(0.0, 0.0, self.view.0, self.view.1);
        let clip = self.panes[pane].clip.unwrap_or(window);
        Some(match field.inside {
            Some(_) => clip,
            None => intersection(clip, self.shown_rect(pane, self.nodes.frames[field.words])),
        })
    }

    /// The line, with no width, a caret at a place in the text of a field stands on.
    pub(super) fn line_at(&self, node: usize, at: Position) -> Option<(LayerId, Rect)> {
        let byte = self.fields.by_node.get(&node)?.shown_index(at.byte);
        self.line_shown_at(node, Position { byte, ..at })
    }

    fn line_shown_at(&self, node: usize, at: Position) -> Option<(LayerId, Rect)> {
        let (field, label) = self.field_and_label(node)?;
        let [left, down] = label.origin;
        let [x, top, height] = label.paragraph.caret(&label.content, at);
        Some((field.layer, Rect::new(left + x, down + top, 0.0, height)))
    }

    /// The caret of the focused field in the window, for the input method's window.
    pub(super) fn caret_area(&self) -> Option<[f32; 4]> {
        let (layer, caret) = self.caret_rect()?;
        let caret = match self.panes.of_layer.get(&layer) {
            Some(pane) => self.shown_rect(*pane, caret),
            None => caret,
        };
        Some([caret.x, caret.y, caret.w, caret.h])
    }

    /// Puts each field's caret and selection where its text is now, or hides them.
    pub(super) fn place_fields(&mut self, scene: &mut Scene, scale: f32) {
        if !self.fields.stale && self.fields.focused.is_none() {
            return;
        }
        self.fields.stale = false;
        let blinking_on = self.caret_shows(clock::now());
        let caret = self.writing().and_then(|_| self.caret_rect());
        let caret = caret.map(|(_, caret)| caret);
        let mut selection = Vec::new();
        let mut mark = Vec::new();
        if let Some((field, label)) = self
            .fields
            .focused
            .and_then(|node| self.field_and_label(node))
        {
            let [left, top] = label.origin;
            let text = label.content.as_str();
            label.paragraph.highlight(text, field.selected(), |rect| {
                stack(&mut selection, rect.at(left + rect.x, top + rect.y));
            });
            label.paragraph.highlight(text, field.composed(), |rect| {
                let down = top + rect.y + rect.h * MARK_LEVEL;
                mark.push(Rect::new(left + rect.x, down, rect.w, MARK_HEIGHT));
            });
        }
        let caret = caret.filter(|_| blinking_on && selection.is_empty());
        for (node, field) in &mut self.fields.by_node {
            let (text, focused) = (
                (field.layer, field.words),
                self.fields.focused == Some(*node),
            );
            let [selection, mark, caret] = match focused {
                true => [&selection[..], &mark[..], caret.as_slice()],
                false => [&[][..]; 3],
            };
            let nodes = &mut self.boxes.by_quad;
            field.selection.place(scene, nodes, text, selection, scale);
            field.mark.place(scene, nodes, text, mark, scale);
            field.caret.place(scene, nodes, text, caret, scale);
        }
        self.place_handles(scene, scale);
    }
}
