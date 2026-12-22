//! The effects that keep nodes up to date with the signals their properties read.

use std::rc::Rc;

use aratu_reactive::{Signal, effect};
use aratu_scene::Rgba;
use aratu_text::Icon;

use super::{keys, with};
use crate::element::fillings::ImageSource;
use crate::element::lists::{KeyedList, Keys};
use crate::element::looks::{Gradient, Shadow};
use crate::element::sizes::Restyle;
use crate::heights::Heights;
use crate::rich::Span;

pub(super) enum Binding {
    Rows(usize, Option<Box<dyn Fn() -> Heights>>, Option<Keys>),
    Layout(usize, Restyle),
    Fill(usize, Box<dyn Fn() -> Rgba>),
    Ink(usize, Box<dyn Fn() -> Rgba>),
    Text(usize, Box<dyn Fn() -> String>),
    Icon(usize, Box<dyn Fn() -> Icon>),
    Spans(usize, Box<dyn Fn() -> Vec<Span>>),
    Image(usize, Box<dyn Fn() -> ImageSource>),
    Field(usize, Box<dyn Fn() -> String>),
    FieldInk(usize, Box<dyn Fn() -> Rgba>),
    Border(usize, Box<dyn Fn() -> Rgba>),
    Edge(usize, usize, Box<dyn Fn() -> Rgba>),
    Gradient(usize, Box<dyn Fn() -> Gradient>),
    Shadow(usize, Box<dyn Fn() -> Shadow>),
    Focus(usize, Signal<bool>),
    Position(usize, Signal<f64>),
    Shown(usize, Box<dyn Fn() -> bool>),
    Each(usize, Box<dyn FnMut() -> KeyedList>),
    Motion(usize, Rc<Motion>),
}

/// The reactive motion of one element, in one effect: animations change several of them at once.
#[derive(Default)]
pub(super) struct Motion {
    pub(super) offset: Option<Box<dyn Fn() -> [f32; 2]>>,
    pub(super) opacity: Option<Box<dyn Fn() -> f32>>,
    pub(super) scale: Option<Box<dyn Fn() -> f32>>,
    pub(super) rotation: Option<Box<dyn Fn() -> f32>>,
    pub(super) slide: Option<Box<dyn Fn() -> [f32; 2]>>,
    pub(super) stretch: Option<Box<dyn Fn() -> [f32; 2]>>,
    pub(super) lag: Option<Signal<f32>>,
}

impl Motion {
    pub(super) fn is_empty(&self) -> bool {
        self.offset.is_none()
            && self.opacity.is_none()
            && self.scale.is_none()
            && self.rotation.is_none()
            && self.slide.is_none()
            && self.stretch.is_none()
            && self.lag.is_none()
    }
}

/// Starts the effects that keep nodes up to date, outside the host, which they come back into.
pub(super) fn bind(bindings: Vec<Binding>) {
    for binding in bindings {
        match binding {
            Binding::Layout(node, restyle) => effect(move || {
                let mut style = with(|host| *host.nodes.tree.style(node));
                restyle(&mut style);
                with(|host| host.set_layout_style(node, style));
            }),
            Binding::Fill(node, color) => effect(move || {
                let color = color();
                with(|host| host.set_fill(node, color));
            }),
            Binding::Ink(node, color) => effect(move || {
                let color = color();
                with(|host| host.set_ink(node, color));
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
                let spans = spans();
                with(|host| host.set_spans(node, spans));
            }),
            Binding::Image(node, source) => effect(move || {
                let source = source();
                with(|host| host.set_image(node, source));
            }),
            Binding::Field(node, read) => effect(move || {
                let text = read();
                with(|host| host.field_value(node, text));
            }),
            Binding::FieldInk(node, inks) => effect(move || {
                let ink = inks();
                with(|host| host.field_ink(node, ink));
            }),
            Binding::Border(node, colors) => effect(move || {
                let color = colors();
                with(|host| host.set_border(node, color));
            }),
            Binding::Edge(node, at, colors) => effect(move || {
                let color = colors();
                with(|host| host.set_edge(node, at, color));
            }),
            Binding::Gradient(node, read) => effect(move || {
                let gradient = read();
                with(|host| host.set_gradient(node, gradient));
            }),
            Binding::Shadow(node, read) => effect(move || {
                let shadow = read();
                with(|host| host.set_shadow(node, shadow));
            }),
            Binding::Focus(node, focused) => effect(move || {
                let wanted = focused.get();
                with(|host| host.want_focus(node, wanted));
            }),
            Binding::Rows(pane, read, keys) => effect(move || {
                let heights = read.as_ref().map(|read| read());
                match (&keys, heights) {
                    (Some(keys), heights) => keys::follow(pane, heights, keys),
                    (None, Some(heights)) => with(|host| host.set_heights(pane, heights)),
                    (None, None) => {}
                }
            }),
            Binding::Position(pane, position) => {
                let tie = effect(move || {
                    let to = position.get();
                    with(|host| {
                        host.end_glide(pane);
                        host.scroll_to(pane, to);
                    });
                });
                with(|host| host.panes[pane].tie = Some(tie));
                tie
            }
            Binding::Shown(pane, when) => effect(move || {
                let wanted = when();
                with(|host| host.want(pane, wanted));
            }),
            Binding::Each(pane, mut list) => effect(move || {
                let list = list();
                with(|host| host.want_list(pane, list));
            }),
            Binding::Motion(pane, motion) => {
                let moving = Rc::clone(&motion);
                let effect = effect(move || {
                    let pose = moving.read();
                    with(|host| host.pose(pane, &pose));
                });
                with(|host| host.keep_motion(pane, effect, motion));
                effect
            }
        };
    }
}
