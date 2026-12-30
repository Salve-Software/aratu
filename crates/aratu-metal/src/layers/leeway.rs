//! How far a layer may go with nothing to make or to let go, for a frame that has only to move it.

use aratu_scene::{Layer, Placement, Rect};

use super::layer_nodes::KEPT;
use super::nodes::stretched;
use super::shown::Shown;
use super::sight::{EVERYWHERE, Screen, holds};

#[derive(Clone, Copy)]
pub(super) struct Leeway {
    screen: Rect,
    offset: [f32; 2],
    ways: Rect,
}

impl Leeway {
    // Returns `None` if a look at the layer where it is would find something to do.
    pub(super) fn of(
        layer: &Layer,
        shown: Option<&Shown>,
        content: Rect,
        screen: &Screen,
    ) -> Option<Self> {
        let ways = match shown {
            Some(shown) => ways_of(layer, shown, content, screen)?,
            None => Rect::default(),
        };
        Some(Self {
            screen: screen.rect,
            offset: layer.offset(),
            ways,
        })
    }

    pub(super) fn is_for(&self, screen: Rect) -> bool {
        self.screen == screen
    }

    pub(super) fn holds(&self, before: &Placement, now: &Placement) -> bool {
        let ([x, y], [left, top]) = (now.offset, self.offset);
        let offset = before.offset;
        self.ways.contains(x - left, y - top) && Placement { offset, ..*now } == *before
    }
}

fn ways_of(layer: &Layer, shown: &Shown, content: Rect, screen: &Screen) -> Option<Rect> {
    let kept = screen.part_of(layer, KEPT)?;
    let content = stretched(content, layer.stretch());
    let near = Rect::new(
        kept.x - content.x - content.w,
        kept.y - content.y - content.h,
        kept.w + content.w,
        kept.h + content.h,
    );
    let made = shown.made_part();
    if made == Some(EVERYWHERE) {
        return Some(near);
    }
    let Some(sight) = screen.part_of(layer, 0.0) else {
        return Some(Rect::default());
    };
    let made = made.filter(|made| holds(*made, sight))?;
    let inside = Rect::new(
        sight.x + sight.w - made.x - made.w,
        sight.y + sight.h - made.y - made.h,
        made.w - sight.w,
        made.h - sight.h,
    );
    near.intersection(inside)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use aratu_scene::{LayerId, QuadId, QuadStyle, Rgba, Scene, Track, Transform};
    use objc2_quartz_core::CALayer;

    use super::*;
    use crate::layers::LayerTree;
    use crate::layers::nodes::bounds_of;

    struct Stage {
        scene: Scene,
        layers: Vec<(LayerId, Vec<QuadId>)>,
        tree: LayerTree,
        seed: u32,
    }

    impl Stage {
        fn new(seed: u32) -> Self {
            let mut scene = Scene::new();
            let layers = (0..4).map(|_| (scene.push_layer(), Vec::new())).collect();
            let tree = LayerTree::new();
            tree.resize(bounds_of(Rect::new(0.0, 0.0, 30.0, 60.0)));
            Self {
                scene,
                layers,
                tree,
                seed,
            }
        }

        fn roll(&mut self, sides: u16) -> u16 {
            self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (self.seed >> 16) as u16 % sides
        }

        fn change(&mut self, start: Instant) {
            let [at, what, one, other] = [60, 18, 60, 60].map(|sides| self.roll(sides));
            let [x, y] = [one, other].map(|by| f32::from(by) - 29.5);
            let Self { scene, tree, .. } = self;
            let at = usize::from(at) % self.layers.len();
            let (id, boxes) = &mut self.layers[at];
            let layer = &mut scene[*id];
            let [left, top] = layer.offset();
            match what {
                0 => layer.set_offset([8.3 * x, 16.7 * y]),
                1 => layer.set_opacity(f32::from(one % 3) / 2.0),
                2 if one < 30 => layer.set_clip(None),
                2 => layer.set_clip(Some(Rect::new(x, y, 60.0, 90.0).into())),
                3 if one < 30 => layer.set_transform(Transform::IDENTITY),
                3 => layer.set_transform(Transform::around([x, y], 0.6, f32::from(one % 2))),
                4 => layer.set_stretch([x, y]),
                5 => boxes.drain(..).for_each(|id| {
                    layer.quads.remove(id);
                }),
                6..9 => {
                    let rows = if one < 50 { one % 2 } else { one };
                    for row in 0..=rows {
                        let rect = Rect::new(x, y + 10.0 * f32::from(row), 30.0, 9.0);
                        let style = QuadStyle::fill(Rgba::BLACK);
                        boxes.push(layer.quads.insert(rect, style));
                    }
                }
                9 => {
                    let mut last = layer.placement();
                    last.offset = [left + 9.3 * x, top + 9.7 * y];
                    let places = [layer.placement(), last];
                    let nanoseconds = if one < 40 { 1_000_000_000_000 } else { 1 };
                    let track = Track::new(start, Duration::from_nanos(nanoseconds), places);
                    scene.play_track(*id, track);
                }
                10 => tree.resize(bounds_of(Rect::new(0.0, 0.0, 30.0 + x, 60.0 + y))),
                11 if one < 30 && self.layers.len() > 2 => {
                    scene.remove_layer(self.layers.swap_remove(at).0);
                }
                11 => self.layers.push((scene.push_layer(), Vec::new())),
                _ => layer.set_offset([left + x / 7.0, top + y / 7.0]),
            }
        }
    }

    fn tell(layer: &CALayer, all: &mut Vec<String>) {
        let place = (layer.position(), layer.bounds(), layer.affineTransform());
        let look = (layer.opacity(), layer.isHidden(), layer.zPosition());
        all.push(format!("{place:?} {look:?}"));
        // SAFETY: nothing changes the layers while they are told.
        let inside = unsafe { layer.sublayers() };
        for layer in inside.iter().flatten() {
            tell(&layer, all);
        }
    }

    #[test]
    fn a_layer_made_smaller_is_let_go_as_soon_as_the_end_of_it_is_far() {
        let Stage {
            mut scene,
            layers,
            mut tree,
            ..
        } = Stage::new(0);
        let layer = layers[0].0;
        let rect = Rect::new(0.0, 0.0, 30.0, 9.0);
        (scene[layer].quads).insert(rect, QuadStyle::fill(Rgba::BLACK));
        scene[layer].set_stretch([-20.0, 0.0]);
        for (x, is_shown) in [(0.0, true), (-155.0, true), (-161.0, false)] {
            scene[layer].set_offset([x, 0.0]);
            for _ in 0..2 {
                tree.sync(&mut scene, 1.0);
            }
            assert!(tree.layers[0].leeway.is_some());
            assert_eq!(tree.layers[0].shown.is_some(), is_shown, "at {x}");
        }
    }

    #[test]
    fn layers_that_rest_or_move_are_as_if_each_was_looked_at_in_full() {
        let start = Instant::now();
        let mut short_ways = 0;
        for seed in 0..60 {
            let mut stages = [seed, seed].map(Stage::new);
            for step in 0..80 {
                let told = [false, true].map(|in_full| {
                    let stage = &mut stages[usize::from(in_full)];
                    stage.change(start);
                    for shown in &mut stage.tree.layers {
                        if in_full {
                            shown.leeway = None;
                        }
                        short_ways += usize::from(shown.leeway.is_some());
                    }
                    let stats = stage.tree.sync(&mut stage.scene, 1.0);
                    let mut all = vec![format!("{stats:?} {}", stage.tree.wants_frame())];
                    tell(stage.tree.root(), &mut all);
                    all
                });
                assert_eq!(told[0], told[1], "seed {seed}, step {step}");
            }
        }
        assert!(short_ways > 5_000, "{short_ways}");
    }
}
