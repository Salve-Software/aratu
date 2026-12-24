//! The caret, the selection and the composition underline.

use std::time::{Duration, Instant};

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_text::Position;
use rustc_hash::FxHashMap;

use crate::clock;
use crate::host::Host;
use crate::host::flush::{intersection, snap_from};

const BLINK: Duration = Duration::from_millis(530);
pub(crate) const CARET_WIDTH: f32 = 2.0;
const UNDERLINE_HEIGHT: f32 = 1.0;
const UNDERLINE_LEVEL: f32 = 0.86;

pub(crate) struct TextMarks {
    quads: Vec<QuadId>,
    style: QuadStyle,
    is_restyled: bool,
}

impl TextMarks {
    pub(crate) fn new(color: Rgba) -> Self {
        Self {
            quads: Vec::new(),
            style: QuadStyle::fill(color),
            is_restyled: false,
        }
    }

    pub(crate) fn recolor(&mut self, color: Rgba) {
        self.style = QuadStyle::fill(color);
        self.is_restyled = true;
    }

    fn place(
        &mut self,
        scene: &mut Scene,
        nodes: &mut FxHashMap<(LayerId, QuadId), usize>,
        (layer, words): (LayerId, usize),
        rects: &[Rect],
    ) {
        let quads = &mut scene[layer].quads;
        if std::mem::take(&mut self.is_restyled) {
            for quad in &self.quads {
                quads.set_style(*quad, self.style);
            }
        }
        while self.quads.len() < rects.len() {
            let quad = quads.insert(Rect::default(), self.style);
            nodes.insert((layer, quad), words);
            self.quads.push(quad);
        }
        let rects = rects.iter().copied();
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
    fn blink_count(&self, now: Instant) -> u32 {
        let since = now.saturating_duration_since(self.fields.blink_from);
        (since.as_millis() / BLINK.as_millis()) as u32
    }

    pub(crate) fn next_blink(&self, now: Instant) -> Option<Instant> {
        self.editing_field()?;
        Some(self.fields.blink_from + BLINK * (self.blink_count(now) + 1))
    }

    pub(crate) fn caret_rect(&self) -> Option<(LayerId, Rect)> {
        let node = self.fields.focused?;
        let (field, label) = self.field_and_label(node)?;
        let (_, at) = self.visible_caret_line(node, field.shown_cursor())?;
        let x = (at.x - CARET_WIDTH / 2.0).max(label.origin[0]);
        Some((field.layer, Rect::new(x, at.y, CARET_WIDTH, at.h)))
    }

    pub(crate) fn field_viewport(&self, node: usize) -> Option<Rect> {
        let field = self.fields.by_node.get(&node)?;
        let pane = self.panes.of_layer.get(field.layer)?;
        let window = Rect::new(0.0, 0.0, self.view.0, self.view.1);
        let clip = self.panes[pane].clip.unwrap_or(window);
        Some(match field.inside {
            Some(_) => clip,
            None => intersection(
                clip,
                self.to_window_rect(pane, self.nodes.frames[field.words]),
            ),
        })
    }

    pub(crate) fn caret_line(&self, node: usize, at: Position) -> Option<(LayerId, Rect)> {
        let byte = self.fields.by_node.get(&node)?.to_shown(at.byte);
        self.visible_caret_line(node, Position { byte, ..at })
    }

    fn visible_caret_line(&self, node: usize, at: Position) -> Option<(LayerId, Rect)> {
        let (field, label) = self.field_and_label(node)?;
        let [left, down] = label.origin;
        let [x, top, height] = label.paragraph.caret(&label.content, at);
        Some((field.layer, Rect::new(left + x, down + top, 0.0, height)))
    }

    pub(crate) fn caret_area(&self) -> Option<[f32; 4]> {
        let (layer, caret) = self.caret_rect()?;
        let caret = match self.panes.of_layer.get(layer) {
            Some(pane) => self.to_window_rect(pane, caret),
            None => caret,
        };
        Some([caret.x, caret.y, caret.w, caret.h])
    }

    fn highlights(&self) -> (Vec<Rect>, Vec<Rect>) {
        let (mut selection, mut mark) = (Vec::new(), Vec::new());
        let focused = self.fields.focused;
        if let Some((field, label)) = focused.and_then(|node| self.field_and_label(node)) {
            let [left, top] = label.origin;
            let text = label.content.as_str();
            label
                .paragraph
                .highlight(text, field.shown_selection(), |rect| {
                    push_or_extend(&mut selection, rect.at(left + rect.x, top + rect.y));
                });
            label
                .paragraph
                .highlight(text, field.shown_composition(), |rect| {
                    let down = top + rect.y + rect.h * UNDERLINE_LEVEL;
                    mark.push(Rect::new(left + rect.x, down, rect.w, UNDERLINE_HEIGHT));
                });
        }
        (selection, mark)
    }

    pub(crate) fn place_fields(&mut self, scene: &mut Scene, scale: f32) {
        if !self.fields.stale && self.fields.focused.is_none() {
            return;
        }
        self.fields.stale = false;
        let (mut selection, mut mark) = self.highlights();
        let shows = self.blink_count(clock::now()).is_multiple_of(2) && selection.is_empty();
        let caret = self.editing_field().filter(|_| shows);
        let caret = caret.and_then(|_| self.caret_rect());
        let mut caret = caret.map(|(_, caret)| caret);
        if let Some(field) = self
            .fields
            .focused
            .and_then(|node| self.fields.by_node.get(&node))
        {
            let corner = self.panes.corner_of(field.layer);
            for rect in selection.iter_mut().chain(&mut mark).chain(&mut caret) {
                *rect = snap_from(corner, *rect, scale);
            }
        }
        for (node, field) in &mut self.fields.by_node {
            let text = (field.layer, field.words);
            let [selection, mark, caret] = if self.fields.focused == Some(*node) {
                [&selection[..], &mark[..], caret.as_slice()]
            } else {
                [&[][..]; 3]
            };
            let nodes = &mut self.boxes.by_quad;
            field.selection.place(scene, nodes, text, selection);
            field.mark.place(scene, nodes, text, mark);
            field.caret.place(scene, nodes, text, caret);
        }
        self.place_handles(scene, scale);
    }
}

fn push_or_extend(rects: &mut Vec<Rect>, rect: Rect) {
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
