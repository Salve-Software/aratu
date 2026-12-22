//! The caret, the selection and the line under a composition, over the text of a field.

use std::time::{Duration, Instant};

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_text::Position;
use rustc_hash::FxHashMap;

use crate::clock;
use crate::host::Host;
use crate::host::placing::{intersection, snap};

/// How long the caret shows, and then how long it hides, while nothing is typed.
const BLINK: Duration = Duration::from_millis(530);
pub(crate) const CARET_WIDTH: f32 = 2.0;

/// The line under what an input method is composing, and how far down the line box it sits.
const MARK_HEIGHT: f32 = 1.0;
const MARK_LEVEL: f32 = 0.86;

/// The quads of one kind of mark over a field's text, as many as it ever needed at once.
pub(crate) struct Marks {
    quads: Vec<QuadId>,
    style: QuadStyle,
    restyled: bool,
}

impl Marks {
    pub(crate) fn new(color: Rgba) -> Self {
        Self {
            quads: Vec::new(),
            style: QuadStyle::fill(color),
            restyled: false,
        }
    }

    /// Gives the marks another color, from the next time they are placed.
    pub(crate) fn recolor(&mut self, color: Rgba) {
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

    pub(crate) fn remove(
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

impl Host {
    /// How many times the caret has shown or hidden since it was last moved.
    fn blinks(&self, now: Instant) -> u32 {
        let since = now.saturating_duration_since(self.fields.blink_from);
        (since.as_millis() / BLINK.as_millis()) as u32
    }

    /// When the caret next shows or hides, while a field that takes writing has the focus.
    pub(crate) fn next_blink(&self, now: Instant) -> Option<Instant> {
        self.writing()?;
        Some(self.fields.blink_from + BLINK * (self.blinks(now) + 1))
    }

    /// The caret of the focused field, where its text is laid out, and the layer of that.
    pub(crate) fn caret_rect(&self) -> Option<(LayerId, Rect)> {
        let node = self.fields.focused?;
        let (field, label) = self.field_and_label(node)?;
        let (_, at) = self.line_shown_at(node, field.shown_cursor())?;
        let x = (at.x - CARET_WIDTH / 2.0).max(label.origin[0]);
        Some((field.layer, Rect::new(x, at.y, CARET_WIDTH, at.h)))
    }

    /// Where a field shows its text in the window: its scroll element, or its text within its pane.
    pub(crate) fn field_shown(&self, node: usize) -> Option<Rect> {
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
    pub(crate) fn line_at(&self, node: usize, at: Position) -> Option<(LayerId, Rect)> {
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
    pub(crate) fn caret_area(&self) -> Option<[f32; 4]> {
        let (layer, caret) = self.caret_rect()?;
        let caret = match self.panes.of_layer.get(&layer) {
            Some(pane) => self.shown_rect(*pane, caret),
            None => caret,
        };
        Some([caret.x, caret.y, caret.w, caret.h])
    }

    /// What is selected in the focused field, and the lines under what is being composed there.
    fn highlights(&self) -> (Vec<Rect>, Vec<Rect>) {
        let (mut selection, mut mark) = (Vec::new(), Vec::new());
        let focused = self.fields.focused;
        if let Some((field, label)) = focused.and_then(|node| self.field_and_label(node)) {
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
        (selection, mark)
    }

    /// Puts each field's caret and selection where its text is now, or hides them.
    pub(crate) fn place_fields(&mut self, scene: &mut Scene, scale: f32) {
        if !self.fields.stale && self.fields.focused.is_none() {
            return;
        }
        self.fields.stale = false;
        let (selection, mark) = self.highlights();
        let shows = self.blinks(clock::now()).is_multiple_of(2) && selection.is_empty();
        let caret = self.writing().filter(|_| shows);
        let caret = caret.and_then(|_| self.caret_rect());
        let caret = caret.map(|(_, caret)| caret);
        for (node, field) in &mut self.fields.by_node {
            let text = (field.layer, field.words);
            let [selection, mark, caret] = match self.fields.focused == Some(*node) {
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
