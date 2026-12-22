use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use aratu_render::{FrameStart, SyncStats, WindowRenderer};
use aratu_scene::{Layer, Rgba, Scene};
use objc2::rc::{Retained, autoreleasepool};
use objc2_quartz_core::{CALayer, CATransaction};
use raw_window_handle::RawWindowHandle;

use crate::gpu::{Error, Gpu};
use crate::host::host_layer;
use crate::layers::LayerTree;
use crate::native_views::SceneView;
use crate::quads::Pipelines;
use crate::surface::SurfaceBackend;

// Above this many nodes, creating and keeping layers costs more than drawing.
const MAX_LAYER_NODES: usize = 4096;
const LAYER_NODES_TO_RETURN: usize = 3072;
const GLYPHS_PER_NODE: usize = 8;
// Changes per frame above which drawing with Metal is cheaper than updating layers.
const BUSY_CHANGES: u32 = 256;
const QUIET_CHANGES: u32 = 96;
const BUSY_FRAMES: u32 = 4;
const ISOLATED_FRAME_GAP: Duration = Duration::from_millis(40);
const WARM_UP_FRAMES: u32 = 2;
const QUIET_FRAMES: u32 = 30;
const SURFACE_KEPT_FRAMES: u32 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Layers,
    Surface,
}

#[derive(Default)]
struct Policy {
    mode: Option<Mode>,
    streak: u32,
    nodes: usize,
}

impl Policy {
    fn choose(&mut self, nodes: usize, changes: u32, isolated: bool) -> Mode {
        self.nodes = nodes;
        let next = match self.mode {
            None if nodes > MAX_LAYER_NODES => Mode::Surface,
            None => Mode::Layers,
            Some(Mode::Layers) if nodes > MAX_LAYER_NODES => Mode::Surface,
            Some(Mode::Layers) if changes > BUSY_CHANGES && !isolated => {
                self.streak += 1;
                match self.streak >= BUSY_FRAMES {
                    true => Mode::Surface,
                    false => Mode::Layers,
                }
            }
            Some(Mode::Surface) if nodes <= LAYER_NODES_TO_RETURN && changes < QUIET_CHANGES => {
                self.streak += 1;
                match self.streak >= QUIET_FRAMES {
                    true => Mode::Layers,
                    false => Mode::Surface,
                }
            }
            Some(mode) => {
                self.streak = 0;
                mode
            }
        };
        if self.mode != Some(next) {
            self.streak = 0;
        }
        self.mode = Some(next);
        next
    }

    fn require_layers(&mut self, nodes: usize) -> Mode {
        *self = Self {
            mode: Some(Mode::Layers),
            streak: 0,
            nodes,
        };
        Mode::Layers
    }

    fn switch_failed(&mut self, mode: Mode) {
        self.mode = Some(mode);
        self.streak = BUSY_FRAMES;
    }

    fn leave_surface(&mut self) -> bool {
        let leaves = self.mode == Some(Mode::Surface) && self.nodes <= LAYER_NODES_TO_RETURN;
        if leaves {
            self.mode = Some(Mode::Layers);
            self.streak = 0;
        }
        leaves
    }

    fn expects_surface(&self) -> bool {
        self.mode == Some(Mode::Layers) && self.streak >= WARM_UP_FRAMES
    }
}

type PreparedSurface = Result<(Gpu, Pipelines), Error>;

fn warm_up() -> Option<Receiver<PreparedSurface>> {
    let (sender, receiver) = channel();
    std::thread::Builder::new()
        .name("aratu-metal-warmup".into())
        .spawn(move || {
            autoreleasepool(|_| {
                let _ = sender.send(SurfaceBackend::prepare());
            });
        })
        .ok()?;
    Some(receiver)
}

/// Shows small, calm scenes with Core Animation layers and everything else with Metal (ADR-0009).
pub struct AdaptiveBackend {
    host: Retained<CALayer>,
    tree: LayerTree,
    surface: Option<SurfaceBackend>,
    warmup: Option<Receiver<PreparedSurface>>,
    policy: Policy,
    mode: Mode,
    idle_frames: u32,
    last_sync: Option<Instant>,
    size: (u32, u32),
    background: Option<Rgba>,
}

impl AdaptiveBackend {
    /// Creates the backend; the caller wait pace the frames, since nothing here waits for vsync.
    pub fn new(window: RawWindowHandle, width: u32, height: u32) -> Result<Self, Error> {
        let host = host_layer(window)?;
        let tree = LayerTree::inside(SceneView::new(window)?);
        let mut backend = Self {
            host,
            tree,
            surface: None,
            warmup: None,
            policy: Policy::default(),
            mode: Mode::Layers,
            idle_frames: 0,
            last_sync: None,
            size: (0, 0),
            background: None,
        };
        backend.resize(width, height);
        Ok(backend)
    }

    /// Returns the view that hosts the layers and the native views.
    pub fn scene_view(&self) -> Option<Rc<SceneView>> {
        self.tree.scene_view().cloned()
    }

    fn take_prepared(&mut self, wait: bool) -> Option<PreparedSurface> {
        let Some(warmup) = self.warmup.take() else {
            return wait.then(SurfaceBackend::prepare);
        };
        match warmup.try_recv() {
            Ok(prepared) => Some(prepared),
            Err(TryRecvError::Empty) if wait => {
                Some(warmup.recv().unwrap_or_else(|_| SurfaceBackend::prepare()))
            }
            Err(TryRecvError::Empty) => {
                self.warmup = Some(warmup);
                None
            }
            Err(TryRecvError::Disconnected) => Some(SurfaceBackend::prepare()),
        }
    }

    fn enter_surface(&mut self, scene: &mut Scene, wait: bool) -> bool {
        if self.surface.is_none() {
            if self.warmup.is_none() && !wait {
                self.warmup = warm_up();
            }
            let Some(Ok(prepared)) = self.take_prepared(wait || self.warmup.is_none()) else {
                return false;
            };
            let (width, height) = self.size;
            let below = Some(self.tree.root());
            match SurfaceBackend::attach(prepared, &self.host, below, width, height) {
                Ok(surface) => self.surface = Some(surface),
                Err(_) => return false,
            }
        }
        let Some(surface) = &mut self.surface else {
            return false;
        };
        if surface.begin_frame() != FrameStart::Ready {
            return false;
        }
        surface.hide_on_present(self.tree.root());
        invalidate(scene);
        true
    }

    fn enter_layers(&mut self, scene: &mut Scene) {
        if let Some(surface) = &mut self.surface {
            surface.cancel();
        }
        self.tree.reveal_on_sync();
        self.background = None;
        invalidate(scene);
    }
}

fn node_count(layer: &Layer) -> usize {
    let text = layer.glyphs.slots().div_ceil(GLYPHS_PER_NODE);
    layer.quads.slots() + layer.pictures.slots() + text
}

fn invalidate(scene: &mut Scene) {
    for layer in scene.layers_mut() {
        layer.invalidate();
    }
    scene.atlas.invalidate();
}

impl WindowRenderer for AdaptiveBackend {
    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.size {
            return;
        }
        self.size = (width, height);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.tree.resize(self.host.bounds());
        CATransaction::commit();
        if let Some(surface) = &mut self.surface {
            surface.resize(width, height);
        }
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn begin_frame(&mut self) -> FrameStart {
        match (self.mode, &mut self.surface) {
            (Mode::Surface, Some(surface)) => surface.begin_frame(),
            _ => FrameStart::Ready,
        }
    }

    fn plays_tracks(&self) -> bool {
        self.mode == Mode::Layers
    }

    fn follows_animations(&self) -> bool {
        self.mode == Mode::Layers
    }

    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        let nodes = scene.layers().iter().map(node_count).sum();
        let mut changes = 0_u32;
        for layer in scene.layers_mut() {
            changes = changes
                .saturating_add(u32::from(layer.offset_changed()))
                .saturating_add(layer.quads.take_changes())
                .saturating_add(layer.pictures.take_changes())
                .saturating_add(layer.glyphs.take_changes());
        }

        let now = Instant::now();
        let before = self.last_sync.replace(now);
        let isolated = before.is_none_or(|before| now - before > ISOLATED_FRAME_GAP);
        let has_native_views = scene
            .layers()
            .iter()
            .any(|layer| layer.native_view().is_some());
        let wanted = match has_native_views {
            true => self.policy.require_layers(nodes),
            false => self.policy.choose(nodes, changes, isolated),
        };
        if self.surface.is_none() && self.warmup.is_none() && self.policy.expects_surface() {
            self.warmup = warm_up();
            self.idle_frames = 0;
        }
        if wanted != self.mode {
            match wanted {
                Mode::Surface if self.enter_surface(scene, nodes > MAX_LAYER_NODES) => {
                    self.mode = Mode::Surface;
                }
                Mode::Surface => self.policy.switch_failed(Mode::Layers),
                Mode::Layers => {
                    self.enter_layers(scene);
                    self.mode = Mode::Layers;
                    self.idle_frames = 0;
                }
            }
        }

        match (self.mode, &mut self.surface) {
            (Mode::Surface, Some(surface)) => surface.sync(scene, scale),
            _ => {
                self.idle_frames = self.idle_frames.saturating_add(1);
                if self.idle_frames == SURFACE_KEPT_FRAMES {
                    self.surface = None;
                    self.warmup = None;
                }
                self.tree.sync(scene, scale)
            }
        }
    }

    fn render(&mut self, clear: Rgba) -> u32 {
        match (self.mode, &mut self.surface) {
            (Mode::Surface, Some(surface)) => surface.render(clear),
            _ => {
                if self.background != Some(clear) {
                    self.background = Some(clear);
                    CATransaction::begin();
                    CATransaction::setDisableActions(true);
                    self.tree.set_background(clear);
                    CATransaction::commit();
                }
                0
            }
        }
    }

    fn present(&mut self) {
        if let (Mode::Surface, Some(surface)) = (self.mode, &mut self.surface) {
            surface.present();
        }
    }

    fn enter_idle(&mut self) -> bool {
        match (self.mode, &mut self.surface) {
            (Mode::Surface, _) if self.policy.leave_surface() => true,
            (Mode::Surface, Some(surface)) => surface.enter_idle(),
            _ => {
                self.surface = None;
                self.warmup = None;
                false
            }
        }
    }

    fn free_memory(&mut self) {
        match (self.mode, &mut self.surface) {
            (Mode::Surface, Some(surface)) => surface.free_memory(),
            _ => {
                self.surface = None;
                self.warmup = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::{GlyphStyle, QuadStyle, Rect};

    use super::*;

    #[test]
    fn a_page_full_of_text_is_a_small_scene() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let glyph = GlyphStyle::new(0, 0, 8, 8, Rgba::BLACK);
        for _ in 0..10_000 {
            let glyphs = &mut scene[layer].glyphs;
            glyphs.insert(Rect::new(0.0, 0.0, 8.0, 8.0), glyph);
        }
        let mut policy = Policy::default();
        assert_eq!(
            policy.choose(node_count(&scene[layer]), 0, false),
            Mode::Layers
        );

        for _ in 0..=MAX_LAYER_NODES {
            let quads = &mut scene[layer].quads;
            quads.insert(Rect::default(), QuadStyle::fill(Rgba::BLACK));
        }
        assert_eq!(
            policy.choose(node_count(&scene[layer]), 0, false),
            Mode::Surface
        );
    }

    #[test]
    fn a_small_scene_starts_on_layers_whatever_it_took_to_build() {
        let mut policy = Policy::default();

        assert_eq!(policy.choose(1_000, 1_000, false), Mode::Layers);
        assert_eq!(policy.choose(1_000, 8, false), Mode::Layers);
    }

    #[test]
    fn a_large_scene_never_becomes_layers() {
        let mut policy = Policy::default();

        assert_eq!(policy.choose(MAX_LAYER_NODES + 1, 0, false), Mode::Surface);
        for _ in 0..QUIET_FRAMES * 2 {
            assert_eq!(policy.choose(MAX_LAYER_NODES + 1, 0, false), Mode::Surface);
        }
    }

    #[test]
    fn a_busy_streak_warms_metal_before_the_switch() {
        let mut policy = Policy::default();
        policy.choose(500, 500, false);
        assert!(!policy.expects_surface());

        policy.choose(500, BUSY_CHANGES + 1, false);
        assert!(!policy.expects_surface(), "one busy frame is not a trend");

        assert_eq!(policy.choose(500, BUSY_CHANGES + 1, false), Mode::Layers);
        assert!(
            policy.expects_surface(),
            "still on layers, and Metal is on its way"
        );

        policy.choose(500, 0, false);
        assert!(!policy.expects_surface(), "calm again");
    }

    #[test]
    fn one_busy_frame_is_not_enough_to_leave_layers() {
        let mut policy = Policy::default();
        policy.choose(500, 500, false);

        assert_eq!(policy.choose(500, BUSY_CHANGES + 1, false), Mode::Layers);
        assert_eq!(policy.choose(500, 0, false), Mode::Layers);
        for _ in 1..BUSY_FRAMES {
            assert_eq!(policy.choose(500, BUSY_CHANGES + 1, false), Mode::Layers);
        }
        assert_eq!(policy.choose(500, BUSY_CHANGES + 1, false), Mode::Surface);
    }

    #[test]
    fn work_done_now_and_then_is_no_reason_to_leave_layers() {
        let mut policy = Policy::default();
        policy.choose(500, 500, true);

        for _ in 0..BUSY_FRAMES * 3 {
            assert_eq!(policy.choose(500, BUSY_CHANGES * 4, true), Mode::Layers);
        }
        assert!(!policy.expects_surface());
    }

    #[test]
    fn it_returns_to_layers_only_after_staying_quiet() {
        let mut policy = Policy::default();
        policy.choose(500, 500, false);
        for _ in 0..BUSY_FRAMES {
            policy.choose(500, BUSY_CHANGES + 1, false);
        }
        assert_eq!(policy.choose(500, BUSY_CHANGES + 1, false), Mode::Surface);

        for _ in 1..QUIET_FRAMES {
            assert_eq!(policy.choose(500, 0, false), Mode::Surface);
        }
        assert_eq!(
            policy.choose(500, BUSY_CHANGES, false),
            Mode::Surface,
            "the count starts over"
        );
        for _ in 1..QUIET_FRAMES {
            assert_eq!(policy.choose(500, 0, false), Mode::Surface);
        }
        assert_eq!(policy.choose(500, 0, false), Mode::Layers);
    }

    #[test]
    fn a_small_scene_goes_back_to_layers_as_it_rests() {
        let mut policy = Policy::default();
        policy.choose(500, 500, false);
        assert!(!policy.leave_surface(), "it is there");
        for _ in 0..=BUSY_FRAMES {
            policy.choose(500, BUSY_CHANGES + 1, false);
        }
        assert!(policy.leave_surface());
        assert_eq!(policy.choose(500, 0, true), Mode::Layers);

        policy.choose(MAX_LAYER_NODES + 1, 0, true);
        assert!(!policy.leave_surface(), "too large for layers");
        assert_eq!(policy.choose(MAX_LAYER_NODES + 1, 0, true), Mode::Surface);
    }

    #[test]
    fn a_scene_that_shrinks_a_little_stays_on_metal() {
        let mut policy = Policy::default();
        policy.choose(MAX_LAYER_NODES + 1, 0, false);

        for _ in 0..QUIET_FRAMES * 2 {
            assert_eq!(
                policy.choose(LAYER_NODES_TO_RETURN + 1, 0, false),
                Mode::Surface
            );
        }
    }

    #[test]
    fn a_scene_with_native_views_is_on_layers_until_they_leave() {
        let mut policy = Policy::default();
        policy.choose(MAX_LAYER_NODES + 1, 0, false);
        assert_eq!(policy.require_layers(MAX_LAYER_NODES + 1), Mode::Layers);
        assert!(!policy.leave_surface(), "it is there");
        assert_eq!(policy.choose(MAX_LAYER_NODES + 1, 0, false), Mode::Surface);
    }

    #[test]
    fn a_switch_that_could_not_start_is_tried_again_next_frame() {
        let mut policy = Policy::default();
        policy.choose(500, 500, false);
        for _ in 0..BUSY_FRAMES {
            policy.choose(500, BUSY_CHANGES + 1, false);
        }

        policy.switch_failed(Mode::Layers);

        assert_eq!(policy.choose(500, BUSY_CHANGES + 1, false), Mode::Surface);
    }
}
