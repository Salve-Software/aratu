//! A scene shown with Core Animation.

mod images;
mod layer_nodes;
pub(crate) mod nodes;
pub(crate) mod placement;
mod sight;

use std::rc::Rc;

use aratu_render::{FrameStart, SyncStats, WindowRenderer};
use aratu_scene::{Atlas, Images, Layer, Rect, Rgba, Scene};
use objc2::rc::Retained;
use objc2_core_foundation::{CGRect, CGSize};
use objc2_quartz_core::{CALayer, CATransaction};
use raw_window_handle::RawWindowHandle;

use crate::boxes::ColorCache;
use crate::gpu::Error;
use crate::host::host_layer;
use crate::native_views::SceneView;
use crate::pages::Pages;
use images::ImageSurfaces;
use layer_nodes::{LayerNodes, Resources};
use nodes::ORIGIN;
use sight::EVERYWHERE;

// A frame that writes more than this has enough to do.
const MAX_CALM_WRITES: u32 = 64;
// Some 128 nodes, which take 1 to 2 ms with their commit.
const GROUPS_AHEAD_PER_FRAME: usize = 8;

/// A scene shown as `CALayer`s: one per quad, picture and text run.
pub struct LayerTree {
    root: Retained<CALayer>,
    view: Option<Rc<SceneView>>,
    layers: Vec<LayerNodes>,
    order: Vec<usize>,
    colors: ColorCache,
    pages: Pages,
    images: ImageSurfaces,
    image_removals: u64,
    atlas_generation: u32,
    reveal: bool,
    is_ahead: bool,
}

impl Default for LayerTree {
    fn default() -> Self {
        Self::new()
    }
}

impl LayerTree {
    /// Creates a tree with no native views.
    pub fn new() -> Self {
        let root = CALayer::new();
        root.setAnchorPoint(ORIGIN);
        Self::from_root(root, None)
    }

    /// Creates a tree inside a view that also hosts native views.
    pub fn inside(view: Rc<SceneView>) -> Self {
        Self::from_root(view.layer(), Some(view))
    }

    fn from_root(root: Retained<CALayer>, view: Option<Rc<SceneView>>) -> Self {
        root.setMasksToBounds(true);
        let pages = Pages::new(&root);
        Self {
            root,
            view,
            layers: Vec::new(),
            order: Vec::new(),
            colors: ColorCache::default(),
            pages,
            images: ImageSurfaces::default(),
            image_removals: 0,
            atlas_generation: 0,
            reveal: false,
            is_ahead: true,
        }
    }

    /// Returns the root layer, whose origin must be at the top left.
    pub fn root(&self) -> &CALayer {
        &self.root
    }

    pub fn set_background(&mut self, color: Rgba) {
        self.root.setBackgroundColor(Some(self.colors.get(color)));
    }

    pub(crate) fn resize(&self, bounds: CGRect) {
        match &self.view {
            Some(view) => view.resize(bounds.size),
            None => self.root.setBounds(bounds),
        }
    }

    pub(crate) fn scene_view(&self) -> Option<&Rc<SceneView>> {
        self.view.as_ref()
    }

    pub(crate) fn reveal_on_sync(&mut self) {
        self.reveal = true;
    }

    /// Applies the changes of the scene and marks it clean; `scale` is the number of pixels per
    /// point.
    pub fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        let mut stats = SyncStats::default();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        if std::mem::take(&mut self.reveal) {
            self.root.setHidden(false);
        }
        self.begin_text(&mut scene.atlas);
        let reordered = self.sync_order(scene);
        let (layers, atlas, images) = scene.split_mut();
        self.reload_images(images);

        let screen = self.screen();
        let mut pending_texels = 0;
        for (index, layer) in layers.iter_mut().enumerate() {
            if index == self.layers.len() {
                self.layers.push(LayerNodes::new(&self.root));
                layer.invalidate();
            }
            let mut resources = Resources {
                root: &self.root,
                images,
                surfaces: &mut self.images,
                colors: &mut self.colors,
                screen,
                scale,
            };
            let nodes = &mut self.layers[index];
            nodes.sync(layer, &mut resources, &mut stats);
            pending_texels += (nodes.runs).plan(&mut layer.glyphs, &mut self.pages, scale);
        }
        self.make_ahead(layers, images, screen, scale, &mut stats);
        self.show_text(layers, atlas, scale, pending_texels, &mut stats);
        if reordered {
            for (depth, &index) in self.order.iter().enumerate() {
                self.layers[index].set_depth(depth);
            }
        }
        self.place_native_views(layers, scale);
        CATransaction::commit();
        stats
    }

    fn make_ahead(
        &mut self,
        layers: &[Layer],
        images: &Images,
        screen: Rect,
        scale: f32,
        stats: &mut SyncStats,
    ) {
        let is_calm = stats.writes <= MAX_CALM_WRITES;
        let mut groups_left = if is_calm { GROUPS_AHEAD_PER_FRAME } else { 0 };
        self.is_ahead = true;
        for (nodes, layer) in self.layers.iter_mut().zip(layers) {
            let mut resources = Resources {
                root: &self.root,
                images,
                surfaces: &mut self.images,
                colors: &mut self.colors,
                screen,
                scale,
            };
            self.is_ahead &= nodes.make_ahead(layer, &mut resources, &mut groups_left, stats);
        }
    }

    pub(crate) fn wants_frame(&self) -> bool {
        !self.is_ahead
    }

    fn screen(&self) -> Rect {
        let CGSize { width, height } = self.root.bounds().size;
        if width > 0.0 && height > 0.0 {
            Rect::new(0.0, 0.0, width as f32, height as f32)
        } else {
            EVERYWHERE
        }
    }

    fn begin_text(&mut self, atlas: &mut Atlas) {
        atlas.take_dirty();
        self.pages.begin_sync();
        if atlas.generation() != self.atlas_generation {
            self.atlas_generation = atlas.generation();
            self.pages.forget_glyphs();
        }
    }

    fn sync_order(&mut self, scene: &mut Scene) -> bool {
        scene.take_reorder();
        let order = scene.order().iter().map(|id| id.index());
        let reordered = !order.clone().eq(self.order.iter().copied());
        if reordered {
            self.order.clear();
            self.order.extend(order);
        }
        reordered
    }

    fn reload_images(&mut self, images: &Images) {
        if images.removals() == self.image_removals {
            return;
        }
        self.image_removals = images.removals();
        for layer in &self.layers {
            layer.reload_images(images, &mut self.images);
        }
    }

    fn show_text(
        &mut self,
        layers: &[Layer],
        atlas: &Atlas,
        scale: f32,
        mut pending_texels: u64,
        stats: &mut SyncStats,
    ) {
        let pages = &mut self.pages;
        for (nodes, layer) in self.layers.iter_mut().zip(layers) {
            let glyphs = &layer.glyphs;
            (nodes.runs).show(glyphs, atlas, pages, scale, &mut pending_texels, stats);
        }
        if let Some(closed) = pages.end_sync() {
            for nodes in &mut self.layers {
                nodes.runs.move_off_page(closed, pages);
            }
        }
    }

    fn place_native_views(&self, layers: &[Layer], scale: f32) {
        let Some(view) = self.view.as_ref().filter(|view| !view.is_empty()) else {
            return;
        };
        for (depth, &index) in self.order.iter().enumerate() {
            if let Some(frame) = layers[index].native_view() {
                let track_changed = self.layers[index].track_changed();
                view.place(&frame, &layers[index], depth, track_changed, scale);
            }
        }
    }
}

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
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use aratu_scene::{GlyphStyle, Image, ImageStyle, Placement, QuadStyle, Track};

    use super::nodes::bounds_of;
    use super::*;

    fn write(scene: &mut Scene, layer: aratu_scene::LayerId, text: &str, at: [f32; 2]) {
        for (index, letter) in text.char_indices() {
            if letter == ' ' {
                continue;
            }
            let code = letter as u16;
            let style = GlyphStyle::new(code * 21 % 1000, 0, 20, 24, Rgba::BLACK);
            let x = at[0] + index as f32 * 20.0;
            scene[layer]
                .glyphs
                .insert(Rect::new(x, at[1], 20.0, 24.0), style);
        }
    }

    #[test]
    fn an_empty_layer_is_moved_once_it_holds_something() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let mut tree = LayerTree::new();
        tree.sync(&mut scene, 1.0);
        for down in 1..=3 {
            scene[layer].set_offset([0.0, 10.0 * down as f32]);
            tree.sync(&mut scene, 1.0);
            assert_eq!(tree.layers[0].position(), [0.0, 0.0], "nothing to move");
        }

        let style = QuadStyle::fill(Rgba::BLACK);
        scene[layer]
            .quads
            .insert(Rect::new(0.0, 0.0, 10.0, 10.0), style);
        tree.sync(&mut scene, 1.0);
        assert_eq!(tree.layers[0].position(), [0.0, 30.0]);
    }

    fn long_page(rows: u16) -> (Scene, aratu_scene::LayerId, LayerTree) {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        for row in 0..rows {
            let rect = Rect::new(0.0, 10.0 * f32::from(row), 100.0, 10.0);
            let style = QuadStyle::fill(Rgba::rgb(9, 9, 9));
            scene[layer].quads.insert(rect, style);
        }
        let tree = LayerTree::new();
        tree.resize(bounds_of(Rect::new(0.0, 0.0, 100.0, 200.0)));
        (scene, layer, tree)
    }

    #[test]
    fn a_long_page_has_nodes_for_what_is_in_sight() {
        let (mut scene, layer, mut tree) = long_page(16 * 100);
        tree.sync(&mut scene, 1.0);
        assert_eq!(tree.layers[0].groups_made(), 2, "20 rows and a few more");

        scene[layer].set_offset([0.0, -8_000.0]);
        tree.sync(&mut scene, 1.0);
        assert_eq!(tree.layers[0].groups_made(), 2 + 3, "50 to 52");
    }

    #[test]
    fn what_is_near_is_made_a_few_nodes_a_frame() {
        let (mut scene, layer, mut tree) = long_page(16 * 1_000);
        tree.sync(&mut scene, 1.0);
        let mut frames = 0;
        while tree.wants_frame() {
            let before = tree.layers[0].groups_made();
            tree.sync(&mut scene, 1.0);
            assert!(tree.layers[0].groups_made() <= before + GROUPS_AHEAD_PER_FRAME);
            frames += 1;
            assert!(frames < 10, "it goes on for ever");
        }
        let made = tree.layers[0].groups_made();
        assert_eq!(made, 7, "a thousand points down");

        scene[layer].set_offset([0.0, -100.0]);
        tree.sync(&mut scene, 1.0);
        assert!(!tree.wants_frame() && tree.layers[0].groups_made() == made);
    }

    #[test]
    fn a_page_that_glides_has_nodes_all_along_the_way() {
        let (mut scene, layer, mut tree) = long_page(16 * 100);
        let places = [0.0, -4_800.0].map(|y| Placement {
            offset: [0.0, y],
            ..Placement::default()
        });
        let track = Track::new(Instant::now(), Duration::from_secs(1), places);
        scene.play_track(layer, track);
        tree.sync(&mut scene, 1.0);
        assert!(tree.layers[0].groups_made() >= 5_000 / 160);
    }

    #[test]
    fn a_picture_whose_image_was_removed_before_it_was_shown_is_empty() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let image = Image::new(1, 1, vec![255; 4]).expect("one texel");
        let id = scene.images.insert(image);
        let style = ImageStyle::new(id.slot(), [0, 0, 1, 1]);
        scene.images.remove(id);
        let rect = Rect::new(0.0, 0.0, 8.0, 8.0);
        scene[layer].pictures.insert(rect, style);

        let stats = LayerTree::new().sync(&mut scene, 1.0);

        assert!(stats.writes > 0);
    }

    #[test]
    fn text_takes_a_node_per_run_and_keeps_it_while_the_run_stays() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        scene.atlas = Atlas::new(1024, 256);
        scene.atlas.allocate(1000, 24);
        for (line, y) in ["the crab goes", "sideways   and back", "the crab"]
            .iter()
            .zip([0.0, 60.0, 120.0])
        {
            write(&mut scene, layer, line, [0.0, y]);
        }
        let mut tree = LayerTree::new();

        tree.sync(&mut scene, 1.0);
        assert_eq!(
            tree.layers[0].runs.run_count(),
            4,
            "a wide gap in the second"
        );
        let made = tree.layers[0].runs.node_count();

        let last = scene[layer].glyphs.len() - 1;
        let glyphs = &mut scene[layer].glyphs;
        let id = glyphs.hit_test(145.0, 125.0).expect("the last b");
        glyphs.remove(id);
        let stats = tree.sync(&mut scene, 1.0);
        assert_eq!(scene[layer].glyphs.len(), last);
        assert_eq!(tree.layers[0].runs.run_count(), 4);
        assert_eq!(tree.layers[0].runs.node_count(), made, "no node more");
        assert!(stats.writes <= 3, "one run changed: {}", stats.writes);
    }

    #[test]
    fn an_animated_text_color_keeps_the_same_few_surfaces() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        scene.atlas = Atlas::new(1024, 256);
        let ids: Vec<_> = (0..12_u16)
            .map(|at| {
                let [x, y, w, h] = scene.atlas.allocate(20, 24).expect("room");
                scene.atlas.write([x, y, w, h], &[255; 20 * 24]);
                let rect = Rect::new(f32::from(at) * 20.0, 0.0, 20.0, 24.0);
                let style = GlyphStyle::new(x, y, w, h, Rgba::BLACK);
                scene[layer].glyphs.insert(rect, style)
            })
            .collect();
        let mut tree = LayerTree::new();
        let mut most = 0;

        for step in 0..2_000_u32 {
            let [red, green, ..] = step.to_le_bytes();
            for id in &ids {
                let style = scene[layer].glyphs.style(*id).expect("still there");
                let color = Rgba::rgb(red, green, 90);
                scene[layer]
                    .glyphs
                    .set_style(*id, GlyphStyle { color, ..style });
            }
            tree.sync(&mut scene, 1.0);
            most = most.max(tree.pages.open_texels());
        }

        assert!(most <= 1024 * 256, "{most} texels at most");
        assert!(tree.colors.len() <= 1_024);
    }
}
