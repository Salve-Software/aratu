//! A window with a scene, whose frames are compared with the scene drawn whole.

use std::time::{Duration, Instant};

use aratu_raster::{Area, Bitmap, Part, Raster};
use aratu_render::{ChangeTracker, SceneChanges, Viewport};
use aratu_scene::{Clip, Layer, LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_surfaces::{FrameWork, SurfaceTree};

use crate::screen::{Counts, Screen};

pub(crate) const WIDTH: u32 = 320;
pub(crate) const HEIGHT: u32 = 512;
pub(crate) const TILE_PIXELS: u64 = 320 * 128;
const VIEWPORT: Viewport = Viewport {
    width: WIDTH,
    height: HEIGHT,
    scale: 1.0,
};
pub(crate) const REFRESH: Duration = Duration::from_micros(8_333);
pub(crate) const HEADER: f32 = 128.0;
const ROW: f32 = 40.0;
pub(crate) const SOFT_END: f32 = 50.0;
const PAGE: Rgba = Rgba::rgb(240, 240, 245);

pub(crate) struct Window {
    pub(crate) scene: Scene,
    pub(crate) tree: SurfaceTree<Screen>,
    pub(crate) now: Instant,
    tracker: ChangeTracker,
    message: SceneChanges,
}

impl Window {
    pub(crate) fn new() -> Self {
        Self {
            scene: Scene::new(),
            tree: SurfaceTree::new(Screen::default()),
            now: long_ago(),
            tracker: ChangeTracker::default(),
            message: SceneChanges::default(),
        }
    }

    // Returns what the frame drew, and what it told the compositor. What the compositor scales does
    // not look as if drawn in that size.
    pub(crate) fn frame(&mut self) -> (FrameWork, Counts) {
        self.collect();
        let work = (self.tree)
            .render(&mut self.message, Rgba::WHITE, self.now)
            .unwrap();
        self.expect_the_scene_unless_scaled();
        (work, self.tree.compositor().counts)
    }

    pub(crate) fn expect_the_scene_unless_scaled(&mut self) {
        if !self.is_scaling() {
            self.expect_the_scene();
        }
    }

    pub(crate) fn rest_as_the_shell_does(&mut self) {
        if let Some(at) = self.tree.sharpens_at() {
            self.tree.sharpen(at).unwrap();
        }
        let shown = |tree: &SurfaceTree<Screen>| tree.compositor().picture([WIDTH, HEIGHT]);
        let before = shown(&self.tree);
        let has_drawn = self.tree.rest().unwrap();
        assert!(has_drawn || shown(&self.tree) == before, "it can wait");
        let mut layers = self.scene.layers().iter();
        if layers.all(|layer| layer.placements_from(self.now).len() == 1) {
            self.expect_the_scene();
        }
    }

    fn is_scaling(&self) -> bool {
        let mut layers = self.scene.layers().iter();
        let is_scaled = |layer: &Layer| {
            let mut places = layer.placements_from(self.now).iter();
            places.any(|place| !place.transform.is_identity())
        };
        self.tree.compositor().can_scale && layers.any(is_scaled)
    }

    pub(crate) fn draw_without_showing(&mut self) -> (FrameWork, Counts) {
        self.collect();
        let work = (self.tree)
            .draw(&mut self.message, Rgba::WHITE, self.now)
            .unwrap();
        (work, self.tree.compositor().counts)
    }

    fn collect(&mut self) {
        self.tree.compositor_mut().counts = Counts::default();
        (self.tracker).collect(&mut self.scene, VIEWPORT, self.now, &mut self.message);
        self.now += REFRESH;
    }

    pub(crate) fn follow(&mut self) {
        (self.tracker).collect(&mut self.scene, VIEWPORT, self.now, &mut self.message);
        self.tree.follow(&self.message);
        self.message.clear();
    }

    pub(crate) fn expect_the_scene(&mut self) {
        let mut raster = Raster::default();
        for layer in self.scene.layers_mut() {
            layer.invalidate();
        }
        let mut message = SceneChanges::default();
        ChangeTracker::default().collect(&mut self.scene, VIEWPORT, self.now, &mut message);
        raster.apply(&message, |_, _| ());
        raster.advance_tracks(self.now);
        let mut expected = Bitmap::new(WIDTH, HEIGHT);
        let layers: Vec<_> = raster.layers().collect();
        let whole = Part {
            layers: &layers,
            clear: Rgba::WHITE,
            over: None,
            corner: [0, 0],
            area: Area::new([0, 0], [WIDTH, HEIGHT]),
        };
        raster.draw_parts([(&mut expected, &whole)]);
        let mut layers = self.scene.layers().iter();
        let is_between_pixels = |layer: &Layer| !layer.placement().transform.is_identity();
        let rounding = 3 + u8::from(layers.any(is_between_pixels));
        let shown = self.tree.compositor().picture([WIDTH, HEIGHT]);
        let expected = expected.as_bytes().chunks_exact(4);
        for (at, (shown, expected)) in shown.chunks_exact(4).zip(expected).enumerate() {
            let is_same = (shown.iter().zip(expected)).all(|(a, b)| a.abs_diff(*b) <= rounding);
            let (x, y) = (at % WIDTH as usize, at / WIDTH as usize);
            assert!(is_same, "{shown:?} for {expected:?} at ({x}, {y})");
        }
    }

    pub(crate) fn add_page(&mut self) -> LayerId {
        let layer = self.scene.push_layer();
        let whole = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
        let quads = &mut self.scene[layer].quads;
        quads.insert(whole, QuadStyle::fill(PAGE));
        layer
    }

    pub(crate) fn add_list(&mut self, rows: u32) -> (LayerId, Vec<QuadId>) {
        let layer = self.scene.push_layer();
        let below = Rect::new(0.0, HEADER, WIDTH as f32, HEIGHT as f32 - HEADER);
        self.scene[layer].set_clip(Some(below.into()));
        let style = QuadStyle::fill(Rgba::BLACK).radius(6.0);
        let quads = &mut self.scene[layer].quads;
        let rows = (0..rows).map(|at| quads.insert(row(at), style));
        (layer, rows.collect())
    }
}

pub(crate) fn add_soft_ends(scene: &mut Scene, (list, clip): (LayerId, Clip)) -> LayerId {
    let layer = scene.insert_layer_under(list);
    let Rect { x, y, w, h } = clip.rect;
    let clear = Rgba::new(0, 0, 0, 0);
    let ends = [
        (y, SOFT_END, QuadStyle::gradient(Rgba::BLACK, clear, 0.0)),
        (
            y + SOFT_END,
            h - 2.0 * SOFT_END,
            QuadStyle::fill(Rgba::BLACK),
        ),
        (
            y + h - SOFT_END,
            SOFT_END,
            QuadStyle::gradient(clear, Rgba::BLACK, 0.0),
        ),
    ];
    for (y, h, style) in ends {
        scene[layer].quads.insert(Rect::new(x, y, w, h), style);
    }
    scene[layer].set_clip(Some(clip));
    layer
}

// A frame may take longer than a refresh, so the clock of the tests is not that of the machine.
fn long_ago() -> Instant {
    let now = Instant::now();
    now.checked_sub(Duration::from_hours(1)).unwrap_or(now)
}

pub(crate) fn row(at: u32) -> Rect {
    Rect::new(10.0, HEADER + ROW * at as f32, 300.0, ROW - 2.0)
}
