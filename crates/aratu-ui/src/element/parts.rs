//! What only some elements have. In development, a property of a text that is given to a box ends the
//! app and says so, for it would do nothing without a word.

use super::Element;
use super::fields::FieldSpec;
use super::lists::{RowSpec, ScrollSpec};
use super::media::{ImageSpec, Media};
use super::texts::{TextSpec, TypefaceSpec};

impl Element {
    pub(super) fn with_text(mut self, name: &str, change: impl FnOnce(&mut TextSpec)) -> Self {
        let owners = "a `text`, a `rich`, an `icon` or a field";
        self.expect_part(self.text.is_some(), name, owners);
        self.text.as_mut().map(change);
        self
    }

    pub(super) fn with_typeface(self, name: &str, change: impl FnOnce(&mut TypefaceSpec)) -> Self {
        self.with_text(name, |text| change(text.typeface.get_or_insert_default()))
    }

    pub(super) fn with_field(mut self, name: &str, change: impl FnOnce(&mut FieldSpec)) -> Self {
        let owners = "a `text_input` or a `text_area`";
        self.expect_part(self.field.is_some(), name, owners);
        self.field.as_deref_mut().map(change);
        self
    }

    pub(super) fn with_scroll(mut self, name: &str, change: impl FnOnce(&mut ScrollSpec)) -> Self {
        let scrolls = |scroll: &ScrollSpec| !scroll.only_clips;
        let is_there = self.scroll.as_deref().is_some_and(scrolls);
        self.expect_part(is_there, name, "a `scroll` or a list");
        let scroll = self.scroll.as_deref_mut().filter(|scroll| scrolls(scroll));
        scroll.map(change);
        self
    }

    pub(crate) fn with_rows(mut self, name: &str, change: impl FnOnce(&mut RowSpec)) -> Self {
        let is_there = (self.scroll.as_ref()).is_some_and(|scroll| scroll.rows.is_some());
        let owners = "a `list_of`, a `list` or another list, and not for an `each`";
        self.expect_part(is_there, name, owners);
        let rows = self.scroll.as_mut().and_then(|scroll| scroll.rows.as_mut());
        rows.map(change);
        self
    }

    pub(super) fn with_picture(mut self, name: &str, change: impl FnOnce(&mut ImageSpec)) -> Self {
        let is_there = matches!(self.media.as_deref(), Some(Media::Image(_)));
        self.expect_part(is_there, name, "an `image`");
        if let Some(Media::Image(picture)) = self.media.as_deref_mut() {
            change(picture);
        }
        self
    }

    fn expect_part(&self, is_there: bool, name: &str, owners: &str) {
        debug_assert!(
            is_there,
            "`{name}` is for {owners}, which the element made at {} is not. It is not passed on to \
             what is inside, and a component takes its own properties before it is an element",
            self.source
        );
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use crate::{Rgba, column, list, row, signal, text};

    #[test]
    #[should_panic(expected = "`font_size` is for a `text`, a `rich`, an `icon` or a field")]
    fn a_box_has_no_letters() {
        let _ = column().child(text("Low tide")).font_size(20.0);
    }

    #[test]
    #[should_panic(expected = "the element made at crates/aratu-ui/src/element/parts.rs:")]
    fn the_line_is_told() {
        let _ = row().color(Rgba::BLACK);
    }

    #[test]
    #[should_panic(expected = "`focused` is for a `text_input` or a `text_area`")]
    fn a_text_is_not_written_in() {
        let _ = text("Low tide").focused(signal(true));
    }

    #[test]
    #[should_panic(expected = "a list has its rows and no other children")]
    fn a_list_has_only_rows() {
        let _ = list(3, 40.0, |_| row()).child(text("Low tide"));
    }

    #[test]
    #[should_panic(expected = "`position` is for a `scroll` or a list")]
    fn a_box_that_clips_does_not_scroll() {
        let _ = column().clip().position(signal(0.0));
    }
}
