//! A layer of the scene, whose nodes are there while something of it is near sight.

use aratu_render::SyncStats;
use aratu_scene::{Images, Layer, Placement, Rect};
use objc2_quartz_core::CALayer;

use super::images::ImageSurfaces;
use super::layer_nodes::{AHEAD, KEPT, LayerNodes, NEAR, Resources};
use super::sight::{Screen, content_of, is_content_in, is_transparent};
use crate::pages::Pages;

#[derive(Default)]
pub(super) struct SceneLayer {
    pub(super) nodes: Option<LayerNodes>,
    content: Rect,
    placed: Option<Placement>,
    is_blank: bool,
    depth: usize,
    pub(super) track_changed: bool,
}

impl SceneLayer {
    // Returns how many texels its new text takes.
    pub(super) fn sync(
        &mut self,
        layer: &mut Layer,
        resources: &mut Resources<'_>,
        pages: &mut Pages,
        stats: &mut SyncStats,
    ) -> u64 {
        self.track_changed = layer.take_track_change();
        let was_blank = std::mem::replace(&mut self.is_blank, is_bare(layer));
        if self.is_blank {
            self.placed = None;
            if !was_blank {
                self.sync_nodes(layer, resources, pages, stats);
            }
            layer.forget_changes();
            return 0;
        }
        let Layer {
            quads,
            pictures,
            glyphs,
            ..
        } = &*layer;
        if was_blank || quads.is_dirty() || pictures.is_dirty() || glyphs.is_dirty() {
            self.content = content_of(layer);
        }
        if was_blank && let Some(nodes) = &mut self.nodes {
            nodes.put(&layer.placement(), resources.root);
            self.renew(layer);
        }
        self.follow_sight(layer, resources, pages);
        self.placed = Some(layer.placement());
        self.sync_nodes(layer, resources, pages, stats)
    }

    fn sync_nodes(
        &mut self,
        layer: &mut Layer,
        resources: &mut Resources<'_>,
        pages: &mut Pages,
        stats: &mut SyncStats,
    ) -> u64 {
        let Some(nodes) = &mut self.nodes else {
            layer.forget_changes();
            return 0;
        };
        nodes.sync(layer, self.track_changed, resources, stats);
        nodes.runs.plan(&mut layer.glyphs, pages, resources.scale)
    }

    fn renew(&mut self, layer: &mut Layer) {
        layer.invalidate();
        self.track_changed = layer.take_track_change();
    }

    fn follow_sight(
        &mut self,
        layer: &mut Layer,
        resources: &mut Resources<'_>,
        pages: &mut Pages,
    ) {
        let screen = &resources.screen;
        if self.nodes.is_none() {
            if self.is_within(NEAR, layer, screen) {
                self.make(layer, resources.root);
            }
        } else if !self.is_kept(layer, screen)
            && let Some(nodes) = self.nodes.take()
        {
            nodes.leave(pages);
        }
    }

    fn is_kept(&self, layer: &Layer, screen: &Screen) -> bool {
        let area = screen.part_of(layer, KEPT);
        area.is_some_and(|area| is_content_in(self.content, layer, area))
    }

    fn is_within(&self, around: f32, layer: &Layer, screen: &Screen) -> bool {
        let area = screen.part_of(layer, around);
        area.is_some_and(|area| is_content_in(self.content, layer, area))
            && !is_transparent(layer, screen.now)
    }

    fn make(&mut self, layer: &mut Layer, root: &CALayer) {
        let mut nodes = LayerNodes::new();
        nodes.put(&self.placed.unwrap_or(layer.placement()), root);
        self.nodes = Some(nodes);
        self.renew(layer);
    }

    // Returns whether all that is near was made, and how many texels its new text takes.
    pub(super) fn make_ahead(
        &mut self,
        layer: &mut Layer,
        resources: &mut Resources<'_>,
        pages: &mut Pages,
        groups_left: &mut usize,
        stats: &mut SyncStats,
    ) -> (bool, u64) {
        let mut texels = 0;
        if self.is_blank {
            return (true, texels);
        }
        if self.nodes.is_none() {
            if !self.is_within(AHEAD[0], layer, &resources.screen) {
                return (true, texels);
            }
            if *groups_left == 0 {
                return (false, texels);
            }
            *groups_left -= 1;
            self.make(layer, resources.root);
            texels = self.sync_nodes(layer, resources, pages, stats);
        }
        let Some(nodes) = &mut self.nodes else {
            return (true, texels);
        };
        let is_done = nodes.make_ahead(layer, resources, groups_left, stats);
        (is_done, texels)
    }

    pub(super) fn set_depth(&mut self, depth: usize) {
        if std::mem::replace(&mut self.depth, depth) != depth
            && let Some(nodes) = &self.nodes
        {
            nodes.set_depth(depth);
        }
    }

    pub(super) fn hang(&mut self, root: &CALayer) {
        if let Some(nodes) = &mut self.nodes {
            nodes.hang(root, self.depth);
        }
    }

    pub(super) fn drop_if_blank(&mut self, pages: &mut Pages) {
        if self.is_blank
            && let Some(nodes) = self.nodes.take()
        {
            nodes.leave(pages);
        }
    }

    pub(super) fn reload_images(&self, images: &Images, surfaces: &mut ImageSurfaces) {
        if let Some(nodes) = &self.nodes {
            nodes.reload_images(images, surfaces);
        }
    }
}

fn is_bare(layer: &Layer) -> bool {
    layer.quads.is_empty() && layer.pictures.is_empty() && layer.glyphs.is_empty()
}
