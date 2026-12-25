//! Where a slot looks different: all over it, or only near the edges that moved if it is a box that
//! has another size.

use aratu_render::{SlotChange, SlotStyle};
use aratu_scene::{QuadKind, QuadStyle, Rect};

use crate::raster::{painted_by_box, painted_by_texture};

// An edge between two pixels is in both.
const SLACK: f32 = 1.0;

pub(crate) type Parts = [Option<Rect>; 4];

fn painted(slot: Option<(Rect, SlotStyle)>) -> Option<Rect> {
    let (rect, style) = slot?;
    match style {
        SlotStyle::Quad(style) => painted_by_box(rect, &style),
        SlotStyle::Picture(_) | SlotStyle::Glyph(_) => painted_by_texture(rect),
    }
}

fn area(parts: &Parts) -> f32 {
    parts.iter().flatten().map(|part| part.w * part.h).sum()
}

pub(crate) fn changed_parts(change: SlotChange) -> Parts {
    let whole = [painted(change.was), painted(change.is), None, None];
    let edges = match (change.was, change.is) {
        (Some((from, SlotStyle::Quad(before))), Some((to, SlotStyle::Quad(style))))
            if before == style && whole[0].is_some() =>
        {
            near_moved_edges(from, to, &style)
        }
        _ => None,
    };
    let edges = edges.filter(|edges| area(edges) < area(&whole));
    edges.unwrap_or(whole)
}

// Past its corners and its border a box is the same all along, and so is a shadow past its blur.
fn near_moved_edges(from: Rect, to: Rect, style: &QuadStyle) -> Option<Parts> {
    let around = style.shadow_margin();
    let inside = match style.kind() {
        QuadKind::Gradient { .. } | QuadKind::Ramp { .. } | QuadKind::Image { .. } => return None,
        QuadKind::Box => style.radii().largest().max(style.border_width()),
        QuadKind::Shadow { .. } => style.radii().largest() + around,
        QuadKind::InnerShadow {
            blur,
            offset: [x, y],
            spread,
        } => style.radii().largest() + 1.5 * blur + x.abs().max(y.abs()) + spread.max(0.0),
    };
    let is_large = |rect: Rect| rect.w.min(rect.h) >= 2.0 * inside;
    if !(is_large(from) && is_large(to)) {
        return None;
    }
    let [around, inside] = [around, inside].map(|reach| reach + SLACK);
    let moved = |one: f32, other: f32, [before, after]: [f32; 2]| {
        let (start, end) = (one.min(other) - before, one.max(other) + after);
        (one != other).then_some((start, end - start))
    };
    let [first, last] = [[around, inside], [inside, around]];
    let left = from.x.min(to.x) - around;
    let right = (from.x + from.w).max(to.x + to.w) + around;
    let top = from.y.min(to.y) - around;
    let bottom = (from.y + from.h).max(to.y + to.h) + around;
    let rows = |(y, h): (f32, f32)| Rect::new(left, y, right - left, h);
    let columns = |(x, w): (f32, f32)| Rect::new(x, top, w, bottom - top);
    Some([
        moved(from.y, to.y, first).map(rows),
        moved(from.y + from.h, to.y + to.h, last).map(rows),
        moved(from.x, to.x, first).map(columns),
        moved(from.x + from.w, to.x + to.w, last).map(columns),
    ])
}

#[cfg(test)]
mod tests {
    use aratu_scene::Rgba;

    use super::*;

    const BOX: Rect = Rect::new(10.0, 10.0, 100.0, 80.0);

    fn parts(style: QuadStyle, to: Rect) -> Vec<Rect> {
        let slot = |rect| Some((rect, SlotStyle::Quad(style)));
        let change = SlotChange {
            was: slot(BOX),
            is: slot(to),
        };
        changed_parts(change).into_iter().flatten().collect()
    }

    #[test]
    fn a_box_that_grows_down_changes_at_its_foot() {
        let round = QuadStyle::fill(Rgba::BLACK).radius(8.0);
        let grown = Rect { h: 90.0, ..BOX };
        let foot = Rect::new(9.0, 90.0 - 9.0, 102.0, 10.0 + 9.0 + 1.0);
        assert_eq!(parts(round, grown), [foot]);
    }

    #[test]
    fn a_shadow_changes_as_far_as_it_is_blurred() {
        let shade = QuadStyle::shadow(Rgba::BLACK, 4.0).radius(8.0);
        let grown = Rect { w: 104.0, ..BOX };
        let side = Rect::new(110.0 - 15.0, 3.0, 4.0 + 15.0 + 7.0, 94.0);
        assert_eq!(parts(shade, grown), [side]);
    }

    #[test]
    fn what_depends_on_the_whole_size_changes_all_over() {
        let fading = QuadStyle::gradient(Rgba::BLACK, Rgba::WHITE, 0.0);
        let pill = QuadStyle::fill(Rgba::BLACK).radius(50.0);
        let grown = Rect { h: 90.0, ..BOX };
        for style in [fading, pill] {
            assert_eq!(parts(style, grown), [BOX, grown]);
        }
    }

    #[test]
    fn a_box_that_goes_far_is_drawn_where_it_was_and_where_it_is() {
        let plain = QuadStyle::fill(Rgba::BLACK);
        let near = parts(plain, BOX.at(12.0, 10.0));
        assert!(near.iter().all(|part| part.w <= 4.0), "{near:?}");
        let far = BOX.at(10.0, 500.0);
        assert_eq!(parts(plain, far), [BOX, far]);
    }
}
