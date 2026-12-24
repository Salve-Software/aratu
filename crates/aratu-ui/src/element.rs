//! The elements that describe a screen, and their properties.

pub(crate) mod access;
pub(crate) mod content;
pub(crate) mod decoration;
pub(crate) mod fields;
pub(crate) mod handlers;
pub(crate) mod layout;
pub(crate) mod lists;
pub(crate) mod media;
pub(crate) mod motion;
pub(crate) mod props;
pub(crate) mod source;
pub(crate) mod texts;

use aratu_layout::{Axis, Style};
use aratu_scene::{Corners, Rgba};

use access::AccessSpec;
use content::Content;
use decoration::DecorationSpec;
use fields::FieldSpec;
use handlers::Handlers;
use layout::LayoutUpdates;
use lists::{EachSpec, ScrollSpec, ShowSpec};
use media::Media;
use motion::MotionSpec;
use props::Prop;
use source::Source;
use texts::{TextContent, TextSpec};

use crate::host::drafts::Children;

/// The description of an element and its children, consumed when it is mounted.
pub struct Element {
    pub(crate) layout: Style,
    pub(crate) layout_updates: Option<Box<LayoutUpdates>>,
    pub(crate) background: Option<Prop<Rgba>>,
    pub(crate) rounding: (f32, Corners),
    pub(crate) border: (f32, Prop<Rgba>),
    pub(crate) text: Option<TextSpec>,
    pub(crate) floats: bool,
    pub(crate) is_over_app: bool,
    pub(crate) decoration: Option<Box<DecorationSpec>>,
    pub(crate) handlers: Option<Box<Handlers>>,
    pub(crate) motion: Option<Box<MotionSpec>>,
    pub(crate) access: Option<Box<AccessSpec>>,
    pub(crate) field: Option<Box<FieldSpec>>,
    pub(crate) media: Option<Box<Media>>,
    pub(crate) scroll: Option<Box<ScrollSpec>>,
    pub(crate) show: Option<Box<ShowSpec>>,
    pub(crate) each: Option<EachSpec>,
    pub(crate) children: Children,
    pub(crate) inside: Content,
    pub(crate) has_restless_child: bool,
    pub(crate) source: Source,
}

#[track_caller]
fn flex(direction: Axis) -> Element {
    Element {
        layout: Style::new(direction),
        layout_updates: None,
        background: None,
        rounding: (0.0, Corners::ALL),
        border: (0.0, Prop::Fixed(Rgba::TRANSPARENT)),
        text: None,
        floats: false,
        is_over_app: false,
        decoration: None,
        handlers: None,
        motion: None,
        access: None,
        field: None,
        media: None,
        scroll: None,
        show: None,
        each: None,
        children: Children::default(),
        inside: Content::default(),
        has_restless_child: false,
        source: Source::of_caller(),
    }
}

#[track_caller]
pub(crate) fn blank() -> Element {
    flex(Axis::Vertical)
}

#[track_caller]
pub fn row() -> Element {
    flex(Axis::Horizontal)
}

#[track_caller]
pub fn column() -> Element {
    flex(Axis::Vertical)
}

impl Element {
    pub(crate) fn needs_hit_area(&self) -> bool {
        let handlers = self.handlers.as_ref();
        let text = self.text.as_ref();
        handlers.is_some_and(|handlers| handlers.need_hit_area())
            || text.is_some_and(|text| matches!(text.content, TextContent::Spans(_)))
    }

    pub(crate) fn into_box(self) -> Self {
        let is_dynamic = self.show.is_some() || self.each.is_some() || self.scroll.is_some();
        let is_leaf = self.text.is_some() || self.media.is_some() || self.field.is_some();
        if is_dynamic || is_leaf {
            column().child(self.grow(1.0))
        } else {
            self
        }
    }

    pub(crate) fn has_rare_properties(&self) -> bool {
        let shows_view = matches!(self.media.as_deref(), Some(Media::NativeView(_)));
        self.motion.is_some() || self.handlers.is_some() || self.access.is_some() || shows_view
    }

    #[track_caller]
    pub fn child(mut self, child: impl Into<Element>) -> Self {
        self.push(child.into());
        self
    }

    #[track_caller]
    pub fn children<E: Into<Element>>(mut self, children: impl IntoIterator<Item = E>) -> Self {
        for child in children {
            self.push(child.into());
        }
        self
    }
}
