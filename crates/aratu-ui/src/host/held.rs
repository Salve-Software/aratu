//! What the host and the scene hold on to, for tests that measure it.

use aratu_scene::{Layer, Scene};

use super::{Label, with};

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
        let columns = bytes(&host.layout_nodes)
            + bytes(&host.parents)
            + bytes(&host.first_child)
            + bytes(&host.next_sibling)
            + bytes(&host.frames)
            + bytes(&host.lifts)
            + bytes(&host.touched)
            + bytes(&host.resized)
            + bytes(&host.styles)
            + bytes(&host.quads)
            + bytes(&host.label_of)
            + bytes(&host.picture_of)
            + bytes(&host.pane_of)
            + bytes(&host.moved_of)
            + bytes(&host.generations)
            + host.free_nodes.capacity() * size_of::<usize>();
        let labels = host.labels.iter().flatten();
        Held {
            nodes: host.layout_nodes.len(),
            labels: host.labels.len(),
            columns,
            label_bytes: bytes(&host.labels) + labels.map(Label::bytes).sum::<usize>(),
            layer_bytes: scene.layers().iter().map(Layer::bytes).sum(),
        }
    })
}
