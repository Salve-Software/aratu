//! A scene shown with Core Animation.

mod backend;
mod box_nodes;
pub(crate) mod corners;
pub(crate) mod holder;
pub(crate) mod images;
mod layer_nodes;
mod leeway;
pub(crate) mod need;
pub(crate) mod nodes;
pub(crate) mod placement;
mod scene_layer;
mod shown;
mod sight;
mod stack;

use std::rc::Rc;

use aratu_render::SyncStats;
use aratu_scene::{Atlas, Images, Layer, Rgba, Scene, TexelRegion};
use objc2::rc::Retained;
use objc2_core_foundation::CGRect;
use objc2_quartz_core::{CALayer, CATransaction};

use crate::boxes::ColorCache;
use crate::native_views::SceneView;
use crate::pages::{NewText, Pages};
use images::ImageSurfaces;
use layer_nodes::Resources;
use nodes::ORIGIN;
use scene_layer::SceneLayer;
use shown::Shown;
use sight::Screen;
use stack::Stack;

pub use backend::LayerBackend;

// A frame that writes more than this has enough to do.
const MAX_CALM_WRITES: u32 = 64;
// Some 128 nodes, which take 1 to 2 ms with their commit.
const GROUPS_AHEAD_PER_FRAME: usize = 8;

/// A scene shown as `CALayer`s: one per quad, picture and text run.
pub struct LayerTree {
    root: Retained<CALayer>,
    view: Option<Rc<SceneView>>,
    layers: Vec<SceneLayer>,
    stack: Stack,
    colors: ColorCache,
    pages: Pages,
    images: ImageSurfaces,
    image_removals: u64,
    atlas_generation: u32,
    reveal: bool,
    is_ahead: bool,
    has_levels: bool,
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
            stack: Stack::default(),
            colors: ColorCache::default(),
            pages,
            images: ImageSurfaces::default(),
            image_removals: 0,
            atlas_generation: 0,
            reveal: false,
            is_ahead: true,
            has_levels: false,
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
        let reordered = self.stack.takes_another_order(scene);
        let updates = scene.images.take_updates();
        let (layers, atlas, images, ramps) = scene.split_mut();
        self.reload_images(layers, images, &updates);

        let mut resources = Resources {
            images,
            ramps,
            surfaces: &mut self.images,
            colors: &mut self.colors,
            screen: Screen::of(&self.root),
            scale,
        };
        let mut new_text = NewText::default();
        for (index, layer) in layers.iter_mut().enumerate() {
            if index == self.layers.len() {
                self.layers.push(SceneLayer::default());
                layer.invalidate();
            }
            let shown = &mut self.layers[index];
            new_text.add(shown.sync(layer, &mut resources, &mut self.pages, &mut stats));
        }
        let is_calm = stats.writes <= MAX_CALM_WRITES;
        let mut groups_left = if is_calm { GROUPS_AHEAD_PER_FRAME } else { 0 };
        self.is_ahead = true;
        for (shown, layer) in self.layers.iter_mut().zip(&mut *layers) {
            let (left, pages) = (&mut groups_left, &mut self.pages);
            let (is_done, more) = shown.make_ahead(layer, &mut resources, pages, left, &mut stats);
            self.is_ahead &= is_done;
            new_text.add(more);
        }
        self.show_text(layers, atlas, scale, new_text, &mut stats);
        if reordered || self.layers.iter().any(SceneLayer::is_to_be_stacked) {
            self.stack.arrange(&self.root, &mut self.layers);
        }
        self.place_native_views(layers, scale);
        CATransaction::commit();
        stats
    }

    pub(crate) fn drop_blank(&mut self) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        for shown in &mut self.layers {
            shown.drop_if_blank(&mut self.pages);
        }
        CATransaction::commit();
    }

    pub(crate) fn screen(&self) -> Screen {
        Screen::of(&self.root)
    }

    pub(crate) fn wants_frame(&self) -> bool {
        !self.is_ahead
    }

    fn begin_text(&mut self, atlas: &mut Atlas) {
        atlas.take_dirty();
        self.pages.begin_sync();
        if atlas.generation() != self.atlas_generation {
            self.atlas_generation = atlas.generation();
            self.pages.forget_glyphs();
        }
    }

    fn reload_images(&mut self, layers: &[Layer], images: &Images, updates: &[(u32, TexelRegion)]) {
        if images.removals() == self.image_removals && updates.is_empty() {
            return;
        }
        for (slot, _) in updates {
            self.images.forget(*slot);
        }
        self.image_removals = images.removals();
        for (shown, layer) in self.layers.iter().zip(layers) {
            shown.reload_images(layer, images, &mut self.images);
        }
    }

    fn show_text(
        &mut self,
        layers: &[Layer],
        atlas: &Atlas,
        scale: f32,
        mut new_text: NewText,
        stats: &mut SyncStats,
    ) {
        let pages = &mut self.pages;
        for (shown, layer) in self.layers.iter_mut().zip(layers) {
            if let Some(shown) = &mut shown.shown {
                shown.show_runs(layer, (atlas, scale), pages, &mut new_text, stats);
            }
        }
        if let Some(closed) = pages.end_sync(atlas) {
            let shown = (self.layers.iter_mut()).filter_map(|layer| layer.shown.as_mut());
            for runs in shown.filter_map(Shown::runs) {
                runs.move_off_page(closed, pages);
            }
        }
    }

    fn place_native_views(&mut self, layers: &[Layer], scale: f32) {
        let view = self.view.as_ref().filter(|view| !view.is_empty());
        if view.is_none() && !self.has_levels {
            return;
        }
        let mut level = 0;
        for (place, &index) in self.stack.order().iter().enumerate() {
            let shown = &mut self.layers[index];
            let mask = self.stack.outermost_mask_around(place);
            if let Some(mask) = mask {
                mask.setZPosition(level as f64);
            }
            if let Some(holder) = shown.holder_mut() {
                holder.set_level(if mask.is_some() { 0 } else { level });
            }
            if let Some((view, frame)) = view.zip(layers[index].native_view()) {
                view.place(
                    &frame,
                    &layers[index],
                    level + 1,
                    shown.track_changed,
                    scale,
                );
                level += 2;
            }
        }
        if let Some(view) = view {
            view.place_groups();
        }
        self.has_levels = level > 0;
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use aratu_scene::{
        GlyphStyle, Image, ImageStyle, Placement, QuadStyle, Rect, Track, Transform,
    };
    use objc2_foundation::NSArray;

    use super::layer_nodes::LayerNodes;
    use super::nodes::bounds_of;
    use super::*;
    use crate::runs::Runs;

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
            assert!(tree.layers[0].shown.is_none(), "nothing to move");
        }

        let style = QuadStyle::fill(Rgba::BLACK);
        scene[layer]
            .quads
            .insert(Rect::new(0.0, 0.0, 10.0, 10.0), style);
        tree.sync(&mut scene, 1.0);
        let shown = tree.layers[0].shown.as_ref().expect("a box to show");
        assert_eq!(shown.holder.position(), [0.0, 30.0]);
    }

    #[test]
    fn a_box_that_is_turned_has_smooth_edges() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let style = QuadStyle::fill(Rgba::BLACK);
        let rect = Rect::new(0.0, 0.0, 40.0, 20.0);
        scene[layer].quads.insert(rect, style);
        let mut tree = LayerTree::new();
        tree.sync(&mut scene, 1.0);
        let is_smooth = |tree: &LayerTree, slot: usize| {
            let shown = tree.layers[0].shown.as_ref().expect("boxes");
            let first = shown.first_box().filter(|_| slot == 0);
            let node = first.or_else(|| shown.nodes()?.box_at(slot));
            node.expect("a box").layer.allowsEdgeAntialiasing()
        };
        scene[layer].set_transform(Transform::around([20.0, 10.0], 1.0, 0.2));
        tree.sync(&mut scene, 1.0);
        assert!(is_smooth(&tree, 0));
        scene[layer].quads.insert(rect, style);
        tree.sync(&mut scene, 1.0);
        assert!(is_smooth(&tree, 0) && is_smooth(&tree, 1));
    }

    fn groups_made(tree: &LayerTree) -> usize {
        let nodes = tree.layers[0].shown.as_ref().and_then(Shown::nodes);
        nodes.map_or(0, LayerNodes::groups_made)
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
        assert_eq!(groups_made(&tree), 2, "20 rows and a few more");

        scene[layer].set_offset([0.0, -8_000.0]);
        tree.sync(&mut scene, 1.0);
        assert_eq!(groups_made(&tree), 2 + 3, "50 to 52");
    }

    #[test]
    fn what_is_near_is_made_a_few_nodes_a_frame() {
        let (mut scene, layer, mut tree) = long_page(16 * 1_000);
        tree.sync(&mut scene, 1.0);
        let mut frames = 0;
        while tree.wants_frame() {
            let before = groups_made(&tree);
            tree.sync(&mut scene, 1.0);
            assert!(groups_made(&tree) <= before + GROUPS_AHEAD_PER_FRAME);
            frames += 1;
            assert!(frames < 10, "it goes on for ever");
        }
        let made = groups_made(&tree);
        assert_eq!(made, 7, "a thousand points down");

        scene[layer].set_offset([0.0, -100.0]);
        tree.sync(&mut scene, 1.0);
        assert!(!tree.wants_frame() && groups_made(&tree) == made);
    }

    fn cards(count: u16) -> (Scene, Vec<aratu_scene::LayerId>, LayerTree) {
        let mut scene = Scene::new();
        let place = |scene: &mut Scene| {
            let layer = scene.push_layer();
            scene[layer].set_clip(Some(Rect::new(0.0, 0.0, 100.0, 200.0).into()));
            layer
        };
        let layers: Vec<_> = (0..count).map(|_| place(&mut scene)).collect();
        for (row, layer) in (0..count).zip(&layers) {
            let rect = Rect::new(0.0, 100.0 * f32::from(row), 100.0, 90.0);
            let style = QuadStyle::fill(Rgba::rgb(9, 9, 9));
            scene[*layer].quads.insert(rect, style);
        }
        let tree = LayerTree::new();
        tree.resize(bounds_of(Rect::new(0.0, 0.0, 100.0, 200.0)));
        (scene, layers, tree)
    }

    fn shown(tree: &LayerTree) -> Vec<usize> {
        let layers = tree.layers.iter().enumerate();
        let shown = layers.filter(|(_, layer)| layer.shown.is_some());
        shown.map(|(at, _)| at).collect()
    }

    fn sublayers(tree: &LayerTree) -> usize {
        // SAFETY: nothing changes the layers while they are counted.
        let all = unsafe { tree.root().sublayers() };
        all.map_or(0, |all| all.len())
    }

    fn all_under(layer: &CALayer) -> usize {
        // SAFETY: nothing changes the layers while they are counted.
        let inside = unsafe { layer.sublayers() };
        let each = |inside: Retained<NSArray<CALayer>>| {
            (inside.iter()).map(|layer| 1 + all_under(&layer)).sum()
        };
        inside.map_or(0, each)
    }

    #[test]
    fn a_box_alone_in_its_layer_takes_a_single_node() {
        let mut scene = Scene::new();
        let mut tree = LayerTree::new();
        tree.sync(&mut scene, 1.0);
        let before = all_under(tree.root());
        let layer = scene.push_layer();
        let style = QuadStyle::fill(Rgba::BLACK);
        for (x, nodes) in [(0.0, 1), (20.0, 3)] {
            let quads = &mut scene[layer].quads;
            quads.insert(Rect::new(x, 0.0, 10.0, 10.0), style);
            tree.sync(&mut scene, 1.0);
            assert_eq!(all_under(tree.root()) - before, nodes);
        }
    }

    #[test]
    fn only_what_there_is_much_of_is_in_groups() {
        let (mut scene, layer, mut tree) = long_page(16);
        let image = Image::new(1, 1, vec![255; 4]).expect("one texel");
        let id = scene.images.insert(image);
        let picture = ImageStyle::new(id.slot(), [0, 0, 1, 1]);
        let small = Rect::new(0.0, 0.0, 8.0, 8.0);
        scene[layer].pictures.insert(small, picture);
        scene.atlas = Atlas::new(1024, 256);
        scene.atlas.allocate(1000, 24);
        let write_lines = |scene: &mut Scene, lines: std::ops::Range<u8>| {
            for line in lines {
                write(scene, layer, "crab", [0.0, 10.0 * f32::from(line)]);
            }
        };
        write_lines(&mut scene, 0..16);
        let empty = all_under(LayerTree::new().root());
        tree.sync(&mut scene, 1.0);
        let nodes = 16 + 1 + 16;
        assert_eq!(all_under(tree.root()), empty + 1 + nodes, "a container");

        let style = QuadStyle::fill(Rgba::WHITE);
        scene[layer].quads.insert(small, style);
        write_lines(&mut scene, 16..17);
        tree.sync(&mut scene, 1.0);
        let all = all_under(tree.root());
        assert_eq!(all, empty + 3 + nodes + 2, "and two groups");
    }

    #[test]
    fn a_layer_is_in_core_animation_while_it_is_near_the_screen() {
        let (mut scene, layers, mut tree) = cards(100);
        let before = sublayers(&tree);
        tree.sync(&mut scene, 1.0);
        assert_eq!(
            shown(&tree),
            [0, 1, 2, 3],
            "two in sight, and a screen more"
        );
        assert_eq!(sublayers(&tree), before + 4, "nothing for the others");

        for layer in &layers {
            scene[*layer].set_offset([0.0, -5_000.0]);
        }
        tree.sync(&mut scene, 1.0);
        assert_eq!(
            shown(&tree),
            [48, 49, 50, 51, 52, 53],
            "the others were let go"
        );
    }

    fn stacked(tree: &LayerTree) -> Vec<usize> {
        // SAFETY: nothing changes the layers while they are read.
        let all = unsafe { tree.root().sublayers() }.expect("the layers");
        let index_of = |node: Retained<CALayer>| {
            tree.layers.iter().position(|layer| {
                let holder = layer.shown.as_ref().map(|shown| &shown.holder);
                holder.is_some_and(|holder| *holder.outermost() == *node)
            })
        };
        all.iter().filter_map(index_of).collect()
    }

    #[test]
    fn layers_are_in_the_order_of_the_scene_whatever_happens_to_it() {
        let (mut scene, mut layers, mut tree) = cards(6);
        let mut seed = 7_usize;
        let mut below = |many: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 2_147_483_648;
            (seed >> 8) % many
        };
        for step in 0..400 {
            let at = below(layers.len());
            match below(5) {
                0 if layers.len() < 12 => {
                    let new = scene.insert_layer(Some(layers[at]));
                    let style = QuadStyle::fill(Rgba::BLACK);
                    let rect = Rect::new(10.0, 10.0, 50.0, 50.0);
                    scene[new].quads.insert(rect, style);
                    layers.push(new);
                }
                1 if layers.len() > 3 => scene.remove_layer(layers.swap_remove(at)),
                2 => {
                    let order = scene.order().iter();
                    let mut among: Vec<_> = order.map(|layer| vec![*layer]).collect();
                    among.swap(below(layers.len()), below(layers.len()));
                    scene.arrange(&among);
                }
                3 => {
                    let clip = Rect::new(0.0, 0.0, 90.0, 150.0);
                    scene[layers[at]].set_clip((below(2) == 0).then_some(clip.into()));
                }
                _ => scene[layers[at]].set_offset([0.0, -50.0 * below(4) as f32]),
            }
            if below(3) > 0 {
                continue;
            }
            tree.sync(&mut scene, 1.0);
            let shown = shown(&tree);
            let order = scene.order().iter().map(|layer| layer.index());
            let expected: Vec<usize> = order.filter(|layer| shown.contains(layer)).collect();
            let mut stacked = stacked(&tree);
            stacked.retain(|layer| expected.contains(layer));
            assert_eq!(stacked, expected, "step {step}");
        }
    }

    #[test]
    fn a_layer_changed_out_of_sight_comes_as_it_is_then() {
        let (mut scene, layers, mut tree) = cards(30);
        tree.sync(&mut scene, 1.0);
        let last = layers[29];
        let [_, moved] = [50.0, 60.0].map(|x| {
            let rect = Rect::new(x, 2_900.0, 40.0, 90.0);
            let style = QuadStyle::fill(Rgba::WHITE);
            let quad = scene[last].quads.insert(rect, style);
            tree.sync(&mut scene, 1.0);
            quad
        });
        scene[last].quads.set_position(moved, 5.0, 2_910.0);
        scene[last].set_opacity(0.5);
        tree.sync(&mut scene, 1.0);
        assert!(!scene.is_dirty(), "though nothing of it was shown");
        for layer in &layers {
            scene[*layer].set_offset([0.0, -2_800.0]);
        }
        tree.sync(&mut scene, 1.0);
        let shown = tree.layers[29].shown.as_ref().expect("in sight now");
        assert_eq!(shown.holder.position(), [0.0, -2_800.0]);
        assert_eq!(
            shown.nodes().expect("three boxes").places(),
            [[0.0, 2_900.0], [50.0, 2_900.0], [5.0, 2_910.0]]
        );
    }

    #[test]
    fn an_empty_layer_keeps_its_nodes_until_the_app_rests() {
        let (mut scene, layers, mut tree) = cards(2);
        let before = sublayers(&tree);
        tree.sync(&mut scene, 1.0);
        for layer in layers {
            scene.remove_layer(layer);
        }
        tree.sync(&mut scene, 1.0);
        assert_eq!(shown(&tree), [0, 1], "what comes next may use them");
        tree.drop_blank();
        assert_eq!(shown(&tree), [0; 0]);
        assert_eq!(sublayers(&tree), before);
    }

    #[test]
    fn a_square_box_in_the_place_of_a_round_one_is_square() {
        let (mut scene, _, mut tree) = cards(0);
        let radius = |tree: &LayerTree| {
            let shown = tree.layers[0].shown.as_ref().expect("a box to show");
            let node = shown.first_box().expect("a box to show");
            node.layer.cornerRadius()
        };
        let rect = Rect::new(0.0, 0.0, 50.0, 50.0);
        let square = QuadStyle::fill(Rgba::BLACK);
        let layer = scene.push_layer();
        scene[layer].quads.insert(rect, square.radius(3.0));
        tree.sync(&mut scene, 1.0);
        assert_eq!(radius(&tree), 3.0);

        scene.remove_layer(layer);
        tree.sync(&mut scene, 1.0);
        let layer = scene.push_layer();
        let quad = scene[layer].quads.insert(Rect::default(), square);
        tree.sync(&mut scene, 1.0);
        scene[layer].quads.set_rect(quad, rect);
        tree.sync(&mut scene, 1.0);
        assert_eq!(radius(&tree), 0.0);
    }

    #[test]
    fn boxes_far_behind_are_let_go() {
        let (mut scene, layer, mut tree) = long_page(16 * 1_000);
        let mut most = 0;
        for step in 0..600_u16 {
            scene[layer].set_offset([0.0, -100.0 * f32::from(step)]);
            tree.sync(&mut scene, 1.0);
            most = most.max(groups_made(&tree));
        }
        assert!((8..=16).contains(&most), "{most} groups of 160 points");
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
        assert!(groups_made(&tree) >= 5_000 / 160);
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
    fn a_picture_in_the_place_of_one_that_left_has_its_own_image() {
        for rows in [0, 1] {
            let (mut scene, layer, mut tree) = long_page(rows);
            for time in 0..3 {
                let image = Image::new(1, 1, vec![255; 4]).expect("one texel");
                let id = scene.images.insert(image);
                let style = ImageStyle::new(id.slot(), [0, 0, 1, 1]);
                let rect = Rect::new(0.0, 0.0, 8.0, 8.0);
                let picture = scene[layer].pictures.insert(rect, style);
                tree.sync(&mut scene, 1.0);
                let nodes = tree.layers[0].shown.as_ref().and_then(Shown::nodes);
                let node = nodes.and_then(|nodes| nodes.picture_at(0));
                let has_image = node.is_some_and(|node| ImageSurfaces::is_any_on(&node.layer));
                assert!(has_image, "{time}, beside {rows} boxes");
                scene[layer].pictures.remove(picture);
                scene.images.remove(id);
                tree.sync(&mut scene, 1.0);
            }
        }
    }

    fn runs(tree: &LayerTree) -> &Runs {
        let shown = tree.layers[0].shown.as_ref().expect("text to show");
        &shown.nodes().expect("text to show").runs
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
        assert_eq!(runs(&tree).run_count(), 4, "a wide gap in the second");
        let made = runs(&tree).node_count();

        let last = scene[layer].glyphs.len() - 1;
        let glyphs = &mut scene[layer].glyphs;
        let id = glyphs.hit_test(145.0, 125.0).expect("the last b");
        glyphs.remove(id);
        let stats = tree.sync(&mut scene, 1.0);
        assert_eq!(scene[layer].glyphs.len(), last);
        assert_eq!(runs(&tree).run_count(), 4);
        assert_eq!(runs(&tree).node_count(), made, "no node more");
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
