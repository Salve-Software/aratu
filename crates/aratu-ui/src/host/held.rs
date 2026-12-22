//! What the host and the scene hold on to, for tests that measure it.

use aratu_scene::{Layer, Scene};

use super::labels::Label;
use super::with;

/// Node and label slots, and the bytes the host's columns, its labels and the layers keep.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Held {
    pub(crate) nodes: usize,
    pub(crate) labels: usize,
    pub(crate) columns: usize,
    pub(crate) label_bytes: usize,
    pub(crate) layer_bytes: usize,
}

/// Bytes a column holds on to, in use or not.
fn bytes<T>(column: &Vec<T>) -> usize {
    column.capacity() * size_of::<T>()
}

/// What is held now.
pub(crate) fn held(scene: &Scene) -> Held {
    with(|host| {
        let columns = host.nodes.tree.bytes()
            + bytes(&host.nodes.frames)
            + bytes(&host.nodes.lifts)
            + bytes(&host.nodes.noted)
            + bytes(&host.nodes.touched)
            + bytes(&host.nodes.resized)
            + bytes(&host.boxes.styles)
            + bytes(&host.boxes.quads)
            + bytes(&host.labels.of_node)
            + bytes(&host.pictures.of_node)
            + bytes(&host.panes.of_node)
            + bytes(&host.panes.moved)
            + bytes(&host.nodes.generations)
            + host.nodes.free.capacity() * size_of::<usize>();
        let labels = host.labels.all.iter().flatten();
        Held {
            nodes: host.nodes.frames.len(),
            labels: host.labels.all.len(),
            columns,
            label_bytes: bytes(&host.labels.all) + labels.map(Label::bytes).sum::<usize>(),
            layer_bytes: scene.layers().iter().map(Layer::bytes).sum(),
        }
    })
}
