use std::mem::offset_of;

use aratu_scene::{Layer, Scene};

use super::labels::Label;
use super::{Host, read};

#[derive(Clone, Copy, Debug)]
pub(crate) struct MemoryUse {
    pub(crate) nodes: usize,
    pub(crate) labels: usize,
    pub(crate) panes: usize,
    pub(crate) columns: usize,
    pub(crate) label_bytes: usize,
    pub(crate) layer_bytes: usize,
}

fn bytes<T>(column: &Vec<T>) -> usize {
    column.capacity() * size_of::<T>()
}

pub(crate) fn nodes_in_use() -> usize {
    read(|host| host.nodes.count - host.nodes.free.len())
}

pub(crate) fn memory_use(scene: &Scene) -> MemoryUse {
    read(|host| {
        let columns = host.nodes.tree.bytes()
            + bytes(&host.nodes.frames)
            + bytes(&host.nodes.lifts)
            + bytes(&host.nodes.noted)
            + bytes(&host.nodes.touched)
            + bytes(&host.nodes.reach)
            + bytes(&host.boxes.styles)
            + bytes(&host.boxes.quads)
            + host.boxes.decorations.bytes()
            + host.labels.of_node.bytes()
            + host.pictures.of_node.bytes()
            + host.panes.of_node.bytes()
            + host.panes.moved.bytes()
            + bytes(&host.nodes.generations)
            + bytes(&host.nodes.sources)
            + host.drafts.bytes()
            + host.nodes.free.bytes();
        let labels = host.labels.all.iter().flatten();
        MemoryUse {
            nodes: host.nodes.count,
            labels: host.labels.all.len(),
            panes: host.panes.all.len(),
            columns,
            label_bytes: bytes(&host.labels.all) + labels.map(Label::byte_size).sum::<usize>(),
            layer_bytes: scene.layers().iter().map(Layer::bytes).sum(),
        }
    })
}

#[test]
fn one_instruction_reads_any_byte_that_a_frame_needs() {
    let begins_after = offset_of!(Host, pictures);
    assert!(begins_after <= 4_096, "{begins_after} bytes come before");
}
