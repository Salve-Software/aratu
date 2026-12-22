use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use aratu_render::{FrameStart, SyncStats, WindowRenderer};
use aratu_scene::{Layer, Rgba, Scene};
use objc2::rc::{Retained, autoreleasepool};
use objc2_quartz_core::{CALayer, CATransaction};
use raw_window_handle::RawWindowHandle;

use crate::gpu::{Error, Gpu};
use crate::guests::TestBackend;
use crate::host::host_layer;
use crate::layers::LayerTree;
use crate::quads::Pipelines;
use crate::surface::SurfaceBackend;

/// Above this a scene never becomes layers: so many nodes cost more to make and keep than to draw.
const MOST_NODES: usize = 4096;
/// Below this a scene that was on Metal may go back to layers.
const FEW_NODES: usize = 3072;
/// Glyphs that share a node, in text of short runs.
const GLYPHS_A_NODE: usize = 8;
/// Changes per frame above which Metal comes out cheaper than the compositor.
const BUSY: u32 = 256;
const QUIET: u32 = 96;
const BUSY_FRAMES: u32 = 4;
/// Time between two frames past which many changes are a moment's work and not a trend.
const APART: Duration = Duration::from_millis(40);
/// Busy frames in a row after which Metal starts being prepared, ahead of the switch.
const WARM_FRAMES: u32 = 2;
const QUIET_FRAMES: u32 = 30;
/// How many frames on layers until Metal, unused, is dropped.
const KEEP_FRAMES: u32 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Path {
    Layers,
    Surface,
}

/// Chooses each frame's path by the scene's size and changes, with slack so it does not flap.
#[derive(Default)]
struct Policy {
    path: Option<Path>,
    streak: u32,
    nodes: usize,
}

impl Policy {
    /// `apart` says that the frame comes some time after the one before.
    fn choose(&mut self, nodes: usize, changes: u32, apart: bool) -> Path {
        self.nodes = nodes;
        let next = match self.path {
            None if nodes > MOST_NODES => Path::Surface,
            None => Path::Layers,
            Some(Path::Layers) if nodes > MOST_NODES => Path::Surface,
            Some(Path::Layers) if changes > BUSY && !apart => {
                self.streak += 1;
                match self.streak >= BUSY_FRAMES {
                    true => Path::Surface,
                    false => Path::Layers,
                }
            }
            Some(Path::Surface) if nodes <= FEW_NODES && changes < QUIET => {
                self.streak += 1;
                match self.streak >= QUIET_FRAMES {
                    true => Path::Layers,
                    false => Path::Surface,
                }
            }
            Some(path) => {
                self.streak = 0;
                path
            }
        };
        if self.path != Some(next) {
            self.streak = 0;
        }
        self.path = Some(next);
        next
    }

    /// The scene has guests, which only show among layers, whatever that costs.
    fn hold(&mut self, nodes: usize) -> Path {
        *self = Self {
            path: Some(Path::Layers),
            streak: 0,
            nodes,
        };
        Path::Layers
    }

    /// The chosen path could not start on this frame; tries again on the next one.
    fn stay(&mut self, path: Path) {
        self.path = Some(path);
        self.streak = BUSY_FRAMES;
    }

    /// No frame came for a while: whether the scene goes back to layers with the next one.
    fn rest(&mut self) -> bool {
        let goes = self.path == Some(Path::Surface) && self.nodes <= FEW_NODES;
        if goes {
            (self.path, self.streak) = (Some(Path::Layers), 0);
        }
        goes
    }

    /// The scene is on layers and has been busy for long enough that a switch is likely.
    fn warming(&self) -> bool {
        self.path == Some(Path::Layers) && self.streak >= WARM_FRAMES
    }
}

type Prepared = Result<(Gpu, Pipelines), Error>;

/// Makes the device and the pipelines on another thread, as it takes milliseconds or far more.
fn warm_up() -> Option<Receiver<Prepared>> {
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

/// Shows a small, calm scene as the compositor's layers, and any other through Metal (ADR-0009).
pub struct AdaptiveBackend {
    host: Retained<CALayer>,
    tree: LayerTree,
    surface: Option<SurfaceBackend>,
    warmup: Option<Receiver<Prepared>>,
    policy: Policy,
    active: Path,
    idle_frames: u32,
    synced: Option<Instant>,
    size: (u32, u32),
    background: Option<Rgba>,
}

impl AdaptiveBackend {
    /// The caller must pace the frames: nothing here waits for vsync.
    pub fn new(window: RawWindowHandle, width: u32, height: u32) -> Result<Self, Error> {
        let host = host_layer(window)?;
        let tree = LayerTree::on(TestBackend::new(window)?);
        let mut backend = Self {
            host,
            tree,
            surface: None,
            warmup: None,
            policy: Policy::default(),
            active: Path::Layers,
            idle_frames: 0,
            synced: None,
            size: (0, 0),
            background: None,
        };
        backend.resize(width, height);
        Ok(backend)
    }

    /// Where the app's views go.
    pub fn stage(&self) -> Option<Rc<TestBackend>> {
        self.tree.stage().cloned()
    }

    /// What `warm_up` made; `wait` blocks for it, and makes it here when nothing was started.
    fn prepared(&mut self, wait: bool) -> Option<Prepared> {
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

    /// `must` is a scene too large for layers: it waits for Metal instead of staying on them.
    fn enter_surface(&mut self, scene: &mut Scene, must: bool) -> bool {
        if self.surface.is_none() {
            if self.warmup.is_none() && !must {
                self.warmup = warm_up();
            }
            let Some(Ok(prepared)) = self.prepared(must || self.warmup.is_none()) else {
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
        surface.hide_when_shown(self.tree.root());
        resend(scene);
        true
    }

    fn enter_layers(&mut self, scene: &mut Scene) {
        if let Some(surface) = &mut self.surface {
            surface.cancel();
        }
        self.tree.reveal_on_sync();
        self.background = None;
        resend(scene);
    }
}

/// About how many nodes a layer would take.
fn nodes_of(layer: &Layer) -> usize {
    let text = layer.glyphs.slots().div_ceil(GLYPHS_A_NODE);
    layer.quads.slots() + layer.pictures.slots() + text
}

fn resend(scene: &mut Scene) {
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
        match (self.active, &mut self.surface) {
            (Path::Surface, Some(surface)) => surface.begin_frame(),
            _ => FrameStart::Ready,
        }
    }

    fn plays_tracks(&self) -> bool {
        self.active == Path::Layers
    }

    fn follows_animations(&self) -> bool {
        self.active == Path::Layers
    }

    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        let nodes = scene.layers().iter().map(nodes_of).sum();
        let mut changes = 0_u32;
        for layer in scene.layers_mut() {
            changes = changes
                .saturating_add(u32::from(layer.offset_changed()))
                .saturating_add(layer.quads.take_changes())
                .saturating_add(layer.pictures.take_changes())
                .saturating_add(layer.glyphs.take_changes());
        }

        let now = Instant::now();
        let before = self.synced.replace(now);
        let apart = before.is_none_or(|before| now - before > APART);
        let hosts = scene.layers().iter().any(|layer| layer.guest().is_some());
        let wanted = match hosts {
            true => self.policy.hold(nodes),
            false => self.policy.choose(nodes, changes, apart),
        };
        if self.surface.is_none() && self.warmup.is_none() && self.policy.warming() {
            self.warmup = warm_up();
            self.idle_frames = 0;
        }
        if wanted != self.active {
            match wanted {
                Path::Surface if self.enter_surface(scene, nodes > MOST_NODES) => {
                    self.active = Path::Surface;
                }
                Path::Surface => self.policy.stay(Path::Layers),
                Path::Layers => {
                    self.enter_layers(scene);
                    self.active = Path::Layers;
                    self.idle_frames = 0;
                }
            }
        }

        match (self.active, &mut self.surface) {
            (Path::Surface, Some(surface)) => surface.sync(scene, scale),
            _ => {
                self.idle_frames = self.idle_frames.saturating_add(1);
                if self.idle_frames == KEEP_FRAMES {
                    self.surface = None;
                    self.warmup = None;
                }
                self.tree.sync(scene, scale)
            }
        }
    }

    fn render(&mut self, clear: Rgba) -> u32 {
        match (self.active, &mut self.surface) {
            (Path::Surface, Some(surface)) => surface.render(clear),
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
        if let (Path::Surface, Some(surface)) = (self.active, &mut self.surface) {
            surface.present();
        }
    }

    /// A small scene goes back to layers, and Metal goes once nothing is shown through it.
    fn enter_idle(&mut self) -> bool {
        match (self.active, &mut self.surface) {
            (Path::Surface, _) if self.policy.rest() => true,
            (Path::Surface, Some(surface)) => surface.enter_idle(),
            _ => {
                self.surface = None;
                self.warmup = None;
                false
            }
        }
    }

    /// Metal lets go of the scene when it shows it, and goes altogether when it does not.
    fn free_memory(&mut self) {
        match (self.active, &mut self.surface) {
            (Path::Surface, Some(surface)) => surface.free_memory(),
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
            policy.choose(nodes_of(&scene[layer]), 0, false),
            Path::Layers
        );

        for _ in 0..=MOST_NODES {
            let quads = &mut scene[layer].quads;
            quads.insert(Rect::default(), QuadStyle::fill(Rgba::BLACK));
        }
        assert_eq!(
            policy.choose(nodes_of(&scene[layer]), 0, false),
            Path::Surface
        );
    }

    #[test]
    fn a_small_scene_starts_on_layers_whatever_it_took_to_build() {
        let mut policy = Policy::default();

        assert_eq!(policy.choose(1_000, 1_000, false), Path::Layers);
        assert_eq!(policy.choose(1_000, 8, false), Path::Layers);
    }

    #[test]
    fn a_large_scene_never_becomes_layers() {
        let mut policy = Policy::default();

        assert_eq!(policy.choose(MOST_NODES + 1, 0, false), Path::Surface);
        for _ in 0..QUIET_FRAMES * 2 {
            assert_eq!(policy.choose(MOST_NODES + 1, 0, false), Path::Surface);
        }
    }

    #[test]
    fn a_busy_streak_warms_metal_before_the_switch() {
        let mut policy = Policy::default();
        policy.choose(500, 500, false);
        assert!(!policy.warming());

        policy.choose(500, BUSY + 1, false);
        assert!(!policy.warming(), "one busy frame is not a trend");

        assert_eq!(policy.choose(500, BUSY + 1, false), Path::Layers);
        assert!(policy.warming(), "still on layers, and Metal is on its way");

        policy.choose(500, 0, false);
        assert!(!policy.warming(), "calm again");
    }

    #[test]
    fn one_busy_frame_is_not_enough_to_leave_layers() {
        let mut policy = Policy::default();
        policy.choose(500, 500, false);

        assert_eq!(policy.choose(500, BUSY + 1, false), Path::Layers);
        assert_eq!(policy.choose(500, 0, false), Path::Layers);
        for _ in 1..BUSY_FRAMES {
            assert_eq!(policy.choose(500, BUSY + 1, false), Path::Layers);
        }
        assert_eq!(policy.choose(500, BUSY + 1, false), Path::Surface);
    }

    #[test]
    fn work_done_now_and_then_is_no_reason_to_leave_layers() {
        let mut policy = Policy::default();
        policy.choose(500, 500, true);

        for _ in 0..BUSY_FRAMES * 3 {
            assert_eq!(policy.choose(500, BUSY * 4, true), Path::Layers);
        }
        assert!(!policy.warming());
    }

    #[test]
    fn it_returns_to_layers_only_after_staying_quiet() {
        let mut policy = Policy::default();
        policy.choose(500, 500, false);
        for _ in 0..BUSY_FRAMES {
            policy.choose(500, BUSY + 1, false);
        }
        assert_eq!(policy.choose(500, BUSY + 1, false), Path::Surface);

        for _ in 1..QUIET_FRAMES {
            assert_eq!(policy.choose(500, 0, false), Path::Surface);
        }
        assert_eq!(
            policy.choose(500, BUSY, false),
            Path::Surface,
            "the count starts over"
        );
        for _ in 1..QUIET_FRAMES {
            assert_eq!(policy.choose(500, 0, false), Path::Surface);
        }
        assert_eq!(policy.choose(500, 0, false), Path::Layers);
    }

    #[test]
    fn a_small_scene_goes_back_to_layers_as_it_rests() {
        let mut policy = Policy::default();
        policy.choose(500, 500, false);
        assert!(!policy.rest(), "it is there");
        for _ in 0..=BUSY_FRAMES {
            policy.choose(500, BUSY + 1, false);
        }
        assert!(policy.rest());
        assert_eq!(policy.choose(500, 0, true), Path::Layers);

        policy.choose(MOST_NODES + 1, 0, true);
        assert!(!policy.rest(), "too large for layers");
        assert_eq!(policy.choose(MOST_NODES + 1, 0, true), Path::Surface);
    }

    #[test]
    fn a_scene_that_shrinks_a_little_stays_on_metal() {
        let mut policy = Policy::default();
        policy.choose(MOST_NODES + 1, 0, false);

        for _ in 0..QUIET_FRAMES * 2 {
            assert_eq!(policy.choose(FEW_NODES + 1, 0, false), Path::Surface);
        }
    }

    #[test]
    fn a_scene_with_guests_is_on_layers_until_they_leave() {
        let mut policy = Policy::default();
        policy.choose(MOST_NODES + 1, 0, false);
        assert_eq!(policy.hold(MOST_NODES + 1), Path::Layers);
        assert!(!policy.rest(), "it is there");
        assert_eq!(policy.choose(MOST_NODES + 1, 0, false), Path::Surface);
    }

    #[test]
    fn a_switch_that_could_not_start_is_tried_again_next_frame() {
        let mut policy = Policy::default();
        policy.choose(500, 500, false);
        for _ in 0..BUSY_FRAMES {
            policy.choose(500, BUSY + 1, false);
        }

        policy.stay(Path::Layers);

        assert_eq!(policy.choose(500, BUSY + 1, false), Path::Surface);
    }
}
