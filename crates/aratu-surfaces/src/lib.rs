//! A scene as surfaces of the system's compositor, which moves them without anything being drawn
//! again. The processor draws what is in them (ADR-0078).

mod arrangement;
mod changes;
mod compositor;
mod motion;
mod tiles;
mod tree;

pub use compositor::{Compositor, GroupPlace, TileContent};
pub use tree::{FrameWork, SurfaceTree};
