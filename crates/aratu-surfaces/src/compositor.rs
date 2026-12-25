//! What a system has to do for the surfaces of an app.

use aratu_raster::{Area, Surface};
use aratu_scene::Rgba;

use crate::errand::Errand;

/// The compositor of a system. What it is told shows on the screen after a `commit`, all at once.
pub trait Compositor {
    type Error;
    /// Tiles that move, fade and are cut together.
    type Group;
    type Tile;
    type Buffer;
    type Pixels<'a>: Surface + Send
    where
        Self::Buffer: 'a;

    /// Returns whether it shows groups in other sizes than they were drawn in.
    fn can_scale(&self) -> bool;

    fn create_group(&mut self) -> Result<Self::Group, Self::Error>;

    fn remove_group(&mut self, group: Self::Group);

    fn create_tile(&mut self, group: &Self::Group) -> Result<Self::Tile, Self::Error>;

    fn remove_tile(&mut self, tile: Self::Tile);

    fn create_buffer(&mut self, size: [u32; 2]) -> Result<Self::Buffer, Self::Error>;

    /// Returns whether the system no longer reads a buffer, which it may do while it is shown.
    fn is_free(&self, buffer: &Self::Buffer) -> bool;

    /// Returns the pixels of a free buffer, as they were left.
    fn pixels<'a>(&mut self, buffer: &'a mut Self::Buffer)
    -> Result<Self::Pixels<'a>, Self::Error>;

    /// Has another thread do an errand: make its buffer, if it has none, and draw it there.
    fn send(&mut self, errand: Errand<Self::Buffer>);

    /// Returns the errand that was sent, or `None` if it is not done yet. One that is awaited is.
    fn receive(&mut self, is_awaited: bool) -> Result<Option<Errand<Self::Buffer>>, Self::Error>;

    fn place(&mut self, group: &mut Self::Group, place: &GroupPlace);

    /// Shows something else in `area` of the group of a tile, and nothing past it.
    fn show(
        &mut self,
        tile: &mut Self::Tile,
        area: &Area,
        content: TileContent<'_, Self::Buffer>,
    ) -> Result<(), Self::Error>;

    fn commit(&mut self);
}

/// Where a group goes: over the groups with a lower `order`, with its first pixel at `position` of
/// the window, `scale` times as large, and nothing of it past `crop`, in pixels of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupPlace {
    pub order: i32,
    pub position: [i32; 2],
    pub scale: [f32; 2],
    pub crop: Area,
    pub opacity: f32,
}

impl GroupPlace {
    pub(crate) fn at_rest(order: i32, window: &Area) -> Self {
        Self {
            order,
            position: [0, 0],
            scale: [1.0; 2],
            crop: window.clone(),
            opacity: 1.0,
        }
    }
}

/// The first pixel of a buffer goes to `corner` of the group. `is_opaque` is of what is shown of it.
#[derive(Debug, PartialEq, Eq)]
pub enum TileContent<'a, B> {
    Nothing,
    Color(Rgba),
    Buffer {
        buffer: &'a B,
        corner: [i32; 2],
        is_opaque: bool,
    },
}
