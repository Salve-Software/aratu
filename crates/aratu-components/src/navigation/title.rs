//! Where the title of a bar goes: in the middle, or as near to it as what is at its sides lets it.
//! It is the first child, as it is read first.

use aratu_ui::arrange::{Arrange, Child, Children, Extent, Room, Size};

const GAP: f32 = 8.0;
// An icon of 24 points in a button of 44 is 14 points from the edge this way.
const EDGE: f32 = 4.0;

#[derive(Debug)]
pub(super) struct BarParts {
    pub(super) has_back: bool,
}

impl BarParts {
    fn place_in_line(
        parts: impl Iterator<Item = Child>,
        mut x: f32,
        height: f32,
        children: &mut Children<'_>,
    ) -> f32 {
        for part in parts {
            let size = children.size(part, Room::FREE);
            let y = (height - size.height) / 2.0;
            children.place(part, [x, y, size.width, size.height]);
            x += size.width;
        }
        x
    }
}

impl Arrange for BarParts {
    fn size(&self, room: Room, _: &mut Children<'_>) -> Size {
        let given = |extent| match extent {
            Extent::Exact(size) | Extent::AtMost(size) => size,
            Extent::Least | Extent::Free => 0.0,
        };
        Size::new(given(room.width()), given(room.height()))
    }

    fn place(&self, _: Room, size: Size, children: &mut Children<'_>) {
        let mut parts = children.all().into_iter();
        let Some(title) = parts.next() else { return };
        let sides: Vec<Child> = parts.collect();
        let (back, actions) = sides.split_at(usize::from(self.has_back));
        let left = Self::place_in_line(back.iter().copied(), EDGE, size.height, children);
        let widths = actions
            .iter()
            .map(|action| children.size(*action, Room::FREE).width);
        let right = size.width - EDGE - widths.sum::<f32>();
        Self::place_in_line(actions.iter().copied(), right, size.height, children);

        let (from, to) = (left + GAP, (right - GAP).max(left + GAP));
        let whole = children.size(title, Room::FREE).width.min(to - from);
        let height = children.size(title, Room::of_width(whole)).height;
        let x = ((size.width - whole) / 2.0).clamp(from, to - whole);
        children.place(title, [x, (size.height - height) / 2.0, whole, height]);
    }
}
