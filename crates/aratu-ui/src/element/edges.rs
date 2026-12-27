//! Elements that go to the edges of the column around them, such as rows in a card, and the lines between
//! rows.

use std::rc::Rc;

use aratu_layout::{Axis, Joins, Length, Scrolls, Side};
use aratu_scene::Rgba;

use super::description::Description;
use super::props::Prop;
use super::{Element, row};
use crate::text_scale;

const LINE: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Edges {
    kind: Kind,
    words: u8,
    letters: u8,
    divides_rows: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Inside,
    AsChildren,
    Line,
    ToEdges,
    Row,
    AroundRow,
}

impl Edges {
    pub(super) const AS_CHILDREN: Self = Self {
        kind: Kind::AsChildren,
        words: 0,
        letters: 0,
        divides_rows: false,
    };

    pub(crate) fn may_join(self) -> bool {
        self.kind != Kind::Inside
    }

    pub(crate) fn go_by_children(self) -> bool {
        self.kind == Kind::AsChildren
    }

    pub(super) fn follow_children(&mut self) {
        if self.kind == Kind::Inside {
            self.kind = Kind::AsChildren;
        }
    }

    pub(crate) fn joins(self) -> Joins {
        match self.kind {
            Kind::Inside | Kind::AsChildren => Joins::Nothing,
            Kind::Line => Joins::Neighbors,
            Kind::ToEdges | Kind::Row | Kind::AroundRow => Joins::Edges,
        }
    }
}

pub(crate) type ReadColor = Rc<dyn Fn() -> Rgba>;

// What a column has for its rows, also for those that come later.
struct ForRows {
    sides: [f32; 2],
    line: Option<ReadColor>,
}

impl ForRows {
    fn fit(&self, child: &mut Element) {
        let kind = child.edges.kind;
        if matches!(kind, Kind::ToEdges | Kind::Row) && child.has_fixed_padding() {
            let sides = [Side::PaddingLeft, Side::PaddingRight];
            for (side, least) in sides.into_iter().zip(self.sides) {
                if matches!(child.layout.length(side), Length::Points(own) if own < least) {
                    child.layout.set(side, Length::Points(least));
                }
            }
        }
        if let Some(color) = &self.line
            && matches!(kind, Kind::Row | Kind::AroundRow)
        {
            let line = child.line_above(Rc::clone(color));
            child.push(line);
        }
    }
}

impl Element {
    /// Takes the element to the edges of the column around it, over its padding, as a photo at the top of a
    /// card. Its own padding at the sides is no less then, and there is no gap between two such elements.
    pub fn edge_to_edge(mut self) -> Self {
        self.edges.kind = Kind::ToEdges;
        self
    }

    /// Has a row go to the edges. Its words begin this far after its padding: points, and an icon in this
    /// size of letters.
    #[doc(hidden)]
    pub fn as_row(mut self, words: f32, letters: f32) -> Self {
        self.edges = Edges {
            kind: Kind::Row,
            words: words as u8,
            letters: letters as u8,
            ..self.edges
        };
        self
    }

    /// Has an element that shows a row, such as one to swipe, go to the edges as that does.
    #[doc(hidden)]
    pub fn around_row(mut self, inside: &Self) -> Self {
        if inside.edges.kind == Kind::Row {
            let padding = inside.points(Side::PaddingLeft) as u8;
            self.edges = Edges {
                kind: Kind::AroundRow,
                words: padding.saturating_add(inside.edges.words),
                ..inside.edges
            };
        }
        self
    }

    /// Has a line lie between two rows with no gap.
    #[doc(hidden)]
    pub fn as_line(mut self) -> Self {
        self.edges.kind = Kind::Line;
        self
    }

    /// Draws a line in the color of the border above each row but the first, from where its words begin.
    #[doc(hidden)]
    pub fn dividing_rows(mut self) -> Self {
        self.edges.divides_rows = true;
        self
    }

    /// Returns its width, if it is a fixed one in points.
    #[doc(hidden)]
    pub fn fixed_width(&self) -> Option<f32> {
        match self.layout.length(Side::Width) {
            Length::Points(width) => Some(width),
            Length::Auto | Length::Fraction(_) => None,
        }
    }

    fn points(&self, side: Side) -> f32 {
        match self.layout.length(side) {
            Length::Points(points) => points,
            Length::Auto | Length::Fraction(_) => 0.0,
        }
    }

    // What covers the app, such as a notch, is not for a row to cover. What scrolls goes on under a bar.
    pub(crate) fn keeps_padding(&self) -> bool {
        let scrolls = self.layout.scrolls != Scrolls::Nowhere;
        let rare = self.rare_layout.as_ref();
        rare.is_some_and(|rare| rare.sides_follow || rare.padding.is_some() && !scrolls)
    }

    #[cold]
    pub(super) fn fit_row(&mut self, child: &mut Self) {
        self.edges.follow_children();
        let Some(mut around) = self.for_rows() else {
            return;
        };
        if around.line.is_some() && self.children.end_in_no_row() {
            around.line = None;
        }
        if let Some(show) = &mut child.show {
            let build = Rc::clone(&show.build);
            show.build = Rc::new(move || {
                let mut child = build();
                around.fit(&mut child);
                child
            });
        } else {
            around.fit(child);
        }
    }

    pub(super) fn fitting<T>(
        &mut self,
        child: impl Fn(T) -> Self + 'static,
    ) -> impl Fn(T) -> Self + 'static {
        self.edges.follow_children();
        let around = self.for_rows();
        move |item| {
            let mut child = child(item);
            if let Some(around) = &around {
                around.fit(&mut child);
            }
            child
        }
    }

    #[inline]
    fn for_rows(&mut self) -> Option<ForRows> {
        let sides = [Side::PaddingLeft, Side::PaddingRight].map(|side| self.points(side));
        let divides_rows = self.edges.divides_rows;
        if !divides_rows && sides == [0.0; 2] || self.layout.direction != Axis::Vertical {
            return None;
        }
        let line = divides_rows.then(|| self.color_of_lines());
        Some(ForRows { sides, line })
    }

    fn color_of_lines(&mut self) -> ReadColor {
        let Description {
            rare_layout,
            border: (_, border),
            ..
        } = &mut *self.0;
        let rare = rare_layout.get_or_insert_default();
        let color = rare.color_of_lines.get_or_insert_with(|| {
            let read = std::mem::replace(border, Prop::Fixed(Rgba::TRANSPARENT)).reader();
            let color: ReadColor = read.into();
            let of_border = Rc::clone(&color);
            *border = Prop::Reactive(Box::new(move || of_border()));
            color
        });
        Rc::clone(color)
    }

    fn line_above(&self, color: ReadColor) -> Self {
        let Edges { words, letters, .. } = self.edges;
        let start = self.points(Side::PaddingLeft) + f32::from(words);
        let line = row().absolute().top(0.0).right(0.0).height(LINE);
        let mut line = line.as_line();
        line.source = self.source;
        let line = line.background(move || color());
        let mut line = if letters == 0 {
            line.left(start)
        } else {
            line.left(move || start + f32::from(letters) * text_scale())
        };
        line.floats = self.edges.kind == Kind::AroundRow;
        line
    }
}
