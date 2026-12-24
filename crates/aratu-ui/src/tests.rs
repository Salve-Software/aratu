mod access;
mod app_overlay;
mod baking;
mod box_stretch;
mod boxes;
mod canvas;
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
mod text;
mod touches;
mod transform;
mod transition;
mod trim;
mod websocket;

use aratu_scene::{Atlas, Layer, QuadKind, QuadStyle, Rect, Scene};

use crate::Rgba;

const RED: Rgba = Rgba::rgb(255, 0, 0);
const GREEN: Rgba = Rgba::rgb(0, 255, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);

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
    let mut marks = marks(scene);
    marks.extend(topmost(&marks));
    marks.sort_unstable();
    marks
}

fn marks(scene: &Scene) -> Vec<[i64; 11]> {
    let mut marks = Vec::new();
    for id in scene.order() {
        let layer = &scene[*id];
        let place = layer.placement();
        let mut mark = |rect: Rect, kind: i64, style: [f32; 4]| {
            if rect.w <= 0.0 || rect.h <= 0.0 || place.opacity <= 0.0 {
                return;
            }
            let [x, y] = place.offset;
            let there = place.transform.bounds(rect.at(rect.x + x, rect.y + y));
            let clip = place.clip.unwrap_or(Rect::new(-1e6, -1e6, 2e6, 2e6));
            let across = there.x < clip.x + clip.w && clip.x < there.x + there.w;
            let down = there.y < clip.y + clip.h && clip.y < there.y + there.h;
            if !(across && down && clip.w > 0.0 && clip.h > 0.0) {
                return;
            }
            let round = |value: f32| (f64::from(value) * 32.0).round() as i64;
            let [a, b, c, d] = style.map(round);
            let [x, y, w, h] = [there.x, there.y, there.w, there.h].map(round);
            let cut = [clip.x, clip.y, clip.w, clip.h].map(round);
            let cut = cut.iter().fold(0_i64, |sum, side| {
                sum.wrapping_mul(1_000_003).wrapping_add(*side)
            });
            marks.push([kind, x, y, w, h, a, b, c, d, round(place.opacity), cut]);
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
        for (rect, style) in layer.glyphs.rects().iter().zip(layer.glyphs.styles()) {
            let color = u32::from_le_bytes(style.color.0) as f32;
            let ink = ink(&scene.atlas, style.atlas) as f32;
            mark(*rect, 1, [color, ink, 0.0, 0.0]);
        }
        if let Some(view) = layer.native_view() {
            mark(view.rect, 2, [view.style.corner_radius(), 0.0, 0.0, 0.0]);
        }
    }
    marks
}

fn topmost(marks: &[[i64; 11]]) -> Vec<[i64; 11]> {
    let at = |[x, y]: [i64; 2]| {
        let is_on_top = |mark: &&[i64; 11]| {
            let [kind, left, top, w, h, fill, ..] = **mark;
            let holds = (left..left + w).contains(&x) && (top..top + h).contains(&y);
            holds && (kind != 0 || fill != 0)
        };
        let [kind, _, _, _, _, fill, look, corners, ..] = *marks.iter().rfind(is_on_top)?;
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
