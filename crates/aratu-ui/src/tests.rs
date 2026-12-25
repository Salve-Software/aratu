mod access;
mod app_overlay;
mod arrange;
mod baking;
mod box_stretch;
mod boxes;
mod canvas;
mod caught;
mod content_insets;
mod drafts;
mod dynamic;
mod edge_watch;
mod empty_parts;
mod end;
mod environment;
mod field;
mod finger;
mod focus_ring;
mod gesture;
mod glide;
mod handle;
mod icon;
mod image;
mod inner_drags;
mod key;
mod keyboard;
mod layout;
mod layout_animation;
mod list;
mod look_ahead;
mod margins;
mod material;
mod measured;
mod memory;
mod native;
mod net;
mod nodes;
mod overlay;
mod page;
mod paint_order;
mod pane_order;
mod panes;
mod press;
mod pull;
mod random;
mod reload;
mod reorder;
mod rich;
mod rows;
mod scroll;
mod selectable;
mod shared_elements;
mod stack;
mod sticky;
mod taps;
mod task;
mod templates;
mod text;
mod text_rows;
mod tint;
mod touch_listeners;
mod touches;
mod transform;
mod transition;
mod trim;
mod websocket;

use aratu_scene::{Atlas, Clip, Corners, Layer, QuadKind, QuadStyle, Rect, RoundCorner, Scene};

use crate::Rgba;

const RED: Rgba = Rgba::rgb(255, 0, 0);
const GREEN: Rgba = Rgba::rgb(0, 255, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);

fn seeds(count: u32) -> std::ops::Range<u32> {
    let asked = |name: &str| std::env::var(name).ok().and_then(|text| text.parse().ok());
    let first = asked("FIRST_SEED").unwrap_or(0);
    first..first + asked("SEEDS").unwrap_or(count)
}

fn in_window(layer: &Layer, rect: Rect) -> Rect {
    let [x, y] = layer.offset();
    rect.at(rect.x + x, rect.y + y)
}

fn quad_at(scene: &Scene, x: f32, y: f32) -> (Rect, QuadStyle) {
    let hit = scene.hit_test(x, y).expect("a quad under the point");
    let layer = &scene[hit.layer];
    (
        in_window(layer, layer.quads.rect(hit.quad).unwrap()),
        layer.quads.style(hit.quad).unwrap(),
    )
}

fn settle(scene: &mut Scene) {
    for layer in scene.layers_mut() {
        layer.quads.flush_rects(|_, _| {});
        layer.quads.flush_styles(|_, _| {});
        layer.take_offset_change();
        layer.take_clip_change();
    }
    scene.take_reorder();
}

fn shown(scene: &Scene) -> Vec<[i64; 11]> {
    let (mut marks, parts) = marks(scene, false);
    marks.extend(topmost(&marks, &parts));
    marks.sort_unstable();
    marks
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

// Without what scrolls and is turned: its clip is the box around it, and what is out of sight of the
// element but not of that box may be drawn or not. A picture of a canvas may be larger than its ink.
// The window is no clip, for what is out of it may be drawn or not too.
fn marks(scene: &Scene, has_pictures: bool) -> (Vec<[i64; 11]>, Vec<[i64; 4]>) {
    let (mut marks, mut parts) = (Vec::new(), Vec::new());
    let (width, height, _) = crate::host::testing::view();
    let window = Rect::new(0.0, 0.0, width, height);
    let is_cut = |clip: &Clip| clip.is_round() || clip.rect.union(window) != clip.rect;
    for id in scene.order() {
        let layer = &scene[*id];
        let place = layer.placement();
        let own_clip = place.clip.filter(is_cut);
        let own_clip = own_clip.map(|clip| clip.within(&Clip::from(window)));
        let is_cut_loosely = own_clip.is_some() && place.transform.matrix[1] != 0.0;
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
            let round = |value: f32| (f64::from(value) * 32.0).round() as i64;
            let [a, b, c, d] = style.map(round);
            let [x, y, w, h] = [there.x, there.y, there.w, there.h].map(round);
            let round_corners = whole.round_corners().filter(|it| is_round_in(window, it));
            let sides = round_corners.flat_map(|it| [f32::from(it.corner.bits()), it.radius]);
            let sides = [clip.x, clip.y, clip.w, clip.h].into_iter().chain(sides);
            let cut = sides.fold(0_i64, |sum, side| {
                sum.wrapping_mul(1_000_003).wrapping_add(round(side))
            });
            marks.push([kind, x, y, w, h, a, b, c, d, round(place.opacity), cut]);
            parts.push([part.x, part.y, part.w, part.h].map(round));
        };
        for (rect, style) in layer.quads.rects().iter().zip(layer.quads.styles()) {
            let color = u32::from_le_bytes(style.fill.0) as f32;
            let other = u32::from_le_bytes(style.border_color.0) as f32;
            let round = style.corner_radius() + f32::from(style.rounded().bits()) / 32.0;
            let extent = match style.kind() {
                QuadKind::Box => style.border_width(),
                QuadKind::Gradient { radians } => 1_000.0 + radians,
                QuadKind::Shadow { blur } => 2_000.0 + blur,
            };
            mark(*rect, 0, [color, other, round, extent]);
        }
        let pictures = layer.pictures.rects().iter().zip(layer.pictures.styles());
        for (rect, style) in pictures.filter(|_| has_pictures) {
            mark(*rect, 3, [style.corner_radius(), 0.0, 0.0, 0.0]);
        }
        for (rect, style) in layer.glyphs.rects().iter().zip(layer.glyphs.styles()) {
            let color = u32::from_le_bytes(style.color.0) as f32;
            let ink = ink(&scene.atlas, style.atlas) as f32;
            mark(*rect, 1, [color, ink, 0.0, 0.0]);
        }
        if let Some(view) = layer.native_view() {
            mark(view.rect, 2, [view.style.corner_radius(), 0.0, 0.0, 0.0]);
        }
    }
    (marks, parts)
}

fn topmost(marks: &[[i64; 11]], parts: &[[i64; 4]]) -> Vec<[i64; 11]> {
    let at = |[x, y]: [i64; 2]| {
        let is_on_top = |(mark, part): &(&[i64; 11], &[i64; 4])| {
            let ([kind, .., fill, _, _, _, _, _], [left, top, w, h]) = (**mark, **part);
            let holds = (left..left + w).contains(&x) && (top..top + h).contains(&y);
            holds && (kind != 0 || fill != 0)
        };
        let (mark, _) = marks.iter().zip(parts).rfind(is_on_top)?;
        let [kind, _, _, _, _, fill, look, corners, ..] = *mark;
        let is_letter = kind == 1;
        let look = if is_letter { 0 } else { look };
        Some([100 + kind, x, y, fill, look, corners, 0, 0, 0, 0, 0])
    };
    let down = (0..40).map(|row| 340 * row + 100);
    let points = down.flat_map(|y| (0..26).map(move |column| [320 * column + 100, y]));
    points.filter_map(at).collect()
}

fn ink(atlas: &Atlas, region: [u16; 4]) -> u16 {
    let texels = atlas.texels().rows(region.into()).flatten();
    texels.fold(0, |sum: u16, texel| {
        sum.rotate_left(3).wrapping_add(u16::from(*texel))
    })
}
