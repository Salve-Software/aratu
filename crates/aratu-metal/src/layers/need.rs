//! How many nodes a scene needs for what is around the screen.

use aratu_scene::{Layer, Rect, Scene};

use super::nodes::is_empty;
use super::sight::{Screen, holds, overlap};

const GLYPHS_PER_NODE: usize = 8;
// On each side of what is in sight.
const SCREENS_AROUND: f32 = 1.0;

#[derive(Default)]
pub(crate) struct NodeNeed {
    boxes: Vec<BoxCount>,
}

#[derive(Clone, Copy, Default)]
struct BoxCount {
    around: Option<Rect>,
    count: usize,
}

impl NodeNeed {
    // All the nodes of a scene with no more than `few`, and those around the screen of a larger one.
    pub(crate) fn count(&mut self, scene: &Scene, screen: &Screen, few: usize) -> usize {
        let layers = scene.layers();
        let all = layers
            .iter()
            .map(|layer| layer.quads.slots() + others(layer));
        let all = all.sum();
        if all <= few {
            return all;
        }
        self.boxes.resize(layers.len(), BoxCount::default());
        let counts = self.boxes.iter_mut().zip(layers);
        counts
            .map(|(boxes, layer)| boxes.update(layer, screen) + others(layer))
            .sum()
    }
}

impl BoxCount {
    fn update(&mut self, layer: &Layer, screen: &Screen) -> usize {
        let Some(sight) = screen
            .part_of(layer, 0.0)
            .filter(|_| !layer.quads.is_empty())
        else {
            *self = Self::default();
            return 0;
        };
        let is_known = self.around.is_some_and(|around| holds(around, sight));
        if !is_known || layer.quads.is_dirty() {
            self.around = screen.part_of(layer, SCREENS_AROUND);
            let around = self.around.unwrap_or(sight);
            let boxes = layer.quads.rects().iter();
            let near = boxes.filter(|rect| !is_empty(**rect) && overlap(**rect, around));
            self.count = near.count();
        }
        self.count
    }
}

fn others(layer: &Layer) -> usize {
    layer.pictures.slots() + layer.glyphs.slots().div_ceil(GLYPHS_PER_NODE)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use aratu_scene::{GlyphStyle, LayerId, QuadStyle, Rgba};

    use super::*;

    const FEW: usize = 100;

    fn screen() -> Screen {
        Screen {
            rect: Rect::new(0.0, 0.0, 100.0, 200.0),
            now: Instant::now(),
        }
    }

    fn page(rows: u16) -> (Scene, LayerId) {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        for row in 0..rows {
            let rect = Rect::new(0.0, 10.0 * f32::from(row), 100.0, 9.0);
            let style = QuadStyle::fill(Rgba::BLACK);
            scene[layer].quads.insert(rect, style);
        }
        (scene, layer)
    }

    #[test]
    fn a_small_scene_needs_all_its_nodes() {
        let (mut scene, layer) = page(FEW as u16 - 10);
        let glyph = GlyphStyle::new(0, 0, 8, 8, Rgba::BLACK);
        for _ in 0..80 {
            let rect = Rect::new(0.0, 0.0, 8.0, 8.0);
            scene[layer].glyphs.insert(rect, glyph);
        }
        let mut need = NodeNeed::default();
        assert_eq!(need.count(&scene, &screen(), FEW), 90 + 10);
    }

    #[test]
    fn a_long_page_needs_what_is_a_screen_away() {
        let (mut scene, layer) = page(10_000);
        let mut need = NodeNeed::default();
        assert_eq!(need.count(&scene, &screen(), FEW), 40, "none above it");
        scene[layer].forget_changes();
        for (down, count) in [(150.0, 40), (500.0, 60), (99_900.0, 30)] {
            scene[layer].set_offset([0.0, -down]);
            assert_eq!(need.count(&scene, &screen(), FEW), count, "{down} down");
        }

        for _ in 0..500 {
            let rect = Rect::new(0.0, 99_950.0, 1.0, 1.0);
            let style = QuadStyle::fill(Rgba::BLACK);
            scene[layer].quads.insert(rect, style);
        }
        let dense = "where there are many, it needs them";
        assert_eq!(need.count(&scene, &screen(), FEW), 530, "{dense}");
        scene.remove_layer(layer);
        assert_eq!(need.count(&scene, &screen(), 0), 0);
    }
}
