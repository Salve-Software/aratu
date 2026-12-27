//! What a scene shows, as numbers that are the same for two that look alike.

use aratu_scene::{
    Atlas, Clip, Corners, Gradient, Image, LayerId, QuadKind, Radii, Rect, Rgba, RoundCorner, Scene,
};

use crate::host::testing;

const FAINTEST_SHADOW: u8 = 1;
const FAINTEST_PICTURE: u8 = 100;
const LEAST_PART: f32 = 0.05;

pub(super) type Look = [i64; 11];

#[derive(Debug, PartialEq)]
pub(super) struct Mark {
    pub(super) look: Look,
    pub(super) part: [i64; 4],
    innermost_shape: i64,
}

pub(super) fn shown(scene: &Scene) -> Vec<Look> {
    let marks = marks(scene, false);
    let on_top = topmost(&marks);
    let mut looks: Vec<_> = marks.into_iter().map(|mark| mark.look).collect();
    looks.extend(on_top);
    looks.sort_unstable();
    looks
}

pub(super) fn left_over<T: Clone + PartialEq>(one: &[T], other: &[T]) -> Vec<T> {
    left_over_by(one, other, PartialEq::eq)
}

fn left_over_by<T: Clone>(one: &[T], other: &[T], is_same: impl Fn(&T, &T) -> bool) -> Vec<T> {
    let mut others = other.to_vec();
    let is_left = |it: &&T| {
        let at = others.iter().position(|other| is_same(other, it));
        at.map(|at| others.swap_remove(at)).is_none()
    };
    one.iter().filter(is_left).take(4).cloned().collect()
}

pub(super) fn looks_left_over(one: &[Look], other: &[Look]) -> Vec<Look> {
    left_over_by(one, other, |one, other| {
        let mut parts = one.iter().zip(other).zip(0..);
        parts.all(|((one, other), at)| {
            let is_place = (1..=4).contains(&at);
            one == other || is_place && (one - other).abs() <= 1
        })
    })
}

fn round(value: f32) -> i64 {
    (f64::from(value) * 32.0).round() as i64
}

fn folded(sum: i64, side: i64) -> i64 {
    sum.wrapping_mul(1_000_003).wrapping_add(side)
}

fn told(radii: Radii) -> f32 {
    let [top_left, top_right, bottom_left, bottom_right] = radii.to_array();
    top_left + 3.0 * top_right + 5.0 * bottom_left + 7.0 * bottom_right
}

fn part_with_ink(image: &Image, faintest: u8, rect: Rect) -> Rect {
    let ([wide, tall], pixels) = ([image.width(), image.height()], image.pixels());
    let texels = pixels.chunks_exact(4).zip(0..);
    let places = texels.filter(|(texel, _)| texel[3] > faintest);
    let places = places.map(|(_, at): (_, u32)| [at % wide, at / wide]);
    let ends = places.fold([[u32::MAX; 2], [0; 2]], |[from, to], [x, y]| {
        [
            [from[0].min(x), from[1].min(y)],
            [to[0].max(x + 1), to[1].max(y + 1)],
        ]
    });
    let [[left, top], [right, bottom]] = ends;
    if left >= right {
        return Rect::default();
    }
    let part = [rect.w / wide as f32, rect.h / tall as f32];
    Rect::new(
        rect.x + left as f32 * part[0],
        rect.y + top as f32 * part[1],
        (right - left) as f32 * part[0],
        (bottom - top) as f32 * part[1],
    )
}

fn middle_of(image: &Image, [x, y, w, h]: [u16; 4]) -> [f32; 2] {
    let [x, y] = [x + w / 2, y + h / 2].map(usize::from);
    let texel = (y * image.width() as usize + x) * 4;
    let size = image.width() * 10_000 + image.height();
    [f32::from(image.pixels()[texel]), size as f32]
}

fn told_apart_from_its_number(gradient: &Gradient, size: [f32; 2]) -> (f32, f32) {
    let numbers = |(place, color): (f32, Rgba)| [place, u32::from_le_bytes(color.0) as f32];
    let colors = gradient.stops().flat_map(numbers).map(round);
    let along = gradient.along(size);
    let line = 3_000.0 + 3.0 * along.corner + 5.0 * along.across + 7.0 * along.down;
    ((colors.fold(0, folded) % 1_000_003) as f32, line)
}

// A corner that the window cuts too, along with two boxes, is that of any of the two.
fn is_round_in(window: Rect, round: &RoundCorner) -> bool {
    let RoundCorner {
        corner,
        center: [x, y],
        radius,
    } = *round;
    let end = |side: f32, is_after: bool| {
        if is_after {
            side + radius
        } else {
            side - radius
        }
    };
    let x = end(x, Corners::RIGHT.contains(corner));
    let y = end(y, Corners::BOTTOM.contains(corner));
    let is_within = |at: f32, end: f32| (-0.1..=end + 0.1).contains(&at);
    is_within(x, window.w) && is_within(y, window.h)
}

fn masks_around(scene: &Scene, layer: LayerId, window: Rect) -> [i64; 2] {
    let (masking, mut part) = (scene.masking(layer), None);
    let (mut masks, mut innermost_shape) = (0, 0);
    while let Some(next) = masking.next_inside(part, |base| scene.masking(base)) {
        let clip = scene[next.base].clip().map(|clip| clip.rect);
        let seen = clip.and_then(|clip| clip.intersection(window));
        let Rect { x, y, w, h } = seen.unwrap_or_default();
        masks = [x, y, w, h].map(round).into_iter().fold(masks, folded);
        masks = folded(masks, 1 + i64::from(next.is_shape));
        if next.is_shape {
            innermost_shape = masks;
        }
        part = Some(next);
    }
    [masks, innermost_shape]
}

pub(super) fn torn_mask(scene: &Scene) -> Option<LayerId> {
    let (mut open, mut closed) = (Vec::new(), Vec::new());
    for layer in scene.order() {
        let (masking, mut part, mut around) = (scene.masking(*layer), None, Vec::new());
        while let Some(next) = masking.next_inside(part, |base| scene.masking(base)) {
            around.push(next.base);
            part = Some(next);
        }
        let is_torn = |base: &&LayerId| closed.contains(*base) || !scene.order().contains(base);
        if let Some(torn) = around.iter().find(is_torn) {
            return Some(*torn);
        }
        closed.extend(open.into_iter().filter(|base| !around.contains(base)));
        open = around;
    }
    None
}

// Without what is in something that scrolls and is turned: its clip is the box around that, and what is
// out of sight of the element but not of that box may be drawn or not. A picture of a canvas may be
// larger than its ink. The window is no clip, for what is out of it may be drawn or not too.
pub(super) fn marks(scene: &Scene, has_pictures: bool) -> Vec<Mark> {
    let mut marks = Vec::new();
    let (width, height, _) = testing::view();
    let window = Rect::new(0.0, 0.0, width, height);
    let is_cut = |clip: &Clip| clip.is_round() || clip.rect.union(window) != clip.rect;
    for id in scene.order() {
        let layer = &scene[*id];
        let place = layer.placement();
        let own_clip = place.clip.filter(is_cut);
        let own_clip = own_clip.map(|clip| clip.within(&Clip::from(window)));
        let is_cut_loosely = own_clip.is_some() && testing::is_turned(*id);
        let [masks, innermost_shape] = masks_around(scene, *id, window);
        let mut mark = |rect: Rect, kind: i64, style: [f32; 4]| {
            if rect.w <= 0.0 || rect.h <= 0.0 || place.opacity <= 0.0 {
                return;
            }
            let [x, y] = place.offset;
            let own = rect.at(rect.x + x, rect.y + y);
            let there = place.transform.bounds(own);
            let nowhere_cut = Clip::from(Rect::new(-1e6, -1e6, 2e6, 2e6));
            let whole = own_clip.unwrap_or(nowhere_cut);
            let clip = whole.rect;
            let in_sight = place.transform.bounds_before(clip);
            let is_seen = in_sight.is_some_and(|sight| sight.intersection(own).is_some());
            let part = (window.intersection(there)).and_then(|there| there.intersection(clip));
            let Some(part) = part.filter(|_| is_seen && !is_cut_loosely) else {
                return;
            };
            if part.w.min(part.h) < LEAST_PART {
                return;
            }
            let [a, b, c, d] = style.map(round);
            let [x, y, w, h] = [there.x, there.y, there.w, there.h].map(round);
            let round_corners = whole.round_corners().filter(|it| is_round_in(window, it));
            let sides = round_corners.flat_map(|it| [f32::from(it.corner.bits()), it.radius]);
            let sides = [clip.x, clip.y, clip.w, clip.h].into_iter().chain(sides);
            let cut = sides.map(round).fold(masks, folded);
            marks.push(Mark {
                look: [kind, x, y, w, h, a, b, c, d, round(place.opacity), cut],
                part: [part.x, part.y, part.w, part.h].map(round),
                innermost_shape,
            });
        };
        let view = layer.native_view();
        for ((rect, style), slot) in layer
            .quads
            .rects()
            .iter()
            .zip(layer.quads.styles())
            .zip(0..)
        {
            if let Some(view) = view.as_ref().filter(|view| view.slot == slot) {
                mark(view.rect, 2, [told(view.style.radii()), 0.0, 0.0, 0.0]);
            }
            let color = u32::from_le_bytes(style.fill.0) as f32;
            let other = u32::from_le_bytes(style.border_color.0) as f32;
            let (other, extent) = match style.kind() {
                QuadKind::Box => (other, style.border_width()),
                QuadKind::Gradient { radians } => (other, 1_000.0 + radians),
                QuadKind::Shadow { blur } | QuadKind::InnerShadow { blur, .. } => {
                    (other, 2_000.0 + blur)
                }
                QuadKind::Image { .. } => (0.0, 3_000.0),
                QuadKind::Ramp { number } => {
                    let gradient = scene.ramps.get(number).expect("one that is shown");
                    told_apart_from_its_number(gradient, [rect.w, rect.h])
                }
            };
            let shade = match style.kind() {
                QuadKind::Image { slot } => scene.images.slot(slot.into()),
                _ => None,
            };
            let rect = shade.map_or(*rect, |(_, it)| part_with_ink(it, FAINTEST_SHADOW, *rect));
            mark(rect, 0, [color, other, told(style.radii()), extent]);
        }
        let pictures = layer.pictures.rects().iter().zip(layer.pictures.styles());
        for (rect, style) in pictures.filter(|(rect, _)| has_pictures && rect.w > 0.0) {
            let (_, image) = scene.images.slot(style.image()).expect("its image");
            let is_whole = style.source == [0, 0, image.width() as u16, image.height() as u16];
            let rect = if is_whole {
                part_with_ink(image, FAINTEST_PICTURE, *rect)
            } else {
                *rect
            };
            let [middle, size] = middle_of(image, style.source);
            mark(rect, 3, [told(style.radii()), middle, size, 0.0]);
        }
        for (rect, style) in layer.glyphs.rects().iter().zip(layer.glyphs.styles()) {
            let color = u32::from_le_bytes(style.color.0) as f32;
            let ink = ink(&scene.atlas, style.atlas) as f32;
            mark(*rect, 1, [color, ink, 0.0, 0.0]);
        }
    }
    marks
}

pub(super) fn topmost(marks: &[Mark]) -> Vec<Look> {
    let mut shapes: Vec<_> = marks.iter().map(|mark| mark.innermost_shape).collect();
    shapes.sort_unstable();
    shapes.dedup();
    let at = |[x, y]: [i64; 2], shape: i64| {
        let is_on_top = |mark: &&Mark| {
            let ([kind, .., fill, _, _, _, _, _], [left, top, w, h]) = (mark.look, mark.part);
            let holds = (left..left + w).contains(&x) && (top..top + h).contains(&y);
            mark.innermost_shape == shape && holds && (kind != 0 || fill != 0)
        };
        let [kind, _, _, _, _, fill, look, corners, ..] = marks.iter().rfind(is_on_top)?.look;
        let is_letter = kind == 1;
        let look = if is_letter { 0 } else { look };
        Some([100 + kind, x, y, fill, look, corners, shape, 0, 0, 0, 0])
    };
    let down = (0..40).map(|row| 340 * row + 100);
    let points = down.flat_map(|y| (0..26).map(move |column| [320 * column + 100, y]));
    let points = points.flat_map(|point| shapes.iter().map(move |shape| (point, *shape)));
    points
        .filter_map(|(point, shape)| at(point, shape))
        .collect()
}

fn ink(atlas: &Atlas, region: [u16; 4]) -> u16 {
    let texels = atlas.texels().rows(region.into()).flatten();
    texels.fold(0, |sum: u16, texel| {
        sum.rotate_left(3).wrapping_add(u16::from(*texel))
    })
}
