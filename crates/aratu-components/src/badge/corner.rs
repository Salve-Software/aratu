//! Where a badge goes on something: on the upper corner, or on the edge of a circle there. It ends
//! where a finger still hits what it is on, to be whole on a button at the edge of a window. It
//! grows less than the letters of the user, for it would cover what it is on.

use aratu_ui::arrange::{Arrange, Child, Children, Extent, Room, Size};
use aratu_ui::{text_scale, untrack};

const FINGER: f32 = 44.0;
const LARGEST: f32 = 1.3;
// From the corner of a square to the circle in it, as a part of the side.
const TO_CIRCLE: f32 = 0.1464;

#[derive(Debug)]
pub(super) struct OnCorner {
    pub(super) inside: f32,
}

pub(super) fn scale() -> f32 {
    let scale = text_scale();
    scale.min(LARGEST) / scale
}

// What has a size of its own keeps it in a wider room, and so does a text or an icon.
fn own_size(element: Child, room: Size, children: &mut Children<'_>) -> Size {
    let is_text = children.has_content(element);
    let has_own = children.style(element).has_size();
    let extent = |has_own: bool, side: f32| {
        if has_own || is_text {
            Extent::AtMost(side)
        } else {
            Extent::Exact(side)
        }
    };
    let width = extent(has_own[0], room.width);
    let height = extent(has_own[1], room.height);
    children.size(element, Room::new(width, height))
}

impl Arrange for OnCorner {
    fn size(&self, room: Room, children: &mut Children<'_>) -> Size {
        let element = children.first();
        element.map_or(Size::default(), |element| children.size(element, room))
    }

    fn place(&self, _: Room, size: Size, children: &mut Children<'_>) {
        let mut all = children.all().into_iter();
        let Some(element) = all.next() else { return };
        let under = own_size(element, size, children);
        children.place(element, [0.0, 0.0, under.width, under.height]);
        let Some(badge) = all.next() else { return };
        let own = children.size(badge, Room::FREE);
        let from_corner = |side: f32| side * TO_CIRCLE + self.inside;
        let end = f32::midpoint(under.width, under.width.max(FINGER));
        let last = end - own.width / 2.0 * untrack(scale);
        let middle = (under.width - from_corner(under.width)).min(last);
        let x = middle - own.width / 2.0;
        let y = from_corner(under.height) - own.height / 2.0;
        children.place(badge, [x, y, own.width, own.height]);
    }
}
