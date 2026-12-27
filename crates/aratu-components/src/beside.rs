//! Something with something else beside it, or below it where that has no room. It has the whole
//! line while it is alone.
//!
//! It is asked for its width alone until that is given, as rows and columns do: the height of a text
//! takes breaking it into lines.

use aratu_ui::Align;
use aratu_ui::arrange::{Arrange, Axis, Child, Children, Extent, Inside, Room, Size, StyleRef};

const MOST_OF_A_LINE: f32 = 0.5;

#[derive(Debug)]
pub(crate) struct Beside {
    pub(crate) gap: f32,
    pub(crate) gap_below: f32,
    pub(crate) align_below: Align,
}

struct Pair {
    size: Size,
    first: [f32; 4],
    second: [f32; 4],
}

fn width_of(child: Child, room: Extent, children: &mut Children<'_>) -> f32 {
    children.content_width(child, Room::new(room, Extent::Free))
}

impl Beside {
    fn width(&self, room: Extent, children: &mut Children<'_>) -> f32 {
        let Some(first) = children.first() else {
            return 0.0;
        };
        let second = children.after(first);
        let Some(second) = second.filter(|_| room != Extent::Least) else {
            return width_of(first, room, children);
        };
        let own = width_of(first, Extent::Free, children);
        let line = own + self.gap + children.size(second, Room::FREE).width;
        match room {
            Extent::AtMost(width) if width < line => {
                width.max(width_of(first, Extent::Least, children))
            }
            _ => line,
        }
    }

    fn lay_out(
        &self,
        first: Child,
        [whole, height]: [f32; 2],
        children: &mut Children<'_>,
    ) -> Pair {
        let Some(second) = children.after(first) else {
            let tall = children.size(first, Room::of_width(whole)).height;
            let height = height.max(tall);
            return Pair {
                size: Size::new(whole, height),
                first: [0.0, (height - tall) / 2.0, whole, tall],
                second: [0.0; 4],
            };
        };
        let other = children.size(second, Room::FREE);
        let left = whole - self.gap - other.width;
        let fits = width_of(first, Extent::Free, children) <= left;
        let is_short = other.width <= whole * MOST_OF_A_LINE;
        if !(fits || is_short && width_of(first, Extent::Least, children) <= left) {
            return self.stack([first, second], other.width, [whole, height], children);
        }
        let tall = children.size(first, Room::of_width(left)).height;
        let height = height.max(tall).max(other.height);
        let middle = |tall: f32| (height - tall) / 2.0;
        let x = left + self.gap;
        Pair {
            size: Size::new(whole, height),
            first: [0.0, middle(tall), left, tall],
            second: [x, middle(other.height), other.width, other.height],
        }
    }

    fn stack(
        &self,
        [first, second]: [Child; 2],
        wanted: f32,
        [whole, height]: [f32; 2],
        children: &mut Children<'_>,
    ) -> Pair {
        let wide = wanted.min(whole);
        let [tall, below] = [(first, whole), (second, wide)]
            .map(|(child, width)| children.size(child, Room::of_width(width)).height);
        let both = tall + self.gap_below + below;
        let height = height.max(both);
        let top = (height - both) / 2.0;
        let x = if self.align_below == Align::End {
            whole - wide
        } else {
            0.0
        };
        Pair {
            size: Size::new(whole, height),
            first: [0.0, top, whole, tall],
            second: [x, top + tall + self.gap_below, wide, below],
        }
    }

    fn put(&self, within: [f32; 2], children: &mut Children<'_>) -> Size {
        let Some(first) = children.first() else {
            return within.into();
        };
        let pair = self.lay_out(first, within, children);
        children.place(first, pair.first);
        if let Some(second) = children.after(first) {
            children.place(second, pair.second);
        }
        pair.size
    }
}

impl Arrange for Beside {
    fn size(&self, room: Room, children: &mut Children<'_>) -> Size {
        match (room.width(), children.first()) {
            (Extent::Exact(width), Some(first)) => self.lay_out(first, [width, 0.0], children).size,
            (width, _) => Size::new(self.width(width, children), 0.0),
        }
    }

    fn is_same_if_given(&self, axis: Axis, _: StyleRef<'_>, inside: Inside) -> bool {
        axis == Axis::Vertical && !inside.has_fractions
    }

    fn is_as_wide_at_any_height(&self, _: StyleRef<'_>) -> bool {
        true
    }

    fn place(&self, _: Room, size: Size, children: &mut Children<'_>) {
        self.put(size.into(), children);
    }

    fn lay_out(&self, room: Room, children: &mut Children<'_>) -> Size {
        let height = match room.height() {
            Extent::Exact(height) => height,
            _ => 0.0,
        };
        match room.width() {
            Extent::Exact(width) => self.put([width, height], children),
            _ => self.size(room, children),
        }
    }
}
