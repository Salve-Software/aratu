use aratu_scene::{Layer, Scene};

use super::labels::Label;
use super::with;

#[derive(Clone, Copy, Debug)]
pub(crate) struct MemoryUse {
    pub(crate) nodes: usize,
    pub(crate) labels: usize,
    pub(crate) columns: usize,
    pub(crate) label_bytes: usize,
    pub(crate) layer_bytes: usize,
}

fn bytes<T>(column: &Vec<T>) -> usize {
    column.capacity() * size_of::<T>()
}

pub(crate) fn nodes_in_use() -> usize {
    with(|host| host.nodes.frames.len() - host.nodes.free.len())
}

pub(crate) fn memory_use(scene: &Scene) -> MemoryUse {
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
            + bytes(&host.nodes.sources)
            + bytes(&host.drafts.states)
            + host.nodes.free.capacity() * size_of::<usize>();
        let labels = host.labels.all.iter().flatten();
        MemoryUse {
            nodes: host.nodes.frames.len(),
            labels: host.labels.all.len(),
            columns,
            label_bytes: bytes(&host.labels.all) + labels.map(Label::byte_size).sum::<usize>(),
            layer_bytes: scene.layers().iter().map(Layer::bytes).sum(),
        }
    })
}
