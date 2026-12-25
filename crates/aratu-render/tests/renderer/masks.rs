//! The canvases that masks are drawn in.

use std::time::Instant;

use aratu_render::{ChangeTracker, Renderer, SceneChanges, Shader};
use aratu_scene::{LayerId, MaskPart, Masking, QuadStyle, Rect, Rgba, Scene};

use crate::fake::Fake;
use crate::{SIDE, VIEWPORT};

struct Masked {
    renderer: Renderer<Fake>,
    tracker: ChangeTracker,
    changes: SceneChanges,
    scene: Scene,
    shape: LayerId,
    content: LayerId,
}

impl Masked {
    // Half of the window, seen through these boxes.
    fn through(shape_of: &[(Rect, QuadStyle)]) -> Self {
        let mut scene = Scene::new();
        let [below, shape, content] = std::array::from_fn(|_| scene.push_layer());
        let half = Rect::new(0.0, 0.0, SIDE / 2.0, SIDE);
        for (rect, style) in shape_of {
            scene[shape].quads.insert(*rect, *style);
        }
        for layer in [below, content] {
            let style = QuadStyle::fill(Rgba::BLACK);
            scene[layer].quads.insert(half, style);
        }
        for layer in [below, shape, content] {
            scene[layer].set_clip(Some(half.into()));
        }
        for (layer, is_shape) in [(shape, true), (content, false)] {
            let within = Some(MaskPart {
                base: shape,
                is_shape,
            });
            let around = None;
            scene.set_masking(layer, Masking { within, around });
        }
        Self {
            renderer: Renderer::new(Fake::default()),
            tracker: ChangeTracker::default(),
            changes: SceneChanges::default(),
            scene,
            shape,
            content,
        }
    }

    // Returns the shaders of each canvas that a frame draws.
    fn draw(&mut self) -> Vec<Vec<Shader>> {
        let now = Instant::now();
        (self.tracker).collect(&mut self.scene, VIEWPORT, now, &mut self.changes);
        let drawn = self.renderer.draw(&(), Rgba::WHITE, &mut self.changes);
        assert!(drawn.is_ok());
        self.renderer.gpu_mut().run();
        std::mem::take(&mut self.renderer.gpu_mut().apart)
    }
}

#[test]
fn a_mask_keeps_two_canvases_while_it_is_there() {
    let half = Rect::new(0.0, 0.0, SIDE / 2.0, SIDE);
    let mut masked = Masked::through(&[(half, QuadStyle::fill(Rgba::new(0, 0, 0, 90)))]);
    for frame in 0..5 {
        let content = masked.content;
        masked.scene[content].set_offset([frame as f32, 0.0]);
        let expected = [vec![Shader::Plain], vec![Shader::Plain, Shader::Cut]];
        assert_eq!(masked.draw(), expected);
    }
    assert_eq!(masked.renderer.gpu().canvases.len(), 2);
    let held = masked.renderer.held_bytes();

    let shape = masked.shape;
    masked.scene[shape].set_opacity(0.0);
    assert!(masked.draw().is_empty(), "nothing of it is seen");
    let canvas = 4 * 256 * 448;
    assert_eq!(masked.renderer.held_bytes(), held - 2 * canvas);
}

#[test]
fn only_what_is_seen_through_soft_ends_goes_through_a_canvas() {
    let part = |y: f32, h: f32| Rect::new(0.0, y, SIDE / 2.0, h);
    let black = QuadStyle::fill(Rgba::BLACK);
    let fading = QuadStyle::gradient(Rgba::BLACK, Rgba::TRANSPARENT, 0.0);
    let mut whole = Masked::through(&[(part(0.0, SIDE), black)]);
    assert!(whole.draw().is_empty(), "it is seen as it is");

    let end = 20.0;
    let shape = [
        (part(0.0, end), fading),
        (part(end, SIDE - 2.0 * end), black),
        (part(SIDE - end, end), fading),
    ];
    let mut soft = Masked::through(&shape);
    let bytes = soft.renderer.held_bytes();
    let apart = soft.draw();
    let cut = [Shader::Plain, Shader::Cut];
    assert_eq!(apart.len(), 2);
    assert_eq!(apart[1], [cut, cut].concat(), "both ends in one");
    let rows = (2.0 * end * VIEWPORT.scale) as u64;
    let canvas = 4 * 256 * rows.next_multiple_of(64);
    let columns = soft.renderer.held_bytes() - bytes - 2 * canvas;
    assert!(columns < 200_000, "{columns} bytes beside the canvases");
}
