//! Text selection by touch: handles, edit menu and loupe.

use std::ops::Range;
use std::time::{Duration, Instant};

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene, Transform};
use aratu_text::Position;

use super::Host;
use super::fields::field::Field;
use super::placing::{intersection, snap};
use crate::clock;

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
    by: [f32; 2],
    word: Option<Range<usize>>,
    moved: bool,
    from_hold: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SelectionEnd {
    row: Rect,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Start,
    End,
    Caret,
}

impl SelectionEnd {
    fn foot(&self) -> [f32; 2] {
        [self.row.x, self.row.y + self.row.h]
    }

    fn middle(&self, manner: HandleStyle) -> [f32; 2] {
        let [x, foot] = self.foot();
        match (manner, self.kind) {
            (HandleStyle::Drops, Kind::Start) => [x - DROP_SIZE / 2.0, foot + DROP_SIZE / 2.0],
            (HandleStyle::Drops, Kind::End) => [x + DROP_SIZE / 2.0, foot + DROP_SIZE / 2.0],
            (HandleStyle::Drops, Kind::Caret) => {
                [x, foot + DROP_SIZE * std::f32::consts::FRAC_1_SQRT_2]
            }
            (HandleStyle::Pins, Kind::Start) => [x, self.row.y - PIN_BALL_SIZE / 2.0],
            (HandleStyle::Pins, _) => [x, foot + PIN_BALL_SIZE / 2.0],
        }
    }

    fn shape(&self, manner: HandleStyle) -> [(Rect, f32); 2] {
        let [x, foot] = self.foot();
        let [across, down] = self.middle(manner);
        match manner {
            HandleStyle::Drops => {
                let left = if self.kind == Kind::Start {
                    x - DROP_SIZE
                } else {
                    x
                };
                let corner = if self.kind == Kind::Start {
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
                let ball = [across - PIN_BALL_SIZE / 2.0, down - PIN_BALL_SIZE / 2.0];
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
    pub(super) manner: HandleStyle,
    shown: bool,
    menu: bool,
    touched: Instant,
    grip: Option<Grab>,
    pulled: Option<([f32; 2], Instant)>,
    drawn: Option<HandleLayer>,
}

impl Default for Handles {
    fn default() -> Self {
        Self {
            manner: match cfg!(target_os = "ios") {
                true => HandleStyle::Pins,
                false => HandleStyle::Drops,
            },
            shown: false,
            menu: false,
            touched: clock::now(),
            grip: None,
            pulled: None,
            drawn: None,
        }
    }
}

impl Handles {
    pub(super) fn is_held(&self) -> bool {
        self.grip.is_some()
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

    fn selects(&self) -> bool {
        let selection = self.current_selection();
        selection.is_some_and(|(_, selection)| !selection.is_empty())
    }

    pub(super) fn show_handles(&mut self, before: Option<(usize, Range<usize>)>) {
        let (now, selects) = (self.current_selection(), self.selects());
        let again = now.is_some() && now == before && self.fields.handles.shown;
        let handles = &mut self.fields.handles;
        handles.menu = selects || (again && !handles.menu);
        handles.shown = true;
        handles.touched = clock::now();
        self.fields_changed();
    }

    pub(super) fn hide_handles(&mut self) {
        if self.fields.handles.shown {
            (
                self.fields.handles.shown,
                self.fields.handles.menu,
                self.fields.handles.grip,
            ) = (false, false, None);
            self.fields_changed();
        }
    }

    pub(super) fn close_menu(&mut self) {
        self.fields.handles.menu = false;
    }

    pub(super) fn selection_changed(&mut self) {
        self.fields.handles.menu = self.fields.handles.shown && self.selects();
    }

    fn caret_row_rect(&self, node: usize, at: Position) -> Option<(Rect, Rect)> {
        let (layer, line) = self.caret_line(node, at)?;
        let pane = *self.panes.of_layer.get(&layer)?;
        Some((self.to_window_rect(pane, line), self.field_viewport(node)?))
    }

    fn selection_end(&self, node: usize, at: Position, kind: Kind) -> Option<SelectionEnd> {
        let (row, shown) = self.caret_row_rect(node, at)?;
        let middle = row.y + row.h / 2.0;
        let across = shown.x - PIN_BAR_WIDTH <= row.x && row.x <= shown.x + shown.w + PIN_BAR_WIDTH;
        let seen = across && shown.y <= middle && middle <= shown.y + shown.h;
        seen.then_some(SelectionEnd { row, kind })
    }

    fn selection_ends(&self) -> [Option<SelectionEnd>; 2] {
        let Some((node, selection)) = self.current_selection() else {
            return [None, None];
        };
        if selection.is_empty() {
            let writes = self
                .fields
                .by_node
                .get(&node)
                .is_some_and(Field::is_editable);
            let caret = writes.then(|| self.selection_end(node, selection.end.into(), Kind::Caret));
            return [caret.flatten(), None];
        }
        let end = Position {
            byte: selection.end,
            upstream: true,
        };
        [
            self.selection_end(node, selection.start.into(), Kind::Start),
            self.selection_end(node, end, Kind::End),
        ]
    }

    fn visible_handles(&self) -> [Option<SelectionEnd>; 2] {
        let handles = &self.fields.handles;
        if !handles.shown || self.is_playing() {
            return [None, None];
        }
        let lately = handles.is_held() || handles.touched.elapsed() < CARET_HANDLE_DURATION;
        let caret_too = handles.manner == HandleStyle::Drops && lately;
        self.selection_ends()
            .map(|end| end.filter(|end| end.kind != Kind::Caret || caret_too))
    }

    pub(super) fn grab_handle(&mut self, [x, y]: [f32; 2]) -> bool {
        let manner = self.fields.handles.manner;
        let away = |end: &SelectionEnd| {
            let [across, down] = end.middle(manner);
            let reach = if end.kind == Kind::Caret {
                CARET_HANDLE_REACH
            } else {
                HANDLE_REACH
            };
            (across - x).hypot(down - y) / reach
        };
        let handles = self.visible_handles().into_iter().flatten();
        let nearest = handles.min_by(|a, b| away(a).total_cmp(&away(b)));
        let Some(end) = nearest.filter(|end| away(end) <= 1.0) else {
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
            Kind::Start => field.select(selection.end, selection.start),
            Kind::End => field.select(selection.start, selection.end),
            Kind::Caret => {}
        }
        self.fields.handles.grip = Some(Grab {
            by: [end.row.x - x, end.row.y + end.row.h / 2.0 - y],
            word: None,
            moved: false,
            from_hold: false,
        });
        self.fields_changed();
        true
    }

    pub(super) fn extend_selection(&mut self, [x, y]: [f32; 2]) -> bool {
        let [across, down] = match (&mut self.fields.handles.grip, self.fields.selecting) {
            (Some(grip), _) => {
                grip.moved = true;
                grip.by
            }
            (None, Some(_)) => [0.0, 0.0],
            (None, None) => return false,
        };
        let at = [x + across, y + down];
        self.fields.handles.pulled = Some((at, clock::now() + AUTOSCROLL_INTERVAL));
        self.select_to_point(at);
        true
    }

    pub(super) fn stop_selecting(&mut self) {
        self.fields.selecting = None;
        self.fields.handles.pulled = None;
    }

    fn autoscroll_point(&self) -> Option<[f32; 2]> {
        let ([x, y], _) = self.fields.handles.pulled?;
        let node = self.fields.focused?;
        let (field, _) = self.field_and_label(node)?;
        let (row, shown) = self.caret_row_rect(node, field.cursor())?;
        let bottom = (shown.y + shown.h).min(self.view.1 - self.fields.covered);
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
        self.fields.handles.pulled.map(|(_, next)| next)
    }

    pub(super) fn autoscroll(&mut self, now: Instant) {
        if let Some(to) = self.autoscroll_point()
            && let Some((_, next)) = &mut self.fields.handles.pulled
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
        let Some(grip) = &self.fields.handles.grip else {
            return self.select_to(node, to);
        };
        let word = grip.word.clone();
        let field = self
            .fields
            .by_node
            .get_mut(&node)
            .expect("the focused field");
        let pulled = match word {
            Some(word) if to.byte > word.end => field.extend(word.start, to),
            Some(word) if to.byte < word.start => field.extend(word.end, to),
            Some(word) => field.extend(word.start, word.end.into()),
            None if selection.is_empty() => field.move_to(to),
            None => field.drag_to(to),
        };
        if pulled {
            self.show_edit(node);
        }
    }

    pub(super) fn release_handle(&mut self) -> Option<bool> {
        self.fields.handles.pulled = None;
        let grip = self.fields.handles.grip.take()?;
        let tapped = !grip.moved && !self.fields.handles.menu;
        self.fields.handles.menu = self.selects() || grip.from_hold || tapped;
        self.fields.handles.touched = clock::now();
        self.fields_changed();
        Some(grip.from_hold)
    }

    pub(super) fn long_press_text(&mut self, node: usize, at: [f32; 2]) {
        let to = self.position_under(node, at);
        let manner = self.fields.handles.manner;
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        field.end_composition();
        let word = match manner == HandleStyle::Drops || !field.is_editable() {
            true => Some(field.word_at(to.byte)).filter(|word| !word.is_empty()),
            false => None,
        };
        match &word {
            Some(word) => field.select(word.start, word.end),
            None => {
                field.move_to(to);
            }
        }
        self.fields.focused = Some(node);
        self.fields.handles.shown = true;
        self.fields.handles.menu = false;
        self.fields.handles.grip = Some(Grab {
            by: [0.0, 0.0],
            word,
            moved: false,
            from_hold: true,
        });
        self.show_edit(node);
    }

    pub(super) fn menu_area(&self) -> Option<[f32; 4]> {
        let moves =
            self.fields.handles.is_held() || self.is_playing() || self.needs_inertia_frames();
        if !self.fields.handles.menu || moves || self.is_dragging() {
            return None;
        }
        let (node, selection) = self.current_selection()?;
        let end = Position {
            byte: selection.end,
            upstream: !selection.is_empty(),
        };
        let (first, shown) = self.caret_row_rect(node, selection.start.into())?;
        let (last, _) = self.caret_row_rect(node, end)?;
        let (left, right) = match first.y == last.y {
            true => (first.x, last.x),
            false => (shown.x, shown.x + shown.w),
        };
        let bottom = last.y + last.h;
        let area = Rect::new(
            left,
            first.y,
            (right - left).max(PIN_BAR_WIDTH),
            bottom - first.y,
        );
        let Rect { x, y, w, h } = intersection(area, shown);
        let [above, below] = match self.fields.handles.manner {
            HandleStyle::Drops => [0.0, DROP_SIZE],
            HandleStyle::Pins if selection.is_empty() => [0.0, 0.0],
            HandleStyle::Pins => [PIN_BALL_SIZE, PIN_BALL_SIZE],
        };
        (h > 0.0).then_some([x, y - above, w, above + h + below])
    }

    pub(super) fn loupe_area(&self) -> Option<[f32; 4]> {
        let grip = self.fields.handles.grip.as_ref()?;
        (grip.moved || grip.from_hold).then(|| self.caret_area())?
    }

    pub(super) fn place_handles(&mut self, scene: &mut Scene, scale: f32) {
        let manner = self.fields.handles.manner;
        let ends = self.visible_handles();
        if self.fields.handles.drawn.is_none() && ends.iter().all(Option::is_none) {
            return;
        }
        let ink = self
            .fields
            .focused
            .and_then(|node| self.fields.by_node.get(&node));
        let ink = ink.map_or(Rgba::TRANSPARENT, |field| field.tint());
        let drawn = self
            .fields
            .handles
            .drawn
            .get_or_insert_with(|| HandleLayer::new(scene));
        let layer = &mut scene[drawn.layer];
        let caret = ends[0].filter(|end| end.kind == Kind::Caret);
        layer.set_transform(caret.map_or(Transform::IDENTITY, |caret| {
            Transform::around(caret.foot(), 1.0, std::f32::consts::FRAC_PI_4)
        }));
        let shapes =
            ends.map(|end| end.map_or([(Rect::default(), 0.0); 2], |end| end.shape(manner)));
        for (quad, (rect, radius)) in drawn.quads.iter().zip(shapes.into_iter().flatten()) {
            layer.quads.set_rect(*quad, snap(rect, scale));
            layer
                .quads
                .set_style(*quad, QuadStyle::fill(ink).radius(radius));
        }
    }
}
