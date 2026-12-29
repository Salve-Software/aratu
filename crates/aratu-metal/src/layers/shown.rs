//! What Core Animation shows of a layer of the scene: one node where the layer is a single box, or
//! a container with a node for each thing in it.

use aratu_render::SyncStats;
use aratu_scene::{Atlas, Images, Layer, Placement, QuadStyle, Rect};

use super::holder::{Holder, PlaceChange};
use super::images::ImageSurfaces;
use super::layer_nodes::{LayerNodes, Resources};
use super::nodes::{Node, new_node, stretched};
use super::sight::EVERYWHERE;
use crate::boxes;
use crate::boxes::gradients::is_gradient;
use crate::pages::{NewText, Pages};
use crate::runs::Runs;

pub(super) struct Shown {
    pub(super) holder: Holder,
    content: Content,
}

enum Content {
    Box(Node<QuadStyle>),
    Nodes(Box<LayerNodes>),
}

fn is_one_box(layer: &Layer) -> bool {
    let is_alone = layer.quads.slots() <= 1 && layer.pictures.is_empty() && layer.glyphs.is_empty();
    let is_plain = !layer.quads.styles().first().is_some_and(is_gradient);
    is_alone && is_plain && layer.shapes().is_none()
}

fn first_rect(layer: &Layer) -> Rect {
    layer.quads.rects().first().copied().unwrap_or_default()
}

impl Shown {
    pub(super) fn new(layer: &Layer, place: &Placement) -> Self {
        let (container, content) = if is_one_box(layer) {
            let node = Node::hidden();
            (node.layer.clone(), Content::Box(node))
        } else {
            let container = new_node();
            let nodes = LayerNodes::new(&container);
            (container, Content::Nodes(Box::new(nodes)))
        };
        let mut holder = Holder::new(container);
        holder.put(place);
        Self { holder, content }
    }

    pub(super) fn sync(
        &mut self,
        layer: &mut Layer,
        before: &Placement,
        (has_new_content, mut track_changed): (bool, bool),
        resources: &mut Resources<'_>,
        stats: &mut SyncStats,
    ) {
        let shapes_changed = layer.take_shapes_change();
        let has_more = has_new_content || track_changed || shapes_changed;
        if has_more && matches!(self.content, Content::Box(_)) && !is_one_box(layer) {
            self.make_room(before);
            track_changed |= layer.track().is_some();
        }
        let corner = match &self.content {
            Content::Box(_) if has_new_content => {
                let rect = first_rect(layer);
                [rect.x, rect.y]
            }
            Content::Box(_) => self.holder.corner(),
            Content::Nodes(_) => [0.0, 0.0],
        };
        let change = (self.holder).sync(layer, corner, track_changed, resources, stats);
        let PlaceChange {
            is_stretched, lift, ..
        } = change;
        if let (Content::Box(node), true) = (&self.content, change.begins_to_turn) {
            node.layer.setAllowsEdgeAntialiasing(true);
        }
        match &mut self.content {
            Content::Box(node) if has_new_content || is_stretched || layer.quads.is_empty() => {
                let (rect, mut paints) = (first_rect(layer), resources.paints());
                node.set_size(stretched(rect, layer.stretch()), lift, &mut paints, stats);
                if let Some(style) = layer.quads.styles().first() {
                    node.set_style(style, &mut paints, stats);
                }
                layer.forget_changes();
            }
            Content::Box(_) => {}
            Content::Nodes(nodes) => {
                nodes.sync(layer, &change, has_new_content, resources, stats);
                nodes.follow_shapes(layer, track_changed || shapes_changed, resources);
            }
        }
        if track_changed && let Some(along) = self.holder.follow_stretch(layer, resources.scale) {
            match &mut self.content {
                Content::Box(node) => {
                    node.animate_stretch(first_rect(layer), along, boxes::animate_size);
                }
                Content::Nodes(nodes) => {
                    nodes.animate_stretch(layer, along, resources.surfaces);
                }
            }
        }
    }

    // The box is the first of the nodes from now on, in a container that takes its place.
    fn make_room(&mut self, place: &Placement) {
        let container = self.holder.insert_container(place);
        let nodes = Content::Nodes(Box::new(LayerNodes::new(&container)));
        if let (Content::Box(node), Content::Nodes(nodes)) = (
            std::mem::replace(&mut self.content, nodes),
            &mut self.content,
        ) {
            nodes.adopt(node, self.holder.has_turned);
        }
    }

    pub(super) fn runs(&mut self) -> Option<&mut Runs> {
        match &mut self.content {
            Content::Box(_) => None,
            Content::Nodes(nodes) => Some(&mut nodes.runs),
        }
    }

    pub(super) fn show_runs(
        &mut self,
        layer: &Layer,
        from: (&Atlas, f32),
        pages: &mut Pages,
        new: &mut NewText,
        stats: &mut SyncStats,
    ) {
        if let Content::Nodes(nodes) = &mut self.content {
            nodes.show_runs(layer, from, pages, new, stats);
        }
    }

    // Returns whether all that is near was made.
    pub(super) fn make_ahead(
        &mut self,
        layer: &Layer,
        resources: &mut Resources<'_>,
        groups_left: &mut usize,
        stats: &mut SyncStats,
    ) -> bool {
        match &mut self.content {
            Content::Box(_) => true,
            Content::Nodes(nodes) => nodes.make_ahead(layer, resources, groups_left, stats),
        }
    }

    pub(super) fn made_part(&self) -> Option<Rect> {
        match &self.content {
            Content::Box(_) => Some(EVERYWHERE),
            Content::Nodes(nodes) => nodes.made_part(),
        }
    }

    pub(super) fn leave(mut self, pages: &mut Pages) {
        if let Some(runs) = self.runs() {
            runs.release_all(pages);
        }
        self.holder.leave();
    }

    pub(super) fn reload_images(
        &self,
        stretch: [f32; 2],
        images: &Images,
        surfaces: &mut ImageSurfaces,
    ) {
        if let Content::Nodes(nodes) = &self.content {
            nodes.reload_images(stretch, images, surfaces);
        }
    }
}

#[cfg(test)]
impl Shown {
    pub(super) fn nodes(&self) -> Option<&LayerNodes> {
        match &self.content {
            Content::Box(_) => None,
            Content::Nodes(nodes) => Some(nodes),
        }
    }

    pub(super) fn first_box(&self) -> Option<&Node<QuadStyle>> {
        match &self.content {
            Content::Box(node) => Some(node),
            Content::Nodes(nodes) => nodes.box_at(0),
        }
    }
}
