//! What an element and its children paint, for the ones that may cover others.

use super::Element;
use super::media::Media;
use super::motion::MotionSpec;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Paints {
    #[default]
    Nothing,
    Boxes,
    Letters,
    Mixed,
}

impl Paints {
    fn with(self, other: Self) -> Self {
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

impl Element {
    pub(crate) fn content(&self) -> Content {
        let has_look = self.background.is_some() || self.border.0 > 0.0;
        let has_box = has_look || self.decoration.is_some() || self.needs_hit_area();
        let media = self.media.as_deref();
        let shows_view = matches!(media, Some(Media::NativeView(_)));
        let is_dynamic = self.show.is_some() || self.each.is_some();
        let motion = self.motion.as_deref();
        let mut content = Content {
            paints: match (has_box, media.is_some(), self.text.is_some()) {
                (false, false, false) => Paints::Nothing,
                (true, false, false) => Paints::Boxes,
                (false, false, true) => Paints::Letters,
                _ => Paints::Mixed,
            },
            has_layers: is_dynamic
                || shows_view
                || self.scroll.is_some()
                || self.field.is_some()
                || motion.is_some(),
            moves: is_dynamic || motion.is_some_and(MotionSpec::moves),
        };
        for child in self.children.iter().filter(|child| !child.floats) {
            let inside = child.content();
            content.paints = content.paints.with(inside.paints);
            content.has_layers |= inside.has_layers;
            content.moves |= inside.moves;
        }
        content
    }

    pub(crate) fn only_fades(&self) -> bool {
        let fades = |motion: &MotionSpec| motion.opacity.is_some();
        self.motion.as_deref().is_some_and(fades) && self.stays_in_place()
    }

    fn stays_in_place(&self) -> bool {
        let moves = self.motion.as_deref().is_some_and(MotionSpec::moves);
        let is_dynamic = self.show.is_some() || self.each.is_some();
        !moves && !is_dynamic && self.children.iter().all(Self::stays_in_place)
    }

    pub(super) fn push(&mut self, mut child: Self) {
        let is_picture = matches!(self.media.as_deref(), Some(Media::Image(_)));
        child.floats |=
            is_picture && matches!(child.content().paints, Paints::Boxes | Paints::Mixed);
        self.children.push(child);
    }
}
