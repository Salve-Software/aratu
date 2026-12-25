//! The canvases that masks are drawn in.

use std::time::Instant;

use aratu_render::{ChangeTracker, Renderer, SceneChanges, Shader};
use aratu_scene::{MaskPart, Masking, QuadStyle, Rect, Rgba, Scene};

use crate::fake::Fake;
use crate::{SIDE, VIEWPORT};

#[test]
fn a_mask_keeps_two_canvases_while_it_is_there() {
    let mut renderer = Renderer::new(Fake::default());
    let (mut tracker, mut changes) = (ChangeTracker::default(), SceneChanges::default());
    let mut scene = Scene::new();
    let [below, shape, content] = std::array::from_fn(|_| scene.push_layer());
    let half = Rect::new(0.0, 0.0, SIDE / 2.0, SIDE);
    for layer in [below, shape, content] {
        let style = QuadStyle::fill(Rgba::BLACK);
        scene[layer].quads.insert(half, style);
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
    let mut draw = |scene: &mut Scene, renderer: &mut Renderer<Fake>| {
        tracker.collect(scene, VIEWPORT, Instant::now(), &mut changes);
        assert!(renderer.draw(&(), Rgba::WHITE, &mut changes).is_ok());
        renderer.gpu_mut().run();
        std::mem::take(&mut renderer.gpu_mut().apart)
    };
    for frame in 0..5 {
        scene[content].set_offset([frame as f32, 0.0]);
        let apart = draw(&mut scene, &mut renderer);
        assert_eq!(
            apart,
            [vec![Shader::Plain], vec![Shader::Plain, Shader::Cut]]
        );
    }
    assert_eq!(renderer.gpu().canvases.len(), 2);
    let held = renderer.held_bytes();

    scene[shape].set_opacity(0.0);
    let apart = draw(&mut scene, &mut renderer);
    assert!(apart.is_empty(), "nothing of it is seen");
    let canvas = 4 * 256 * 448;
    assert_eq!(renderer.held_bytes(), held - 2 * canvas);
}
