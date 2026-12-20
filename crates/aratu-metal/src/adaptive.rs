use aratu_render::{FrameStart, SyncStats, WindowRenderer};
use aratu_scene::{Rgba, Scene};
use objc2::rc::Retained;
use objc2_quartz_core::{CALayer, CATransaction};
use raw_window_handle::RawWindowHandle;

use crate::gpu::Error;
use crate::host::host_layer;
use crate::layers::LayerTree;
use crate::surface::SurfaceBackend;

/// Acima disto a cena nunca vira camadas: criar e manter tantos nós custa mais que desenhar.
const MOST_NODES: usize = 4096;
/// Abaixo disto uma cena que estava no Metal pode voltar para as camadas.
const FEW_NODES: usize = 3072;
/// Mudanças por frame acima das quais o Metal sai mais barato que o compositor.
const BUSY: u32 = 256;
const QUIET: u32 = 96;
const BUSY_FRAMES: u32 = 4;
const QUIET_FRAMES: u32 = 30;
/// Quantos frames nas camadas até o Metal, sem uso, ser solto.
const KEEP_FRAMES: u32 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Path {
    Layers,
    Surface,
}

/// Escolhe o caminho de cada frame pelo tamanho da cena e por quanto dela mudou, com folga
/// nos dois sentidos para não ficar alternando.
#[derive(Default)]
struct Policy {
    path: Option<Path>,
    streak: u32,
}

impl Policy {
    fn choose(&mut self, nodes: usize, changes: u32) -> Path {
        let next = match self.path {
            None if nodes > MOST_NODES => Path::Surface,
            None => Path::Layers,
            Some(Path::Layers) if nodes > MOST_NODES => Path::Surface,
            Some(Path::Layers) if changes > BUSY => {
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

    /// O caminho escolhido não pôde começar neste frame; tenta de novo no próximo.
    fn stay(&mut self, path: Path) {
        self.path = Some(path);
        self.streak = BUSY_FRAMES;
    }
}

/// Usa as camadas do compositor enquanto a cena é pequena e muda pouco, e o Metal quando ela
/// cresce ou se agita; o Metal só é criado quando faz falta (ADR-0009).
pub struct AdaptiveBackend {
    host: Retained<CALayer>,
    tree: LayerTree,
    surface: Option<SurfaceBackend>,
    policy: Policy,
    active: Path,
    idle_frames: u32,
    size: (u32, u32),
    background: Option<Rgba>,
}

impl AdaptiveBackend {
    /// Quem chama precisa dar o compasso dos frames: nada aqui espera pelo vsync.
    pub fn new(window: RawWindowHandle, width: u32, height: u32) -> Result<Self, Error> {
        let host = host_layer(window)?;
        let tree = LayerTree::new();
        tree.root()
            .setGeometryFlipped(cfg!(target_os = "macos") && !host.contentsAreFlipped());
        host.addSublayer(tree.root());
        let mut backend = Self {
            host,
            tree,
            surface: None,
            policy: Policy::default(),
            active: Path::Layers,
            idle_frames: 0,
            size: (0, 0),
            background: None,
        };
        backend.resize(width, height);
        Ok(backend)
    }

    fn enter_surface(&mut self, scene: &mut Scene) -> bool {
        if self.surface.is_none() {
            let (width, height) = self.size;
            let below = Some(self.tree.root());
            match SurfaceBackend::attach(&self.host, below, width, height) {
                Ok(surface) => self.surface = Some(surface),
                Err(_) => return false,
            }
        }
        let Some(surface) = &mut self.surface else {
            return false;
        };
        if surface.begin() != FrameStart::Ready {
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
        self.tree.root().setBounds(self.host.bounds());
        CATransaction::commit();
        if let Some(surface) = &mut self.surface {
            surface.resize(width, height);
        }
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn begin(&mut self) -> FrameStart {
        match (self.active, &mut self.surface) {
            (Path::Surface, Some(surface)) => surface.begin(),
            _ => FrameStart::Ready,
        }
    }

    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        let mut nodes = 0;
        let mut changes = 0_u32;
        for layer in scene.layers_mut() {
            nodes += layer.quads.slots() + layer.glyphs.slots();
            changes = changes
                .saturating_add(layer.quads.take_changes())
                .saturating_add(layer.glyphs.take_changes());
        }

        let wanted = self.policy.choose(nodes, changes);
        if wanted != self.active {
            match wanted {
                Path::Surface if self.enter_surface(scene) => self.active = Path::Surface,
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
                }
                self.tree.sync(scene)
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_scene_starts_on_layers_whatever_it_took_to_build() {
        let mut policy = Policy::default();

        assert_eq!(policy.choose(1_000, 1_000), Path::Layers);
        assert_eq!(policy.choose(1_000, 8), Path::Layers);
    }

    #[test]
    fn a_large_scene_never_becomes_layers() {
        let mut policy = Policy::default();

        assert_eq!(policy.choose(MOST_NODES + 1, 0), Path::Surface);
        for _ in 0..QUIET_FRAMES * 2 {
            assert_eq!(policy.choose(MOST_NODES + 1, 0), Path::Surface);
        }
    }

    #[test]
    fn one_busy_frame_is_not_enough_to_leave_layers() {
        let mut policy = Policy::default();
        policy.choose(500, 500);

        assert_eq!(policy.choose(500, BUSY + 1), Path::Layers);
        assert_eq!(policy.choose(500, 0), Path::Layers);
        for _ in 1..BUSY_FRAMES {
            assert_eq!(policy.choose(500, BUSY + 1), Path::Layers);
        }
        assert_eq!(policy.choose(500, BUSY + 1), Path::Surface);
    }

    #[test]
    fn it_returns_to_layers_only_after_staying_quiet() {
        let mut policy = Policy::default();
        policy.choose(500, 500);
        for _ in 0..BUSY_FRAMES {
            policy.choose(500, BUSY + 1);
        }
        assert_eq!(policy.choose(500, BUSY + 1), Path::Surface);

        for _ in 1..QUIET_FRAMES {
            assert_eq!(policy.choose(500, 0), Path::Surface);
        }
        assert_eq!(
            policy.choose(500, BUSY),
            Path::Surface,
            "the count starts over"
        );
        for _ in 1..QUIET_FRAMES {
            assert_eq!(policy.choose(500, 0), Path::Surface);
        }
        assert_eq!(policy.choose(500, 0), Path::Layers);
    }

    #[test]
    fn a_scene_that_shrinks_a_little_stays_on_metal() {
        let mut policy = Policy::default();
        policy.choose(MOST_NODES + 1, 0);

        for _ in 0..QUIET_FRAMES * 2 {
            assert_eq!(policy.choose(FEW_NODES + 1, 0), Path::Surface);
        }
    }

    #[test]
    fn a_switch_that_could_not_start_is_tried_again_next_frame() {
        let mut policy = Policy::default();
        policy.choose(500, 500);
        for _ in 0..BUSY_FRAMES {
            policy.choose(500, BUSY + 1);
        }

        policy.stay(Path::Layers);

        assert_eq!(policy.choose(500, BUSY + 1), Path::Surface);
    }
}
