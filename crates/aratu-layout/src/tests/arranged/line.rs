//! Rules for rows and columns, whose places are the ones of flexbox for all that they know of:
//! padding, gaps, alignment across, and children that grow. They place no absolute children.

use crate::{Align, Arrange, Axis, Child, Children, Extent, Inside, Room, Size, StyleRef};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Line {
    pub(crate) is_at_once: bool,
}

pub(crate) const BOTH: [Line; 2] = [Line { is_at_once: false }, Line { is_at_once: true }];

struct Space {
    rules: Line,
    axis: Axis,
    edges: [f32; 2],
    inner: [Extent; 2],
    whole: [f32; 2],
}

fn room(axis: Axis, main: Extent, cross: Extent) -> Room {
    let (width, height) = match axis {
        Axis::Horizontal => (main, cross),
        Axis::Vertical => (cross, main),
    };
    Room::new(width, height)
}

fn edges_of(style: StyleRef<'_>) -> [f32; 2] {
    let [left, top, right, bottom] = style.padding();
    [left + right, top + bottom]
}

fn inside(room: Room, edges: [f32; 2]) -> [Extent; 2] {
    let sides = [(room.width(), edges[0]), (room.height(), edges[1])];
    sides.map(|(side, edges)| match side {
        Extent::Exact(size) => Extent::Exact((size - edges).max(0.0)),
        Extent::AtMost(size) => Extent::AtMost((size - edges).max(0.0)),
        side => side,
    })
}

impl Space {
    fn new(rules: Line, own: StyleRef<'_>, room: Room) -> Self {
        let edges = edges_of(own);
        let inner = inside(room, edges);
        Self {
            rules,
            axis: own.direction(),
            edges,
            inner,
            whole: inner.map(|side| match side {
                Extent::Exact(size) => size,
                _ => f32::NAN,
            }),
        }
    }

    fn main(&self) -> usize {
        self.axis as usize
    }

    fn cross(&self) -> usize {
        1 - self.main()
    }

    fn says(&self, style: StyleRef<'_>, axis: usize) -> Option<f32> {
        let size = style.size(self.whole)[axis];
        (!size.is_nan()).then(|| size.max(edges_of(style)[axis]))
    }

    fn stretches(&self, own: StyleRef<'_>, style: StyleRef<'_>) -> bool {
        let align = style.align_self().unwrap_or(own.align());
        align == Align::Stretch && !style.has_size()[self.cross()]
    }

    // The room across the line for a child, in a line that is so large or is to be measured.
    fn across(&self, own: StyleRef<'_>, style: StyleRef<'_>, line: Extent) -> Extent {
        match (self.says(style, self.cross()), line) {
            (Some(size), _) => Extent::Exact(size),
            (None, Extent::Exact(size)) if self.stretches(own, style) => {
                Extent::Exact(size.max(edges_of(style)[self.cross()]))
            }
            (None, Extent::Exact(size)) if self.axis == Axis::Vertical => Extent::AtMost(size),
            (None, Extent::Exact(_)) => Extent::Free,
            (None, line) => line,
        }
    }

    fn room_for(
        &self,
        children: &Children<'_>,
        child: Child,
        main: Option<f32>,
        line: Extent,
    ) -> Room {
        let (own, style) = (children.own_style(), children.style(child));
        let main = main.or_else(|| self.says(style, self.main()));
        let across = self.across(own, style, line);
        room(self.axis, main.map_or(Extent::Free, Extent::Exact), across)
    }

    fn measure(
        &self,
        children: &mut Children<'_>,
        child: Child,
        main: Option<f32>,
        line: Extent,
    ) -> [f32; 2] {
        let room = self.room_for(children, child, main, line);
        let edges = edges_of(children.style(child));
        let is_to_be_padded =
            self.whole[0].is_nan() && children.style(child).has_padding_fractions();
        let Size { width, height } = if !self.rules.is_at_once || is_to_be_padded {
            children.content_size(child, room)
        } else if children.has_content(child) {
            let [width, height] = inside(room, edges);
            let content = children.measure(child, Room::new(width, height));
            Size::new(content.width + edges[0], content.height + edges[1])
        } else {
            children.lay_out(child, room)
        };
        [width.max(edges[0]), height.max(edges[1])]
    }

    fn width_of(&self, children: &mut Children<'_>, child: Child, line: Extent) -> f32 {
        if !self.rules.is_at_once {
            return self.measure(children, child, None, line)[0];
        }
        let room = self.room_for(children, child, None, line);
        let least = edges_of(children.style(child))[0];
        children.content_width(child, room).max(least)
    }

    fn in_line(children: &Children<'_>) -> Vec<Child> {
        let mut all = children.all();
        all.retain(|child| !children.style(*child).is_absolute());
        all
    }

    fn widest(&self, children: &mut Children<'_>, line: Extent) -> f32 {
        Self::in_line(children)
            .into_iter()
            .fold(0.0, |widest, child| {
                widest.max(self.width_of(children, child, line))
            })
    }

    fn resolve_fractions(&self, children: &mut Children<'_>, width: f32) {
        children.resolve_gaps(self.whole);
        for child in children.all() {
            children.resolve_padding(child, width);
        }
    }

    // Notes the size of each child, and returns the size of all.
    fn solve(&self, children: &mut Children<'_>) -> [f32; 2] {
        self.resolve_fractions(children, self.whole[0]);
        let (main, cross) = (self.main(), self.cross());
        let line = match self.inner[cross] {
            Extent::Exact(size) => Extent::Exact(size),
            other if self.axis == Axis::Vertical => Extent::Exact(self.widest(children, other)),
            _ => Extent::Free,
        };
        let count = Self::in_line(children).len();
        let gaps = children.own_style().gaps()[main] * count.saturating_sub(1) as f32;
        let (mut total, mut growth) = (gaps, 0.0);
        for child in Self::in_line(children) {
            let size = self.measure(children, child, None, line);
            children.set_note(child, [size[0], size[1], 0.0, 0.0]);
            total += size[main];
            growth += children.style(child).grow();
        }
        let free = self.whole[main] - total;
        let mut across = 0.0_f32;
        for child in Self::in_line(children) {
            let [width, height, ..] = children.note(child);
            let mut size = [width, height];
            let grow = children.style(child).grow();
            if free > 0.0 && grow > 0.0 {
                let long = size[main] + free * grow / growth;
                size = self.measure(children, child, Some(long), line);
                children.set_note(child, [size[0], size[1], 0.0, 0.0]);
            }
            across = across.max(size[cross]);
        }
        let mut size = [0.0; 2];
        size[main] = total;
        size[cross] = match line {
            Extent::Exact(size) => size,
            _ => across,
        };
        size
    }
}

impl Arrange for Line {
    fn size(&self, room: Room, children: &mut Children<'_>) -> Size {
        let space = Space::new(*self, children.own_style(), room);
        let taken = space.solve(children);
        let sides = [room.width(), room.height()];
        let size: [f32; 2] = std::array::from_fn(|axis| match sides[axis] {
            Extent::Exact(size) => size,
            _ => taken[axis] + space.edges[axis],
        });
        size.into()
    }

    fn wraps_content(&self) -> bool {
        true
    }

    fn is_same_if_given(&self, _: Axis, own: StyleRef<'_>, inside: Inside) -> bool {
        !(inside.has_fractions || own.has_gap_fractions())
    }

    fn is_as_wide_at_any_height(&self, _: StyleRef<'_>) -> bool {
        self.is_at_once
    }

    fn place(&self, room: Room, size: Size, children: &mut Children<'_>) {
        let size = <[f32; 2]>::from(size);
        let own = children.own_style();
        let space = Space::new(*self, own, room);
        let (main, cross) = (space.main(), space.cross());
        let [left, top, ..] = own.padding();
        let line = (size[cross] - space.edges[cross]).max(0.0);
        space.resolve_fractions(children, (size[0] - space.edges[0]).max(0.0));
        let mut along = [left, top][main];
        for child in Space::in_line(children) {
            let style = children.style(child);
            let [width, height, ..] = children.note(child);
            let mut size = [width, height];
            let is_stretched = space.stretches(own, style);
            if is_stretched {
                size[cross] = line.max(edges_of(style)[cross]);
            }
            let aside = match style.align_self().unwrap_or(own.align()) {
                Align::Center => (line - size[cross]) / 2.0,
                Align::End => line - size[cross],
                _ => 0.0,
            };
            let mut at = [along; 2];
            at[cross] = [left, top][cross] + aside;
            let is_grown = space.axis == Axis::Vertical
                && style.grow() > 0.0
                && matches!(room.height(), Extent::Exact(_));
            let is_given = is_grown
                || space.says(style, 1).is_some()
                || space.axis == Axis::Horizontal && is_stretched;
            let height = if is_given {
                Extent::Exact(size[1])
            } else {
                Extent::Free
            };
            let room = Room::new(Extent::Exact(size[0]), height);
            children.place_in(child, room, [at[0], at[1], size[0], size[1]]);
            along += size[main] + own.gaps()[main];
        }
        for child in children.all() {
            if children.style(child).is_absolute() {
                children.leave_out(child);
            }
        }
    }
}
