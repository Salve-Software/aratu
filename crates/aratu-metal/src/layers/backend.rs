//! A window whose renderer is a tree of layers.

use std::rc::Rc;

use aratu_render::{FrameStart, SyncStats, WindowRenderer};
use aratu_scene::{Rgba, Scene};
use objc2::rc::Retained;
use objc2_quartz_core::{CALayer, CATransaction};
use raw_window_handle::RawWindowHandle;

use super::LayerTree;
use crate::gpu::Error;
use crate::host::host_layer;
use crate::native_views::SceneView;
use crate::shapes;

/// Shows the scene with Core Animation, without using the GPU from this process.
pub struct LayerBackend {
    host: Retained<CALayer>,
    tree: LayerTree,
    size: (u32, u32),
    background: Option<Rgba>,
}

impl LayerBackend {
    pub fn new(window: RawWindowHandle, width: u32, height: u32) -> Result<Self, Error> {
        let host = host_layer(window)?;
        let tree = LayerTree::inside(SceneView::new(window)?);
        let mut backend = Self {
            host,
            tree,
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
}

impl WindowRenderer for LayerBackend {
    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.size {
            return;
        }
        self.size = (width, height);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.tree.resize(self.host.bounds());
        CATransaction::commit();
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn begin_frame(&mut self) -> FrameStart {
        FrameStart::Ready
    }

    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        shapes::ARE_DRAWN.set(true);
        self.tree.sync(scene, scale)
    }

    fn plays_tracks(&self) -> bool {
        true
    }

    fn wants_frame(&self) -> bool {
        self.tree.wants_frame()
    }

    fn follows_animations(&self) -> bool {
        true
    }

    fn render(&mut self, clear: Rgba) -> u32 {
        if self.background != Some(clear) {
            self.background = Some(clear);
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            self.tree.set_background(clear);
            CATransaction::commit();
        }
        0
    }

    fn present(&mut self) {}

    fn enter_idle(&mut self) -> bool {
        self.tree.drop_blank();
        false
    }

    fn free_memory(&mut self) {
        self.tree.drop_blank();
    }
}
