//! Text selection by touch: handles, edit menu and loupe.

use std::ops::Range;
use std::time::{Duration, Instant};

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene, Transform};
use aratu_text::Position;

use super::Host;
use super::fields::field::Field;
use super::flush::{intersection, snap};
use crate::clock;
use crate::system::{System, system};

const HANDLE_REACH: f32 = 26.0;
const CARET_HANDLE_REACH: f32 = 16.0;
const AUTOSCROLL_EDGE: f32 = 24.0;
const AUTOSCROLL_INTERVAL: Duration = Duration::from_millis(60);
const CARET_HANDLE_DURATION: Duration = Duration::from_secs(4);
const DROP_SIZE: f32 = 22.0;
const PIN_BAR_WIDTH: f32 = 2.0;
const PIN_BALL_SIZE: f32 = 11.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HandleStyle {
    Drops,
    Pins,
}

struct Grab {
    offset: [f32; 2],
    word: Option<Range<usize>>,
    moved: bool,
    from_long_press: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SelectionEnd {
    row: Rect,
    kind: EndKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EndKind {
    Start,
    End,
    Caret,
}

impl SelectionEnd {
    fn bottom(&self) -> [f32; 2] {
        [self.row.x, self.row.y + self.row.h]
    }

    fn middle(&self, style: HandleStyle) -> [f32; 2] {
        let [x, foot] = self.bottom();
        match (style, self.kind) {
            (HandleStyle::Drops, EndKind::Start) => [x - DROP_SIZE / 2.0, foot + DROP_SIZE / 2.0],
            (HandleStyle::Drops, EndKind::End) => [x + DROP_SIZE / 2.0, foot + DROP_SIZE / 2.0],
            (HandleStyle::Drops, EndKind::Caret) => {
                [x, foot + DROP_SIZE * std::f32::consts::FRAC_1_SQRT_2]
            }
            (HandleStyle::Pins, EndKind::Start) => [x, self.row.y - PIN_BALL_SIZE / 2.0],
            (HandleStyle::Pins, _) => [x, foot + PIN_BALL_SIZE / 2.0],
        }
    }

    fn shape(&self, style: HandleStyle) -> [(Rect, f32); 2] {
        let [x, foot] = self.bottom();
        let [x_offset, y_offset] = self.middle(style);
        match style {
            HandleStyle::Drops => {
                let left = if self.kind == EndKind::Start {
                    x - DROP_SIZE
                } else {
                    x
                };
                let corner = if self.kind == EndKind::Start {
                    x - DROP_SIZE / 2.0
                } else {
                    x
                };
                [
                    (Rect::new(left, foot, DROP_SIZE, DROP_SIZE), DROP_SIZE / 2.0),
                    (
                        Rect::new(corner, foot, DROP_SIZE / 2.0, DROP_SIZE / 2.0),
                        0.0,
                    ),
                ]
            }
            HandleStyle::Pins => {
                let ball = [
                    x_offset - PIN_BALL_SIZE / 2.0,
                    y_offset - PIN_BALL_SIZE / 2.0,
                ];
                [
                    (
                        Rect::new(
                            x - PIN_BAR_WIDTH / 2.0,
                            self.row.y,
                            PIN_BAR_WIDTH,
                            self.row.h,
                        ),
                        0.0,
                    ),
                    (
                        Rect::new(ball[0], ball[1], PIN_BALL_SIZE, PIN_BALL_SIZE),
                        PIN_BALL_SIZE / 2.0,
                    ),
                ]
            }
        }
    }
}

struct HandleLayer {
    layer: LayerId,
    quads: [QuadId; 4],
}

impl HandleLayer {
    fn new(scene: &mut Scene) -> Self {
        let layer = scene.push_layer();
        scene[layer].set_hit_testable(false);
        let quads = &mut scene[layer].quads;
        let quads = std::array::from_fn(|_| {
            quads.insert(Rect::default(), QuadStyle::fill(Rgba::TRANSPARENT))
        });
        Self { layer, quads }
    }
}

pub(super) struct Handles {
    pub(super) style: HandleStyle,
    is_shown: bool,
    shows_menu: bool,
    touched: Instant,
    grab: Option<Grab>,
    autoscroll: Option<([f32; 2], Instant)>,
    layer: Option<HandleLayer>,
}

impl Default for Handles {
    fn default() -> Self {
        Self {
            style: if system() == System::Iphone {
                HandleStyle::Pins
            } else {
                HandleStyle::Drops
            },
            is_shown: false,
            shows_menu: false,
            touched: clock::now(),
            grab: None,
            autoscroll: None,
            layer: None,
        }
    }
}

impl Handles {
    pub(super) fn is_held(&self) -> bool {
        self.grab.is_some()
    }
}

impl Host {
    fn is_playing(&self) -> bool {
        !self.motions.glides.is_empty() || crate::animation::has_baked()
    }

    pub(super) fn current_selection(&self) -> Option<(usize, Range<usize>)> {
        let node = self.fields.focused?;
        Some((node, self.fields.by_node.get(&node)?.selection()))
    }

    fn has_selection(&self) -> bool {
        let selection = self.current_selection();
        selection.is_some_and(|(_, selection)| !selection.is_empty())
    }

    pub(super) fn show_handles(&mut self, before: Option<(usize, Range<usize>)>) {
        let (now, has_selection) = (self.current_selection(), self.has_selection());
        let again = now.is_some() && now == before && self.fields.handles.is_shown;
        let handles = &mut self.fields.handles;
        handles.shows_menu = has_selection || (again && !handles.shows_menu);
        handles.is_shown = true;
        handles.touched = clock::now();
        self.fields_changed();
    }

    pub(super) fn hide_handles(&mut self) {
        if self.fields.handles.is_shown {
            (
                self.fields.handles.is_shown,
                self.fields.handles.shows_menu,
                self.fields.handles.grab,
            ) = (false, false, None);
            self.fields_changed();
        }
    }

    pub(super) fn close_menu(&mut self) {
        self.fields.handles.shows_menu = false;
    }

    pub(super) fn selection_changed(&mut self) {
        self.fields.handles.shows_menu = self.fields.handles.is_shown && self.has_selection();
    }

    fn caret_row_rect(&self, node: usize, at: Position) -> Option<(Rect, Rect)> {
        let (layer, line) = self.caret_line(node, at)?;
        let pane = self.panes.of_layer.get(layer)?;
        Some((self.to_window_rect(pane, line), self.field_viewport(node)?))
    }

    fn selection_end(&self, node: usize, at: Position, kind: EndKind) -> Option<SelectionEnd> {
        let (row, shown) = self.caret_row_rect(node, at)?;
        let middle = row.y + row.h / 2.0;
        let x_offset =
            shown.x - PIN_BAR_WIDTH <= row.x && row.x <= shown.x + shown.w + PIN_BAR_WIDTH;
        let seen = x_offset && shown.y <= middle && middle <= shown.y + shown.h;
        seen.then_some(SelectionEnd { row, kind })
    }

    fn selection_ends(&self) -> [Option<SelectionEnd>; 2] {
        let Some((node, selection)) = self.current_selection() else {
            return [None, None];
        };
        if selection.is_empty() {
            let editable = self
                .fields
                .by_node
                .get(&node)
                .is_some_and(Field::is_editable);
            let caret =
                editable.then(|| self.selection_end(node, selection.end.into(), EndKind::Caret));
            return [caret.flatten(), None];
        }
        let end = Position {
            byte: selection.end,
            upstream: true,
        };
        [
            self.selection_end(node, selection.start.into(), EndKind::Start),
            self.selection_end(node, end, EndKind::End),
        ]
    }

    fn visible_handles(&self) -> [Option<SelectionEnd>; 2] {
        let handles = &self.fields.handles;
        if !handles.is_shown || self.is_playing() {
            return [None, None];
        }
        let since = clock::now().saturating_duration_since(handles.touched);
        let recently = handles.is_held() || since < CARET_HANDLE_DURATION;
        let caret_too = handles.style == HandleStyle::Drops && recently;
        self.selection_ends()
            .map(|end| end.filter(|end| end.kind != EndKind::Caret || caret_too))
    }

    pub(super) fn grab_handle(&mut self, [x, y]: [f32; 2]) -> bool {
        let style = self.fields.handles.style;
        let distance = |end: &SelectionEnd| {
            let [x_offset, y_offset] = end.middle(style);
            let reach = if end.kind == EndKind::Caret {
                CARET_HANDLE_REACH
            } else {
                HANDLE_REACH
            };
            (x_offset - x).hypot(y_offset - y) / reach
        };
        let handles = self.visible_handles().into_iter().flatten();
        let nearest = handles.min_by(|a, b| distance(a).total_cmp(&distance(b)));
        let Some(end) = nearest.filter(|end| distance(end) <= 1.0) else {
            return false;
        };
        let Some((node, selection)) = self.current_selection() else {
            return false;
        };
        let field = self
            .fields
            .by_node
            .get_mut(&node)
            .expect("the focused field");
        match end.kind {
            EndKind::Start => field.select(selection.end, selection.start),
            EndKind::End => field.select(selection.start, selection.end),
            EndKind::Caret => {}
        }
        self.fields.handles.grab = Some(Grab {
            offset: [end.row.x - x, end.row.y + end.row.h / 2.0 - y],
            word: None,
            moved: false,
            from_long_press: false,
        });
        self.fields_changed();
        true
    }

    pub(super) fn extend_selection(&mut self, [x, y]: [f32; 2]) -> bool {
        let [x_offset, y_offset] = match (&mut self.fields.handles.grab, self.fields.selecting) {
            (Some(grab), _) => {
                grab.moved = true;
                grab.offset
            }
            (None, Some(_)) => [0.0, 0.0],
            (None, None) => return false,
        };
        let at = [x + x_offset, y + y_offset];
        self.fields.handles.autoscroll = Some((at, clock::now() + AUTOSCROLL_INTERVAL));
        self.select_to_point(at);
        true
    }

    pub(super) fn stop_selecting(&mut self) {
        self.fields.selecting = None;
        self.fields.handles.autoscroll = None;
    }

    fn autoscroll_point(&self) -> Option<[f32; 2]> {
        let ([x, y], _) = self.fields.handles.autoscroll?;
        let node = self.fields.focused?;
        let (field, _) = self.field_and_label(node)?;
        let (row, shown) = self.caret_row_rect(node, field.cursor())?;
        let bottom = (shown.y + shown.h).min(self.view.1 - self.fields.keyboard_height);
        let right = shown.x + shown.w;
        let (step, half) = (row.h / 2.0, AUTOSCROLL_EDGE.min(shown.w / 4.0));
        let edge = AUTOSCROLL_EDGE.min((bottom - shown.y) / 4.0);
        match field.is_multiline() {
            true if y > bottom - edge => Some([x, bottom + step]),
            true if y < shown.y + edge => Some([x, shown.y - step]),
            false if x > right - half => Some([right + step, y]),
            false if x < shown.x + half => Some([shown.x - step, y]),
            _ => None,
        }
    }

    pub(super) fn next_autoscroll(&self) -> Option<Instant> {
        self.autoscroll_point()?;
        self.fields.handles.autoscroll.map(|(_, next)| next)
    }

    pub(super) fn autoscroll(&mut self, now: Instant) {
        if let Some(to) = self.autoscroll_point()
            && let Some((_, next)) = &mut self.fields.handles.autoscroll
            && now >= *next
        {
            *next = now + AUTOSCROLL_INTERVAL;
            self.select_to_point(to);
        }
    }

    fn select_to_point(&mut self, at: [f32; 2]) {
        let Some((node, selection)) = self.current_selection() else {
            return;
        };
        let to = self.position_under(node, at);
        let Some(grab) = &self.fields.handles.grab else {
            return self.select_to(node, to);
        };
        let word = grab.word.clone();
        let field = self
            .fields
            .by_node
            .get_mut(&node)
            .expect("the focused field");
        let moved = match word {
            Some(word) if to.byte > word.end => field.extend(word.start, to),
            Some(word) if to.byte < word.start => field.extend(word.end, to),
            Some(word) => field.extend(word.start, word.end.into()),
            None if selection.is_empty() => field.move_to(to),
            None => field.drag_to(to),
        };
        if moved {
            self.show_edit(node);
        }
    }

    pub(super) fn release_handle(&mut self) -> Option<bool> {
        self.fields.handles.autoscroll = None;
        let grab = self.fields.handles.grab.take()?;
        let brings_menu = if grab.from_long_press {
            self.offers_menu_after_hold()
        } else {
            !grab.moved && !self.fields.handles.shows_menu
        };
        self.fields.handles.shows_menu = self.has_selection() || brings_menu;
        self.fields.handles.touched = clock::now();
        self.fields_changed();
        Some(grab.from_long_press)
    }

    // UIKit moves the caret with a finger that stays, and then only offers to paste in an empty field.
    fn offers_menu_after_hold(&self) -> bool {
        let is_empty = |node: usize| self.fields[node].editing.text.is_empty();
        let style = self.fields.handles.style;
        style == HandleStyle::Drops || self.editing_field().is_some_and(is_empty)
    }

    pub(super) fn long_press_text(&mut self, node: usize, at: [f32; 2]) {
        let to = self.position_under(node, at);
        let style = self.fields.handles.style;
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        field.end_composition();
        let word = if style == HandleStyle::Drops || !field.is_editable() {
            Some(field.word_at(to.byte)).filter(|word| !word.is_empty())
        } else {
            None
        };
        match &word {
            Some(word) => field.select(word.start, word.end),
            None => {
                field.move_to(to);
            }
        }
        self.fields.focused = Some(node);
        self.fields.handles.is_shown = true;
        self.fields.handles.shows_menu = false;
        self.fields.handles.grab = Some(Grab {
            offset: [0.0, 0.0],
            word,
            moved: false,
            from_long_press: true,
        });
        self.show_edit(node);
    }

    pub(super) fn menu_area(&self) -> Option<[f32; 4]> {
        let moves =
            self.fields.handles.is_held() || self.is_playing() || self.needs_inertia_frames();
        if !self.fields.handles.shows_menu || moves || self.is_dragging() {
            return None;
        }
        let (node, selection) = self.current_selection()?;
        let end = Position {
            byte: selection.end,
            upstream: !selection.is_empty(),
        };
        let (first, shown) = self.caret_row_rect(node, selection.start.into())?;
        let (last, _) = self.caret_row_rect(node, end)?;
        let (left, right) = if first.y == last.y {
            (first.x, last.x)
        } else {
            (shown.x, shown.x + shown.w)
        };
        let bottom = last.y + last.h;
        let area = Rect::new(
            left,
            first.y,
            (right - left).max(PIN_BAR_WIDTH),
            bottom - first.y,
        );
        let Rect { x, y, w, h } = intersection(area, shown);
        let [above, below] = match self.fields.handles.style {
            HandleStyle::Drops => [0.0, DROP_SIZE],
            HandleStyle::Pins if selection.is_empty() => [0.0, 0.0],
            HandleStyle::Pins => [PIN_BALL_SIZE, PIN_BALL_SIZE],
        };
        (h > 0.0).then_some([x, y - above, w, above + h + below])
    }

    pub(super) fn loupe_area(&self) -> Option<[f32; 4]> {
        let grab = self.fields.handles.grab.as_ref()?;
        (grab.moved || grab.from_long_press).then(|| self.caret_area())?
    }

    pub(super) fn place_handles(&mut self, scene: &mut Scene, scale: f32) {
        let style = self.fields.handles.style;
        let ends = self.visible_handles();
        if self.fields.handles.layer.is_none() && ends.iter().all(Option::is_none) {
            return;
        }
        let color = self
            .fields
            .focused
            .and_then(|node| self.fields.by_node.get(&node));
        let color = color.map_or(Rgba::TRANSPARENT, |field| field.colors.tint());
        let handles = self
            .fields
            .handles
            .layer
            .get_or_insert_with(|| HandleLayer::new(scene));
        let layer = &mut scene[handles.layer];
        let caret = ends[0].filter(|end| end.kind == EndKind::Caret);
        layer.set_transform(caret.map_or(Transform::IDENTITY, |caret| {
            Transform::around(caret.bottom(), 1.0, std::f32::consts::FRAC_PI_4)
        }));
        let shapes =
            ends.map(|end| end.map_or([(Rect::default(), 0.0); 2], |end| end.shape(style)));
        for (quad, (rect, radius)) in handles.quads.iter().zip(shapes.into_iter().flatten()) {
            layer.quads.set_rect(*quad, snap(rect, scale));
            layer
                .quads
                .set_style(*quad, QuadStyle::fill(color).radius(radius));
        }
    }
}
