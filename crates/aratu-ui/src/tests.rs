mod access;
mod another_item;
mod app_overlay;
mod arrange;
mod baking;
mod bars;
mod board;
mod bold_text;
mod both_ways;
mod box_stretch;
mod boxes;
mod canvas;
mod caught;
mod content_insets;
mod disabled;
mod drafts;
mod drawn_beside;
mod dynamic;
mod edge_watch;
mod edges;
mod empty_parts;
mod end;
mod environment;
mod field;
mod finger;
mod focus_ring;
mod frame_time;
mod gesture;
mod glide;
mod grid;
mod handle;
mod headers;
mod held;
mod hit_test;
mod horizontal_list;
mod icon;
mod image;
mod ink;
mod inner_drags;
mod inspector;
mod items;
mod kept_text;
mod key;
mod keyboard;
mod layout;
mod layout_animation;
mod less_motion;
mod list;
mod look_ahead;
mod margins;
mod marks;
mod mask;
mod material;
mod measured;
mod measured_rows;
mod memory;
mod mirrored;
mod native;
mod net;
mod network;
mod nodes;
mod opens_at;
mod overlay;
mod page;
mod paint_order;
mod pane_order;
mod panes;
mod placed;
mod preferences;
mod press;
mod pull;
mod random;
mod rearranged;
mod reload;
mod reorder;
mod rest;
mod resumable;
mod rich;
mod row_anchor;
mod rows;
mod rows_in_columns;
mod screen;
mod scroll;
mod scroll_to;
mod selectable;
mod shared_elements;
mod sight;
mod stack;
mod sticky;
mod stops;
mod taller;
mod tape;
mod taps;
mod task;
mod templates;
mod test_server;
mod text;
mod text_rows;
mod tint;
mod touch_listeners;
mod touches;
mod transform;
mod transition;
mod trim;
mod upload;
mod walk;
mod websocket;
mod whole;
mod words;
mod work;
mod written;

use aratu_scene::{Layer, QuadStyle, Rect, Scene};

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
