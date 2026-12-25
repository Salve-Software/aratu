//! Rules for rows and columns, whose places are the ones of flexbox for all that they know of:
//! padding, gaps, alignment across, and children that grow. They place no absolute children.

use crate::{Align, Arrange, Axis, Children, Extent, Inside, Room, StyleRef};

pub(super) struct Line;

struct Space {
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
    Room {
        width,
        height,
        whole: [f32::NAN; 2],
    }
}

fn edges_of(style: StyleRef<'_>) -> [f32; 2] {
    let [left, top, right, bottom] = style.padding();
    [left + right, top + bottom]
}

impl Space {
    fn new(own: StyleRef<'_>, room: Room) -> Self {
        let edges = edges_of(own);
        let sides = [(room.width, edges[0]), (room.height, edges[1])];
        let inner = sides.map(|(side, edges)| match side {
            Extent::Exact(size) => Extent::Exact((size - edges).max(0.0)),
            Extent::AtMost(size) => Extent::AtMost((size - edges).max(0.0)),
            side => side,
        });
        Self {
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

    fn measure(
        &self,
        children: &mut Children<'_>,
        child: usize,
        main: Option<f32>,
        line: Extent,
    ) -> [f32; 2] {
        let (own, style) = (children.own_style(), children.style(child));
        let main = main.or_else(|| self.says(style, self.main()));
        let across = self.across(own, style, line);
        let room = room(self.axis, main.map_or(Extent::Free, Extent::Exact), across);
        let size = children.content_size(child, room);
        let least = edges_of(style);
        [size[0].max(least[0]), size[1].max(least[1])]
    }

    fn in_line(children: &Children<'_>) -> impl Iterator<Item = usize> + use<> {
        let is_apart: Vec<bool> = (0..children.len())
            .map(|child| children.style(child).is_absolute())
            .collect();
        (0..children.len()).filter(move |child| !is_apart[*child])
    }

    fn widest(&self, children: &mut Children<'_>, line: Extent) -> f32 {
        Self::in_line(children).fold(0.0, |widest, child| {
            widest.max(self.measure(children, child, None, line)[self.cross()])
        })
    }

    // Notes the size of each child, and returns the size of all.
    fn solve(&self, children: &mut Children<'_>) -> [f32; 2] {
        let (main, cross) = (self.main(), self.cross());
        let line = match self.inner[cross] {
            Extent::Exact(size) => Extent::Exact(size),
            other if self.axis == Axis::Vertical => Extent::Exact(self.widest(children, other)),
            _ => Extent::Free,
        };
        let count = Self::in_line(children).count();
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
    fn size(&self, room: Room, children: &mut Children<'_>) -> [f32; 2] {
        let space = Space::new(children.own_style(), room);
        let taken = space.solve(children);
        let sides = [room.width, room.height];
        std::array::from_fn(|axis| match sides[axis] {
            Extent::Exact(size) => size,
            _ => taken[axis] + space.edges[axis],
        })
    }

    fn wraps_content(&self) -> bool {
        true
    }

    fn is_same_if_given(&self, _: Axis, _: StyleRef<'_>, inside: Inside) -> bool {
        !inside.has_fractions
    }

    fn place(&self, room: Room, size: [f32; 2], children: &mut Children<'_>) {
        let own = children.own_style();
        let space = Space::new(own, room);
        let (main, cross) = (space.main(), space.cross());
        let [left, top, ..] = own.padding();
        let line = (size[cross] - space.edges[cross]).max(0.0);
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
                && matches!(room.height, Extent::Exact(_));
            let is_given = is_grown
                || space.says(style, 1).is_some()
                || space.axis == Axis::Horizontal && is_stretched;
            let room = Room {
                width: Extent::Exact(size[0]),
                height: if is_given {
                    Extent::Exact(size[1])
                } else {
                    Extent::Free
                },
                whole: [f32::NAN; 2],
            };
            children.place_in(child, room, [at[0], at[1], size[0], size[1]]);
            along += size[main] + own.gaps()[main];
        }
    }
}
