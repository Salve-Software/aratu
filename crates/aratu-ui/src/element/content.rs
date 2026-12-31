//! What an element and its children paint, for the ones that may cover others.

use super::media::Media;
use super::motion::MotionSpec;
use super::{Element, blank};
use crate::host::masks::style_of_shape;
use crate::host::nodes::NodeRef;

pub(crate) const NO_CHILDREN: &str = "a text has no children: put both in a `row` or a `column`, or \
                                      make one text of parts, `rich([span(\"Page \"), \
                                      span(\"120\").bold()])`";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Paints {
    #[default]
    Nothing,
    Boxes,
    Letters,
    Mixed,
}

impl Paints {
    pub(crate) fn with(self, other: Self) -> Self {
        match (self, other) {
            (Self::Nothing, paints) | (paints, Self::Nothing) => paints,
            (one, other) if one == other => one,
            _ => Self::Mixed,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Content {
    pub(crate) paints: Paints,
    pub(crate) has_layers: bool,
    pub(crate) moves: bool,
}

impl Content {
    pub(crate) fn of([has_box, has_picture, is_text]: [bool; 3]) -> Self {
        Self {
            paints: match (has_box, has_picture, is_text) {
                (false, false, false) => Paints::Nothing,
                (true, false, false) => Paints::Boxes,
                (false, false, true) => Paints::Letters,
                _ => Paints::Mixed,
            },
            ..Self::default()
        }
    }

    pub(crate) fn add(&mut self, other: Self) {
        self.paints = self.paints.with(other.paints);
        self.has_layers |= other.has_layers;
        self.moves |= other.moves;
    }
}

impl Element {
    pub(crate) fn content(&self) -> Content {
        let has_look = self.background.is_some() || self.border.0 > 0.0;
        let has_box = has_look || self.decoration.is_some() || self.needs_hit_area();
        let media = self.media.as_deref();
        let shows_view = media.is_some_and(Media::has_a_layer);
        let is_dynamic = self.show.is_some() || self.each.is_some();
        let motion = self.motion.as_deref();
        let mut content = Content {
            has_layers: is_dynamic
                || shows_view
                || self.scroll.is_some()
                || self.field.is_some()
                || motion.is_some(),
            moves: is_dynamic || motion.is_some_and(MotionSpec::moves),
            ..Content::of([has_box, media.is_some(), self.text.is_some()])
        };
        content.add(self.inside);
        content
    }

    pub(crate) fn shows_only_children(&self) -> bool {
        self.background.is_none() && self.border.0 == 0.0 && self.decoration.is_none()
    }

    pub(crate) fn only_fades(&self) -> bool {
        let fades = |motion: &MotionSpec| motion.opacity.is_some() || motion.faded.is_some();
        self.motion.as_deref().is_some_and(fades) && self.stays_in_place()
    }

    fn stays_in_place(&self) -> bool {
        let moves = self.motion.as_deref().is_some_and(MotionSpec::moves);
        let is_dynamic = self.show.is_some() || self.each.is_some();
        !moves && !is_dynamic && !self.has_restless_child
    }

    // A layer paints its boxes under its pictures, and all of it under what floats.
    fn raises(&self, child: &Self, paints: Paints) -> bool {
        let is_picture = matches!(self.media.as_deref(), Some(Media::Image(_)));
        let has_box = matches!(paints, Paints::Boxes | Paints::Mixed);
        is_picture && has_box || self.has_floating_child && child.layout.relative
    }

    #[track_caller]
    pub(super) fn push(&mut self, mut child: Self) {
        assert!(self.text.is_none(), "{NO_CHILDREN}");
        debug_assert!(
            (self.scroll.as_ref()).is_none_or(|scroll| scroll.rows.is_none()),
            "a list has its rows and no other children: put both in a column"
        );
        let waits = if child.edges.may_join() {
            self.fit_row(&mut child)
        } else {
            None
        };
        let content = child.content();
        child.floats |= self.may_raise_children && self.raises(&child, content.paints);
        if child.floats {
            (self.has_floating_child, self.may_raise_children) = (true, true);
            self.inside.moves |= content.moves;
        } else {
            self.inside.add(content);
        }
        self.has_restless_child |= !child.stays_in_place();
        let field = child.extract_field();
        self.children.push(&mut child, field);
        if let Some(rows) = waits {
            self.keep_rows_for_later(rows);
        }
        child.keep_spare();
    }

    // It is seen over the app and in no layer of the element, so a list may have one beside its rows.
    pub(crate) fn push_overlay(&mut self, mut overlay: Self) {
        self.children.push(&mut overlay, None);
        overlay.keep_spare();
    }

    #[track_caller]
    pub(super) fn push_mask(&mut self, mask: Self) {
        assert!(
            self.text.is_none() && self.field.is_none(),
            "a text has no mask of its own: put it in a row or a column"
        );
        self.inside.has_layers = true;
        let mut shape = blank();
        shape.layout = style_of_shape();
        shape.push(mask);
        self.children.push_shape(&mut shape);
    }

    #[track_caller]
    pub(crate) fn push_node(&mut self, node: NodeRef) {
        assert!(self.text.is_none(), "{NO_CHILDREN}");
        self.inside.add(Content {
            paints: Paints::Mixed,
            has_layers: true,
            moves: true,
        });
        self.has_restless_child = true;
        let pushed = self.children.push_node(node);
        if pushed.may_cover {
            (self.has_floating_child, self.may_raise_children) = (true, true);
        }
        if pushed.may_join {
            self.edges.follow_children();
        }
    }
}
