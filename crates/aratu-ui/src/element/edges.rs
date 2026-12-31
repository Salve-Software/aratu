//! Elements that go to the edges of the column around them, such as rows in a card, and the lines between
//! rows.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_layout::{Axis, Joins, Length, Scrolls, Side};
use aratu_scene::Rgba;

use super::description::Description;
use super::props::Prop;
use super::{Element, row};
use crate::host::drafts::raise_side_padding;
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

#[derive(Default)]
pub(crate) struct SidesLater {
    sides: Cell<[f32; 2]>,
    of_around: RefCell<Option<Rc<SidesLater>>>,
}

impl SidesLater {
    fn get(&self) -> [f32; 2] {
        match &*self.of_around.borrow() {
            Some(around) => around.get(),
            None => self.sides.get(),
        }
    }

    fn get_own(&self) -> [f32; 2] {
        if self.of_around.borrow().is_some() {
            return [0.0; 2];
        }
        self.sides.get()
    }

    fn follow(&self, around: &ForRows) {
        let around = around.later.clone().unwrap_or_else(|| {
            Rc::new(Self {
                sides: Cell::new(around.sides),
                ..Self::default()
            })
        });
        *self.of_around.borrow_mut() = Some(around);
    }
}

// What a column has for its rows, also for those that come later.
#[derive(Clone)]
struct ForRows {
    sides: [f32; 2],
    later: Option<Rc<SidesLater>>,
    line: Option<ReadColor>,
}

pub(super) enum RowsThatWait {
    Itself,
    Inside(Vec<u32>),
}

impl ForRows {
    fn sides_of(&self, child: &Element) -> [f32; 2] {
        match &self.later {
            Some(later) if child.layout.absolute => later.get_own(),
            Some(later) => later.get(),
            None => self.sides,
        }
    }

    fn fit(&self, child: &mut Element) {
        if child.show.is_none() {
            self.fit_now(child);
        } else if child.lies_as_children() {
            self.fit_once_shown(child);
        }
    }

    fn fit_once_shown(&self, child: &mut Element) {
        if let Some(show) = &mut child.show {
            let around = self.clone();
            let build = Rc::clone(&show.build);
            show.build = Rc::new(move || {
                let mut child = build();
                around.fit(&mut child);
                child
            });
        }
    }

    fn fit_now(&self, child: &mut Element) {
        let kind = child.edges.kind;
        let least_sides = self.sides_of(child);
        if matches!(kind, Kind::ToEdges | Kind::Row) && child.has_fixed_padding() {
            let sides = [Side::PaddingLeft, Side::PaddingRight];
            for (side, least) in sides.into_iter().zip(least_sides) {
                if matches!(child.layout.length(side), Length::Points(own) if own < least) {
                    child.layout.set(side, Length::Points(least));
                }
            }
        }
        if child.lies_as_children()
            && let Some(rare) = child.rare_layout.as_mut()
        {
            if let Some(later) = &rare.sides_later {
                later.follow(self);
            }
            if least_sides != [0.0; 2] && !rare.rows_later.is_empty() {
                raise_side_padding(&std::mem::take(&mut rare.rows_later), least_sides);
            }
        }
        if let Some(color) = &self.line
            && matches!(kind, Kind::Row | Kind::AroundRow)
        {
            let line = child.line_above(Rc::clone(color), self.later.as_ref());
            child.push(line);
        }
    }
}

impl Element {
    /// Takes the element to the edges of the column around it, over a padding that follows no signal, as a
    /// photo at the top of a card. Its own padding at the sides is no less then, and two such have no gap.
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

    pub(crate) fn joins_as_children(&self) -> bool {
        let rare = self.rare_layout.as_ref();
        self.edges.go_by_children()
            && self.shows_only_children()
            && rare.is_none_or(|rare| !rare.width_follows)
    }

    // A column with no padding of its own lies as what it shows, so its rows cover the padding of the
    // column around it (ADR-0137).
    fn lies_as_children(&self) -> bool {
        self.joins_as_children()
            && self.lets_rows_cover()
            && !self.layout.absolute
            && self.has_fixed_padding()
            && Side::PADDINGS
                .iter()
                .all(|side| self.layout.length(*side) == Length::Points(0.0))
            && self.layout.scrolls == Scrolls::Nowhere
            && self.layout.length(Side::Width) == Length::Auto
    }

    fn lets_rows_cover(&self) -> bool {
        let style = &self.layout;
        let is_column = style.direction == Axis::Vertical && !style.wraps && !style.reversed;
        is_column && !self.keeps_padding()
    }

    #[cold]
    pub(super) fn fit_row(&mut self, child: &mut Self) -> Option<RowsThatWait> {
        self.edges.follow_children();
        if child.show.is_none()
            && !child.lies_as_children()
            && let Some(mut around) = self.for_rows()
        {
            around.line = around.line.filter(|_| !self.children.end_in_no_row());
            let has_sides = around.sides != [0.0; 2];
            around.later = (!has_sides).then(|| self.sides_later());
            around.fit(child);
            if has_sides {
                return None;
            }
        }
        self.wait_for_sides(child)
    }

    fn wait_for_sides(&mut self, child: &mut Self) -> Option<RowsThatWait> {
        if !self.lets_rows_cover() || child.layout.absolute {
            return None;
        }
        if child.show.is_some() {
            let mut around = self.later_rows();
            around.line = around.line.filter(|_| !self.children.end_in_no_row());
            around.fit(child);
            return None;
        }
        if child.lies_as_children() && child.waits_for_sides() {
            self.later_rows().fit(child);
        }
        if matches!(child.edges.kind, Kind::ToEdges | Kind::Row) && child.has_fixed_padding() {
            return Some(RowsThatWait::Itself);
        }
        if !child.lies_as_children() {
            return None;
        }
        let rows = (child.rare_layout.as_mut()).map(|rare| std::mem::take(&mut rare.rows_later));
        rows.filter(|rows| !rows.is_empty())
            .map(RowsThatWait::Inside)
    }

    pub(super) fn keep_rows_for_later(&mut self, waiting: RowsThatWait) {
        let last = self.children.last();
        let kept = &mut self.rare_layout.get_or_insert_default().rows_later;
        match waiting {
            RowsThatWait::Itself => kept.extend(last),
            RowsThatWait::Inside(rows) => kept.extend(rows),
        }
    }

    fn later_rows(&mut self) -> ForRows {
        ForRows {
            sides: [0.0; 2],
            later: Some(self.sides_later()),
            line: self.edges.divides_rows.then(|| self.color_of_lines()),
        }
    }

    pub(super) fn fitting<T>(
        &mut self,
        child: impl Fn(T) -> Self + 'static,
    ) -> impl Fn(T) -> Self + 'static {
        self.edges.follow_children();
        let around = self.lets_rows_cover().then(|| self.later_rows());
        move |item| {
            let mut child = child(item);
            if let Some(around) = &around {
                around.fit(&mut child);
            }
            child
        }
    }

    // A padding may be set after the children, so it counts once all of the column is said.
    pub(crate) fn take_rows_to_raise(&mut self) -> Option<(Vec<u32>, [f32; 2])> {
        let sides = self.side_padding();
        if sides == [0.0; 2] || !self.lets_rows_cover() {
            return None;
        }
        let rare = self.rare_layout.as_mut()?;
        if let Some(later) = &rare.sides_later {
            later.sides.set(sides);
        }
        Some((std::mem::take(&mut rare.rows_later), sides))
    }

    fn side_padding(&self) -> [f32; 2] {
        [Side::PaddingLeft, Side::PaddingRight].map(|side| self.points(side))
    }

    fn waits_for_sides(&self) -> bool {
        (self.rare_layout.as_ref()).is_some_and(|rare| rare.sides_later.is_some())
    }

    fn sides_later(&mut self) -> Rc<SidesLater> {
        let rare = self.rare_layout.get_or_insert_default();
        Rc::clone(rare.sides_later.get_or_insert_default())
    }

    #[inline]
    pub(crate) fn fit_what_it_shows(&mut self) {
        if self.show.is_some()
            && !self.lies_as_children()
            && let Some(own) = self.for_rows()
        {
            own.fit_once_shown(self);
        }
    }

    #[inline]
    fn for_rows(&mut self) -> Option<ForRows> {
        let sides = self.side_padding();
        let divides_rows = self.edges.divides_rows;
        if !divides_rows && sides == [0.0; 2] || !self.lets_rows_cover() {
            return None;
        }
        let line = divides_rows.then(|| self.color_of_lines());
        Some(ForRows {
            sides,
            later: None,
            line,
        })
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

    fn line_above(&self, color: ReadColor, later: Option<&Rc<SidesLater>>) -> Self {
        let Edges { words, letters, .. } = self.edges;
        let (padding, words) = (self.points(Side::PaddingLeft), f32::from(words));
        let start = padding + words;
        let later = later.filter(|_| self.edges.kind == Kind::Row && self.has_fixed_padding());
        let line = row().absolute().top(0.0).right(0.0).height(LINE);
        let mut line = line.as_line();
        line.source = self.source;
        let line = line.background(move || color());
        let mut line = if let Some(later) = later.cloned() {
            line.left(move || {
                padding.max(later.get()[0]) + words + f32::from(letters) * text_scale()
            })
        } else if letters == 0 {
            line.left(start)
        } else {
            line.left(move || start + f32::from(letters) * text_scale())
        };
        line.floats = self.edges.kind == Kind::AroundRow;
        line
    }
}
