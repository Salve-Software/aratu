//! What a screen is described with: elements, and the properties set on them.

pub(crate) mod access;
pub(crate) mod fields;
pub(crate) mod fillings;
pub(crate) mod handlers;
pub(crate) mod lists;
pub(crate) mod looks;
pub(crate) mod motion;
pub(crate) mod props;
pub(crate) mod sizes;
pub(crate) mod texts;

use aratu_layout::{Axis, Style};
use aratu_scene::{Corners, Rgba};

use access::AccessSpec;
use fields::FieldSpec;
use fillings::Filling;
use handlers::Handlers;
use lists::{KeyedSpec, RegionSpec, ScrollSpec};
use looks::TrimSpec;
use motion::MotionSpec;
use props::Prop;
use sizes::Restyle;
use texts::{Content, TextSpec};

/// The description of an element and its children, consumed once when mounting the screen.
pub struct Element {
    pub(crate) layout: Style,
    pub(crate) restyles: Vec<Restyle>,
    pub(crate) background: Option<Prop<Rgba>>,
    pub(crate) round: (f32, Corners),
    pub(crate) border: (f32, Prop<Rgba>),
    pub(crate) text: Option<TextSpec>,
    pub(crate) overlay: bool,
    pub(crate) trim: Option<Box<TrimSpec>>,
    pub(crate) handlers: Option<Box<Handlers>>,
    pub(crate) motion: Option<Box<MotionSpec>>,
    pub(crate) access: Option<Box<AccessSpec>>,
    pub(crate) field: Option<Box<FieldSpec>>,
    pub(crate) filling: Option<Box<Filling>>,
    pub(crate) scroll: Option<Box<ScrollSpec>>,
    pub(crate) region: Option<Box<RegionSpec>>,
    pub(crate) keyed: Option<KeyedSpec>,
    pub(crate) children: Vec<Element>,
}

fn flex(direction: Axis) -> Element {
    Element {
        layout: Style::new(direction),
        restyles: Vec::new(),
        background: None,
        round: (0.0, Corners::ALL),
        border: (0.0, Prop::Fixed(Rgba::TRANSPARENT)),
        text: None,
        overlay: false,
        trim: None,
        handlers: None,
        motion: None,
        access: None,
        field: None,
        filling: None,
        scroll: None,
        region: None,
        keyed: None,
        children: Vec::new(),
    }
}

pub fn row() -> Element {
    flex(Axis::Horizontal)
}

pub fn column() -> Element {
    flex(Axis::Vertical)
}

impl Element {
    /// Whether it needs a box for a finger to land on, or for the links in its text to.
    pub(crate) fn is_hit(&self) -> bool {
        let handlers = self.handlers.as_ref();
        let text = self.text.as_ref();
        handlers.is_some_and(|handlers| handlers.are_touched())
            || text.is_some_and(|text| matches!(text.content, Content::Spans(_)))
    }

    /// Whether it has something that few elements do, which is kept apart.
    pub(crate) fn is_noted(&self) -> bool {
        let shows_view = matches!(self.filling.as_deref(), Some(Filling::Guest(_)));
        self.motion.is_some() || self.handlers.is_some() || self.access.is_some() || shows_view
    }

    pub fn child(mut self, child: Element) -> Self {
        self.children.push(child);
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = Element>) -> Self {
        self.children.extend(children);
        self
    }
}
