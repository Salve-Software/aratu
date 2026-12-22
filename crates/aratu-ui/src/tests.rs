//! What the crate promises, by subject.

mod access;
mod baking;
mod boxes;
mod field;
mod finger;
mod gesture;
mod glide;
mod handle;
mod icon;
mod image;
mod key;
mod layout;
mod list;
mod mark;
mod memory;
mod native;
mod net;
mod overlay;
mod page;
mod panes;
mod press;
mod random;
mod regions;
mod rich;
mod rows;
mod scroll;
mod selectable;
mod shift;
mod stack;
mod sticky;
mod stretch;
mod surroundings;
mod taps;
mod task;
mod text;
mod transform;
mod transition;
mod trim;

use aratu_scene::{QuadStyle, Rect, Scene};

use crate::Rgba;

const RED: Rgba = Rgba::rgb(255, 0, 0);
const GREEN: Rgba = Rgba::rgb(0, 255, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);

fn quad_at(scene: &Scene, x: f32, y: f32) -> (Rect, QuadStyle) {
    let hit = scene.hit_test(x, y).expect("a quad under the point");
    let layer = &scene[hit.layer];
    (
        layer.quads.rect(hit.quad).unwrap(),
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
