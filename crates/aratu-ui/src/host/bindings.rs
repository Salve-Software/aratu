//! The effects that update nodes when the signals of their properties change.

use std::cell::Cell;
use std::rc::Rc;

use aratu_layout::Axis;
use aratu_reactive::{Effect, Signal, effect, untrack};
use aratu_scene::{Gradient, Material, Rgba};
use aratu_text::Icon;

use super::environment::{prefers_reduced_transparency, window_color};
use super::fields::typing::EditOutcome;
use super::gestures::touched::HitTest;
use super::moving::{Mover, Moving, Part};
use super::native_views::Ground;
use super::pictures::states::bind_image_state;
use super::{Host, keyed_rows, read, row_kinds, text_input, with};
use crate::Insets;
use crate::element::decoration::Shadow;
use crate::element::layout::LayoutUpdate;
use crate::element::lists::{Anchor, KeyedList, Keys};
use crate::element::live_drawing::LiveDrawing;
use crate::element::media::{ImageSource, ImageState};
use crate::element::motion::{LayoutShift, ScaleProp};
use crate::element::props::Prop;
use crate::heights::Heights;
use crate::rich::{Inks, ShowText, Span};
use crate::selection::Selection;
use crate::transition;

// Of the effects that change how something is painted, and neither its place nor its size.
pub(super) const PAINTS: u8 = 1;
// Of those that show another drawing, but not while that stays as it is.
pub(super) const DRAWS: u8 = 2;

pub(super) enum Binding {
    Rows(usize, RowSources),
    Layout(usize, LayoutUpdate),
    Hidden(usize, Box<dyn Fn() -> bool>),
    Color(usize, ColorOf, Box<dyn Fn() -> Rgba>),
    Text(usize, Box<dyn Fn() -> String>),
    Icon(usize, Box<dyn Fn() -> Icon>),
    Spans(usize, Box<dyn Fn() -> Vec<Span>>),
    SpanInks(usize, Vec<(usize, Inks)>),
    Composed(usize, ShowText),
    Image(
        usize,
        Box<dyn Fn() -> ImageSource>,
        Option<Rc<dyn Fn() -> bool>>,
    ),
    ImageState(usize, Signal<ImageState>),
    Field(usize, Box<dyn Fn() -> String>),
    Selection(usize, Signal<Selection>),
    Revealed(usize, Box<dyn Fn() -> bool>),
    FieldInk(usize, Box<dyn Fn() -> Rgba>),
    Gradient(usize, Box<dyn Fn() -> Gradient>),
    Shadow((usize, usize), Box<dyn Fn() -> Shadow>),
    Material(usize, Box<dyn Fn() -> Material>, Option<Prop<Rgba>>),
    Focus(usize, Signal<bool>),
    Position(usize, Axis, Signal<f64>),
    Anchor(usize, Box<dyn Fn() -> Option<Anchor>>),
    Locked(usize, Box<dyn Fn() -> bool>),
    ContentInsets(usize, Box<dyn Fn() -> Insets>),
    Shown(usize, Box<dyn Fn() -> bool>),
    Each(usize, Box<dyn FnMut() -> KeyedList>),
    Motions(usize, Vec<Motion>),
    SharedKey(usize, Box<dyn Fn() -> u64>),
    HitTest(usize, Box<dyn Fn() -> HitTest>),
}

#[derive(Clone, Copy)]
pub(super) enum ColorOf {
    Box,
    Text,
    Tint,
    Placeholder,
    Selection,
    Border,
    Edge(usize),
}

pub(super) struct RowSources {
    pub(super) heights: Option<Box<dyn Fn() -> Heights>>,
    pub(super) keys: Option<Keys>,
    pub(super) kinds: Option<Keys>,
}

pub(super) enum Motion {
    Offset(Box<dyn Fn() -> [f32; 2]>),
    Opacity(Box<dyn Fn() -> f32>),
    Scale(Box<dyn Fn() -> f32>),
    ScaleAxes(Box<dyn Fn() -> [f32; 2]>),
    Rotation(Box<dyn Fn() -> f32>),
    Slide(Box<dyn Fn() -> [f32; 2]>),
    Map(Box<dyn Fn() -> [f32; 6]>),
    ClipRadius(Box<dyn Fn() -> f32>),
    Layout(LayoutShift),
    Closed(Box<dyn Fn() -> f32>),
    Lag(Signal<f32>),
    Progress(Box<dyn Fn() -> f32>),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pose {
    Offset([f32; 2]),
    Opacity(f32),
    Scale([f32; 2]),
    Rotation(f32),
    Slide([f32; 2]),
    Map([f32; 6]),
    ClipRadius(f32),
    Layout([f32; 4]),
    Closed(f32),
    Lag(f32),
    Progress(f32),
}

impl Pose {
    pub(super) fn part(self) -> Part {
        match self {
            Self::Offset(_) => Part::Offset,
            Self::Opacity(_) => Part::Opacity,
            Self::Scale(_) => Part::Scale,
            Self::Rotation(_) => Part::Rotation,
            Self::Slide(_) => Part::Slide,
            Self::Map(_) => Part::Map,
            Self::ClipRadius(_) => Part::ClipRadius,
            Self::Layout(_) => Part::Layout,
            Self::Closed(_) => Part::Closed,
            Self::Lag(_) => Part::Lag,
            Self::Progress(_) => Part::Progress,
        }
    }

    pub(super) fn is_at_rest(self) -> bool {
        match self {
            Self::Offset(by) | Self::Slide(by) => by == [0.0, 0.0],
            Self::Layout(by) => by == [0.0; 4],
            Self::Map(map) => map == [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            Self::Scale(by) => by == [1.0, 1.0],
            Self::Opacity(part) | Self::Progress(part) => part == 1.0,
            Self::Rotation(by) | Self::ClipRadius(by) | Self::Closed(by) | Self::Lag(by) => {
                by == 0.0
            }
        }
    }
}

impl Binding {
    pub(super) fn node(&self) -> Option<usize> {
        match self {
            Self::Layout(node, _)
            | Self::Hidden(node, _)
            | Self::Color(node, ..)
            | Self::Text(node, _)
            | Self::Icon(node, _)
            | Self::Spans(node, _)
            | Self::SpanInks(node, _)
            | Self::Composed(node, _)
            | Self::Image(node, ..)
            | Self::ImageState(node, _)
            | Self::Field(node, _)
            | Self::Selection(node, _)
            | Self::Revealed(node, _)
            | Self::FieldInk(node, _)
            | Self::Gradient(node, _)
            | Self::Shadow((node, _), _)
            | Self::Material(node, ..)
            | Self::Focus(node, _)
            | Self::SharedKey(node, _)
            | Self::HitTest(node, _) => Some(*node),
            _ => None,
        }
    }

    pub(super) fn decides_size(&self) -> bool {
        matches!(
            self,
            Self::Layout(..)
                | Self::Hidden(..)
                | Self::Text(..)
                | Self::Icon(..)
                | Self::Spans(..)
                | Self::Composed(..)
        )
    }

    pub(super) fn pane(&self) -> Option<usize> {
        match self {
            Self::Rows(pane, ..)
            | Self::Position(pane, ..)
            | Self::Anchor(pane, _)
            | Self::Locked(pane, _)
            | Self::ContentInsets(pane, _)
            | Self::Shown(pane, _)
            | Self::Each(pane, _)
            | Self::Motions(pane, _) => Some(*pane),
            _ => None,
        }
    }
}

impl Motion {
    pub(super) fn part(&self) -> Part {
        match self {
            Self::Offset(_) => Part::Offset,
            Self::Opacity(_) => Part::Opacity,
            Self::Scale(_) | Self::ScaleAxes(_) => Part::Scale,
            Self::Rotation(_) => Part::Rotation,
            Self::Slide(_) => Part::Slide,
            Self::Map(_) => Part::Map,
            Self::ClipRadius(_) => Part::ClipRadius,
            Self::Layout(_) => Part::Layout,
            Self::Closed(_) => Part::Closed,
            Self::Lag(_) => Part::Lag,
            Self::Progress(_) => Part::Progress,
        }
    }

    pub(super) fn read(&self) -> Pose {
        match self {
            Self::Offset(by) => Pose::Offset(by()),
            Self::Opacity(opacity) => Pose::Opacity(opacity()),
            Self::Scale(by) => {
                let by = by();
                Pose::Scale([by, by])
            }
            Self::ScaleAxes(by) => Pose::Scale(by()),
            Self::Rotation(radians) => Pose::Rotation(radians()),
            Self::Slide(by) => Pose::Slide(by()),
            Self::Map(map) => Pose::Map(map()),
            Self::ClipRadius(radius) => Pose::ClipRadius(radius()),
            Self::Layout(shift) => Pose::Layout(shift.signals().map(Signal::get)),
            Self::Closed(part) => Pose::Closed(part()),
            Self::Lag(by) => Pose::Lag(by.get()),
            Self::Progress(progress) => Pose::Progress(progress()),
        }
    }
}

pub(super) fn scaling(by: ScaleProp) -> Result<[f32; 2], Motion> {
    match by {
        ScaleProp::Both(Prop::Fixed(by)) => Ok([by, by]),
        ScaleProp::Axes(Prop::Fixed(by)) => Ok(by),
        ScaleProp::Both(Prop::Reactive(by)) => Err(Motion::Scale(by)),
        ScaleProp::Axes(Prop::Reactive(by)) => Err(Motion::ScaleAxes(by)),
    }
}

impl Host {
    fn recolor(&mut self, node: usize, of: ColorOf, color: Rgba) {
        match of {
            ColorOf::Box => self.set_fill(node, color),
            ColorOf::Text => self.set_text_color(node, color),
            ColorOf::Tint => self.set_tint(node, Some(color)),
            ColorOf::Placeholder => self.set_placeholder_color(node, color),
            ColorOf::Selection => self.set_selection_color(node, color),
            ColorOf::Border => self.set_border(node, color),
            ColorOf::Edge(at) => self.set_edge(node, at, color),
        }
    }
}

pub(super) fn first_color(
    node: usize,
    of: ColorOf,
    color: Option<Prop<Rgba>>,
    bindings: &mut Vec<Binding>,
) -> Option<Rgba> {
    match color? {
        Prop::Fixed(color) => Some(color),
        Prop::Reactive(read) => {
            let first = untrack(&read);
            bindings.push(Binding::Color(node, of, read));
            Some(first)
        }
    }
}

// What is read in an element held by hand goes on when what it is in ends.
pub(super) fn bind(bindings: Vec<Binding>) {
    for binding in bindings {
        match with(|host| host.scope_by_hand(&binding)) {
            Some(own) => {
                let painted = binding.paints();
                let effect = own.run(|| bind_one(binding));
                with(|host| host.keep_described_paint(painted, effect));
            }
            None => {
                bind_one(binding);
            }
        }
    }
}

fn bind_one(binding: Binding) -> Effect {
    match binding {
        Binding::Layout(node, restyle) => effect(move || {
            let mut style = read(|host| host.nodes.tree.style(node));
            restyle(&mut style);
            with(|host| host.set_layout_style(node, style));
        }),
        Binding::Hidden(node, read_hidden) => effect(move || {
            let hidden = read_hidden();
            with(|host| host.hide(node, hidden));
        }),
        Binding::Color(node, of, read) => paint(move || {
            let color = read();
            with(|host| host.recolor(node, of, color));
        }),
        Binding::Text(node, content) => effect(move || {
            let content = content();
            with(|host| host.set_text(node, content));
        }),
        Binding::Icon(node, icon) => effect(move || {
            let icon = icon();
            with(|host| host.set_icon(node, icon));
        }),
        Binding::Spans(node, spans) => effect(move || {
            let mut spans = spans();
            spans.iter_mut().for_each(Span::read_inks);
            with(|host| host.set_spans(node, spans));
        }),
        Binding::SpanInks(node, inks) => bind_inks(node, inks),
        Binding::Composed(node, mut show) => effect(move || show(node)),
        Binding::Image(node, source, is_alike) => bind_image(node, source, is_alike),
        Binding::ImageState(node, state) => bind_image_state(node, state),
        Binding::Field(node, read) => effect(move || {
            let text = read();
            with(|host| host.set_field_value(node, text));
        }),
        Binding::Selection(node, selection) => bind_selection(node, selection),
        Binding::Revealed(node, read) => bind_revealed(node, read),
        Binding::FieldInk(node, inks) => effect(move || {
            let ink = inks();
            with(|host| host.set_field_color(node, ink));
        }),
        Binding::Gradient(node, read) => paint(move || {
            let gradient = read();
            with(|host| host.set_gradient(node, gradient));
        }),
        Binding::Shadow(node, read) => paint(move || {
            let shadow = read();
            with(|host| host.set_shadow(node, shadow));
        }),
        Binding::Material(node, read, ground) => bind_material(node, read, ground),
        Binding::Focus(node, focused) => effect(move || {
            let wanted = focused.get();
            with(|host| host.request_focus(node, wanted));
        }),
        Binding::Rows(pane, from) => effect(move || {
            let heights = from.heights.as_ref().map(|read| read());
            match (&from.keys, heights) {
                (Some(keys), heights) => keyed_rows::update_keys(pane, heights, keys),
                (None, Some(heights)) => with(|host| host.set_heights(pane, heights)),
                (None, None) => {}
            }
            if let Some(kinds) = &from.kinds {
                row_kinds::follow_kinds(pane, kinds);
            }
        }),
        Binding::Position(pane, axis, position) => bind_position(pane, axis, position),
        Binding::Anchor(pane, read) => effect(move || {
            let anchor = read();
            with(|host| host.ask_anchor(pane, anchor));
        }),
        Binding::Locked(pane, when) => effect(move || {
            let is_locked = when();
            with(|host| host.lock_scroll(pane, is_locked));
        }),
        Binding::ContentInsets(pane, read) => effect(move || {
            let insets = read();
            with(|host| host.set_content_insets(pane, insets));
        }),
        Binding::Shown(pane, when) => effect(move || {
            let wanted = when();
            with(|host| host.set_shown(pane, wanted));
        }),
        Binding::Each(pane, mut list) => effect(move || {
            let list = list();
            with(|host| host.set_list(pane, list));
        }),
        Binding::Motions(pane, motions) => bind_motions(pane, motions),
        Binding::SharedKey(node, read) => effect(move || {
            let key = read();
            with(|host| host.set_shared_key(node, key));
        }),
        Binding::HitTest(node, read) => effect(move || {
            let finds = read();
            with(|host| host.set_hit_test(node, finds));
        }),
    }
}

fn bind_image(
    node: usize,
    source: Box<dyn Fn() -> ImageSource>,
    is_alike: Option<Rc<dyn Fn() -> bool>>,
) -> Effect {
    let Some(is_alike) = is_alike.filter(|_| LiveDrawing::are_any()) else {
        return effect(move || {
            let source = source();
            with(|host| host.set_image(node, source));
        });
    };
    let drawing = Rc::new(LiveDrawing {
        source,
        is_alike,
        is_for_frames: Cell::new(false),
    });
    let watched = Rc::downgrade(&drawing);
    let shown = effect(move || {
        let source = (drawing.source)();
        with(|host| host.set_image(node, source));
    });
    shown.set_mark(DRAWS);
    with(|host| host.motions.drawings.watch(shown, node, watched));
    shown
}

fn bind_revealed(node: usize, read: Box<dyn Fn() -> bool>) -> Effect {
    effect(move || {
        let is_revealed = read();
        with(|host| host.reveal_password(node, is_revealed));
    })
}

fn bind_material(
    node: usize,
    material: Box<dyn Fn() -> Material>,
    ground: Option<Prop<Rgba>>,
) -> Effect {
    paint(move || {
        let material = material();
        let ground = prefers_reduced_transparency().then(|| Ground {
            described: transition::read(ground.as_ref(), Rgba::TRANSPARENT),
            window: window_color(),
        });
        with(|host| host.set_material(node, material, ground));
    })
}

fn bind_selection(node: usize, selection: Signal<Selection>) -> Effect {
    let mut is_new = true;
    effect(move || {
        let wanted = selection.get();
        let is_new = std::mem::replace(&mut is_new, false);
        let edited = with(|host| {
            if is_new && host.has_read_selection(node, &wanted) {
                return EditOutcome::default();
            }
            host.follow_selection(node, wanted)
        });
        text_input::apply_outcome(edited);
    })
}

fn bind_position(pane: usize, axis: Axis, position: Signal<f64>) -> Effect {
    let mut is_open = false;
    let tie = effect(move || {
        let to = position.get();
        with(|host| {
            host.end_glide(pane);
            if std::mem::replace(&mut is_open, true) {
                host.scroll_to(pane, axis, to);
            } else {
                host.open_at(pane, axis, to);
            }
        });
    });
    with(|host| {
        if let Some(way) = host.panes[pane].way_along_mut(axis) {
            way.position_effect = Some(tie);
        }
    });
    tie
}

fn bind_inks(node: usize, inks: Vec<(usize, Inks)>) -> Effect {
    paint(move || {
        let read = |(number, inks): &(usize, Inks)| (*number, inks.read());
        let colors: Vec<_> = inks.iter().map(read).collect();
        with(|host| host.recolor_spans(node, &colors));
    })
}

pub(super) fn paint(f: impl FnMut() + 'static) -> Effect {
    let effect = effect(f);
    effect.set_mark(PAINTS);
    effect
}

pub(super) fn only_paints(signal: Signal<f32>) -> bool {
    let readers = signal.readers().unwrap_or_default();
    !readers.is_empty() && readers.iter().all(|reader| reader.mark() == PAINTS)
}

pub(super) fn only_draws(signal: Signal<f32>) -> bool {
    let readers = signal.readers().unwrap_or_default();
    let is_seen_only = |reader: &Effect| matches!(reader.mark(), PAINTS | DRAWS);
    !readers.is_empty() && readers.iter().all(is_seen_only)
}

fn bind_motions(pane: usize, motions: Vec<Motion>) -> Effect {
    let mover = Mover::new(Moving::new(motions), move |pose| {
        with(|host| host.pose(pane, pose));
    });
    let effect = mover.effect;
    with(|host| host.add_mover(pane, mover));
    effect
}
