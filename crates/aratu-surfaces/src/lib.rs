//! A scene as surfaces of the system's compositor, which moves them without anything being drawn
//! again. The processor draws what is in them (ADR-0078).

mod arrangement;
mod backdrop;
mod buffers;
mod changes;
mod compositor;
mod group;
mod motion;
mod space;
mod tiles;
mod tree;
mod view;

pub use compositor::{Compositor, GroupPlace, TileContent};
pub use tree::{FrameWork, SurfaceTree, tile_size};
