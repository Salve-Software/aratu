//! Text under a finger: the handles that pull a selection by its ends, and the platform's menu.

use std::ops::Range;
use std::time::{Duration, Instant};

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene, Transform};
use aratu_text::Position;

use super::Host;
use super::fields::field::Field;
use super::placing::{intersection, snap};
use crate::clock;

/// How far from the middle of a handle a finger takes hold of it; less for one that just appears.
const REACH: f32 = 26.0;
const CARET_REACH: f32 = 16.0;
/// How near an edge of what a field shows a pointer that selects has it scroll on, a row at a time.
const EDGE: f32 = 24.0;
const PACE: Duration = Duration::from_millis(60);
/// How long the handle of a caret stays when nobody touches it.
const STAY: Duration = Duration::from_secs(4);
/// The size of a drop, and of the bar and the ball of a pin.
const DROP: f32 = 22.0;
const BAR: f32 = 2.0;
const BALL: f32 = 11.0;

/// How a platform has a finger select: Android's drops, or the pins of iOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Manner {
    Drops,
    Pins,
}

/// What a finger has hold of, and how far the row it moves is from the finger.
struct Grip {
    by: [f32; 2],
    word: Option<Range<usize>>,
    moved: bool,
    from_hold: bool,
}

/// An end of the selection, or the caret, and the row in the window it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct End {
    row: Rect,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Start,
    End,
    Caret,
}

impl End {
    fn foot(&self) -> [f32; 2] {
        [self.row.x, self.row.y + self.row.h]
    }

    /// Where a finger looks for the handle.
    fn middle(&self, manner: Manner) -> [f32; 2] {
        let [x, foot] = self.foot();
        match (manner, self.kind) {
            (Manner::Drops, Kind::Start) => [x - DROP / 2.0, foot + DROP / 2.0],
            (Manner::Drops, Kind::End) => [x + DROP / 2.0, foot + DROP / 2.0],
            (Manner::Drops, Kind::Caret) => [x, foot + DROP * std::f32::consts::FRAC_1_SQRT_2],
            (Manner::Pins, Kind::Start) => [x, self.row.y - BALL / 2.0],
            (Manner::Pins, _) => [x, foot + BALL / 2.0],
        }
    }

    /// The two rectangles a handle is made of, and how round each is.
    fn shape(&self, manner: Manner) -> [(Rect, f32); 2] {
        let [x, foot] = self.foot();
        let [across, down] = self.middle(manner);
        match manner {
            Manner::Drops => {
                let left = if self.kind == Kind::Start {
                    x - DROP
                } else {
                    x
                };
                let corner = if self.kind == Kind::Start {
                    x - DROP / 2.0
                } else {
                    x
                };
                [
                    (Rect::new(left, foot, DROP, DROP), DROP / 2.0),
                    (Rect::new(corner, foot, DROP / 2.0, DROP / 2.0), 0.0),
                ]
            }
            Manner::Pins => {
                let ball = [across - BALL / 2.0, down - BALL / 2.0];
                [
                    (Rect::new(x - BAR / 2.0, self.row.y, BAR, self.row.h), 0.0),
                    (Rect::new(ball[0], ball[1], BALL, BALL), BALL / 2.0),
                ]
            }
        }
    }
}

/// The layer above all others that shows the handles.
struct Drawn {
    layer: LayerId,
    quads: [QuadId; 4],
}

impl Drawn {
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

/// How a finger last left the text of the focused field, what it has hold of now, and where it is.
pub(super) struct Handles {
    pub(super) manner: Manner,
    shown: bool,
    menu: bool,
    touched: Instant,
    grip: Option<Grip>,
    pulled: Option<([f32; 2], Instant)>,
    drawn: Option<Drawn>,
}

impl Default for Handles {
    fn default() -> Self {
        Self {
            manner: match cfg!(target_os = "ios") {
                true => Manner::Pins,
                false => Manner::Drops,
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
    /// Whether the scene takes content along, so that where it is now is not known here.
    fn plays_by_itself(&self) -> bool {
        !self.motions.glides.is_empty() || crate::animation::is_baked()
    }

    /// The selected part of the focused field, and the field.
    pub(super) fn selection_now(&self) -> Option<(usize, Range<usize>)> {
        let node = self.fields.focused?;
        Some((node, self.fields.by_node.get(&node)?.selection()))
    }

    fn selects(&self) -> bool {
        let selection = self.selection_now();
        selection.is_some_and(|(_, selection)| !selection.is_empty())
    }

    /// A finger tapped the text and left it so: what is selected gets handles and the menu.
    pub(super) fn finger_left_text(&mut self, before: Option<(usize, Range<usize>)>) {
        let (now, selects) = (self.selection_now(), self.selects());
        let again = now.is_some() && now == before && self.fields.handles.shown;
        let handles = &mut self.fields.handles;
        handles.menu = selects || (again && !handles.menu);
        handles.shown = true;
        handles.touched = clock::now();
        self.touch_fields();
    }

    /// The text changed under the handles, or a key or a mouse took over.
    pub(super) fn put_handles_away(&mut self) {
        if self.fields.handles.shown {
            (
                self.fields.handles.shown,
                self.fields.handles.menu,
                self.fields.handles.grip,
            ) = (false, false, None);
            self.touch_fields();
        }
    }

    /// The platform put its menu away.
    pub(super) fn close_menu(&mut self) {
        self.fields.handles.menu = false;
    }

    /// The input method selected something else, as the menu does to select all.
    pub(super) fn selected_elsewhere(&mut self) {
        self.fields.handles.menu = self.fields.handles.shown && self.selects();
    }

    /// The row a caret at a place would be on, in the window, and what the field shows there.
    fn row_at(&self, node: usize, at: Position) -> Option<(Rect, Rect)> {
        let (layer, line) = self.line_at(node, at)?;
        let pane = *self.panes.of_layer.get(&layer)?;
        Some((self.shown_rect(pane, line), self.field_shown(node)?))
    }

    /// An end of what is selected, if the field shows it.
    fn end_at(&self, node: usize, at: Position, kind: Kind) -> Option<End> {
        let (row, shown) = self.row_at(node, at)?;
        let middle = row.y + row.h / 2.0;
        let across = shown.x - BAR <= row.x && row.x <= shown.x + shown.w + BAR;
        let seen = across && shown.y <= middle && middle <= shown.y + shown.h;
        seen.then_some(End { row, kind })
    }

    /// The caret of a field that takes writing, or both ends of the selection, wherever seen.
    fn ends(&self) -> [Option<End>; 2] {
        let Some((node, selection)) = self.selection_now() else {
            return [None, None];
        };
        if selection.is_empty() {
            let writes = self.fields.by_node.get(&node).is_some_and(Field::writes);
            let caret = writes.then(|| self.end_at(node, selection.end.into(), Kind::Caret));
            return [caret.flatten(), None];
        }
        let end = Position {
            byte: selection.end,
            upstream: true,
        };
        [
            self.end_at(node, selection.start.into(), Kind::Start),
            self.end_at(node, end, Kind::End),
        ]
    }

    /// The handles to show now: a caret has one only on Android, and only for a while.
    fn handles_now(&self) -> [Option<End>; 2] {
        let handles = &self.fields.handles;
        if !handles.shown || self.plays_by_itself() {
            return [None, None];
        }
        let lately = handles.is_held() || handles.touched.elapsed() < STAY;
        let caret_too = handles.manner == Manner::Drops && lately;
        self.ends()
            .map(|end| end.filter(|end| end.kind != Kind::Caret || caret_too))
    }

    /// Gives a finger that went down the handle under it, if there is one.
    pub(super) fn grab_handle(&mut self, [x, y]: [f32; 2]) -> bool {
        let manner = self.fields.handles.manner;
        let away = |end: &End| {
            let [across, down] = end.middle(manner);
            let reach = if end.kind == Kind::Caret {
                CARET_REACH
            } else {
                REACH
            };
            (across - x).hypot(down - y) / reach
        };
        let handles = self.handles_now().into_iter().flatten();
        let nearest = handles.min_by(|a, b| away(a).total_cmp(&away(b)));
        let Some(end) = nearest.filter(|end| away(end) <= 1.0) else {
            return false;
        };
        let Some((node, selection)) = self.selection_now() else {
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
        self.fields.handles.grip = Some(Grip {
            by: [end.row.x - x, end.row.y + end.row.h / 2.0 - y],
            word: None,
            moved: false,
            from_hold: false,
        });
        self.touch_fields();
        true
    }

    /// Takes what a pointer selects with to where it is now; `false` when it selects with nothing.
    pub(super) fn select_along(&mut self, [x, y]: [f32; 2]) -> bool {
        let [across, down] = match (&mut self.fields.handles.grip, self.fields.selecting) {
            (Some(grip), _) => {
                grip.moved = true;
                grip.by
            }
            (None, Some(_)) => [0.0, 0.0],
            (None, None) => return false,
        };
        let at = [x + across, y + down];
        self.fields.handles.pulled = Some((at, clock::now() + PACE));
        self.select_up_to(at);
        true
    }

    /// The pointer that was selecting lifted, or was taken away.
    pub(super) fn stop_selecting(&mut self) {
        self.fields.selecting = None;
        self.fields.handles.pulled = None;
    }

    /// The point just past the edge a pointer that selects rests at, in what the field shows.
    fn past_the_edge(&self) -> Option<[f32; 2]> {
        let ([x, y], _) = self.fields.handles.pulled?;
        let node = self.fields.focused?;
        let (field, _) = self.field_and_label(node)?;
        let (row, shown) = self.row_at(node, field.cursor())?;
        let bottom = (shown.y + shown.h).min(self.view.1 - self.fields.covered);
        let right = shown.x + shown.w;
        let (step, half) = (row.h / 2.0, EDGE.min(shown.w / 4.0));
        let edge = EDGE.min((bottom - shown.y) / 4.0);
        match field.is_multiline() {
            true if y > bottom - edge => Some([x, bottom + step]),
            true if y < shown.y + edge => Some([x, shown.y - step]),
            false if x > right - half => Some([right + step, y]),
            false if x < shown.x + half => Some([shown.x - step, y]),
            _ => None,
        }
    }

    /// When a pointer resting at an edge next selects a row further on.
    pub(super) fn pull_due(&self) -> Option<Instant> {
        self.past_the_edge()?;
        self.fields.handles.pulled.map(|(_, next)| next)
    }

    /// Selects a row further on, if a pointer rests at an edge and it is time to.
    pub(super) fn pull_on(&mut self, now: Instant) {
        if let Some(to) = self.past_the_edge()
            && let Some((_, next)) = &mut self.fields.handles.pulled
            && now >= *next
        {
            *next = now + PACE;
            self.select_up_to(to);
        }
    }

    fn select_up_to(&mut self, at: [f32; 2]) {
        let Some((node, selection)) = self.selection_now() else {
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
            None => field.pull_to(to),
        };
        if pulled {
            self.show_edited(node);
        }
    }

    /// The finger lifted: `None` when it had hold of nothing, else whether it was a long press.
    pub(super) fn let_go_of_handle(&mut self) -> Option<bool> {
        self.fields.handles.pulled = None;
        let grip = self.fields.handles.grip.take()?;
        let tapped = !grip.moved && !self.fields.handles.menu;
        self.fields.handles.menu = self.selects() || grip.from_hold || tapped;
        self.fields.handles.touched = clock::now();
        self.touch_fields();
        Some(grip.from_hold)
    }

    /// A finger stayed on the text: it takes the caret along, or a word and what comes after it.
    pub(super) fn hold_text(&mut self, node: usize, at: [f32; 2]) {
        let to = self.position_under(node, at);
        let manner = self.fields.handles.manner;
        let Some(field) = self.fields.by_node.get_mut(&node) else {
            return;
        };
        field.settle();
        let word = match manner == Manner::Drops || !field.writes() {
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
        self.fields.handles.grip = Some(Grip {
            by: [0.0, 0.0],
            word,
            moved: false,
            from_hold: true,
        });
        self.show_edited(node);
    }

    /// What the platform's menu goes next to, handles included, while one is wanted and all rests.
    pub(super) fn menu_area(&self) -> Option<[f32; 4]> {
        let moves = self.fields.handles.is_held() || self.plays_by_itself() || self.is_coasting();
        if !self.fields.handles.menu || moves || self.is_dragging() {
            return None;
        }
        let (node, selection) = self.selection_now()?;
        let end = Position {
            byte: selection.end,
            upstream: !selection.is_empty(),
        };
        let (first, shown) = self.row_at(node, selection.start.into())?;
        let (last, _) = self.row_at(node, end)?;
        let (left, right) = match first.y == last.y {
            true => (first.x, last.x),
            false => (shown.x, shown.x + shown.w),
        };
        let bottom = last.y + last.h;
        let area = Rect::new(left, first.y, (right - left).max(BAR), bottom - first.y);
        let Rect { x, y, w, h } = intersection(area, shown);
        let [above, below] = match self.fields.handles.manner {
            Manner::Drops => [0.0, DROP],
            Manner::Pins if selection.is_empty() => [0.0, 0.0],
            Manner::Pins => [BALL, BALL],
        };
        (h > 0.0).then_some([x, y - above, w, above + h + below])
    }

    /// The caret under the finger that has hold of it, in the window, which a loupe shows.
    pub(super) fn loupe_area(&self) -> Option<[f32; 4]> {
        let grip = self.fields.handles.grip.as_ref()?;
        (grip.moved || grip.from_hold).then(|| self.caret_area())?
    }

    /// Puts the handles where the ends of the selection are now, above everything.
    pub(super) fn place_handles(&mut self, scene: &mut Scene, scale: f32) {
        let manner = self.fields.handles.manner;
        let ends = self.handles_now();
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
            .get_or_insert_with(|| Drawn::new(scene));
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
