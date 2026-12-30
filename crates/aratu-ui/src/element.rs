//! The elements that describe a screen, and their properties.

pub(crate) mod access;
pub(crate) mod content;
pub(crate) mod decoration;
mod description;
mod direction;
mod disabled;
mod edges;
pub(crate) mod fields;
pub(crate) mod handlers;
pub(crate) mod layout;
pub(crate) mod lists;
pub(crate) mod live_drawing;
pub(crate) mod media;
pub(crate) mod motion;
mod parts;
mod pressed;
pub(crate) mod props;
pub(crate) mod signposts;
pub(crate) mod source;
pub(crate) mod texts;
pub(crate) mod words;

use std::ops::{Deref, DerefMut};

use aratu_layout::Axis;

use description::Description;
use media::Media;
use source::Source;
use texts::TextSpec;

/// The description of an element and its children, consumed when it is mounted.
#[must_use = "an element shows once it is a `child` of another one, which is what `child` returns"]
pub struct Element(Box<Description>);

#[doc(hidden)]
impl Deref for Element {
    type Target = Description;

    fn deref(&self) -> &Description {
        &self.0
    }
}

#[doc(hidden)]
impl DerefMut for Element {
    fn deref_mut(&mut self) -> &mut Description {
        &mut self.0
    }
}

#[track_caller]
fn flex(direction: Axis) -> Element {
    Element(Description::in_box(direction, Source::of_caller()))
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
    // Of one that was read.
    pub(crate) fn keep_spare(self) {
        self.0.keep_spare();
    }

    pub(crate) fn needs_hit_area(&self) -> bool {
        self.is_handled() || self.has_parts()
    }

    pub(crate) fn is_handled(&self) -> bool {
        let handlers = self.handlers.as_ref();
        handlers.is_some_and(|handlers| handlers.need_hit_area())
    }

    pub(crate) fn has_parts(&self) -> bool {
        self.text.as_ref().is_some_and(TextSpec::has_parts)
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
        let shows_view = self.media.as_deref().is_some_and(Media::has_a_layer);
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
