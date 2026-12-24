//! Shows the groups and the tiles of a scene as surfaces over the window.

use std::io;
use std::sync::{Arc, Mutex};

use aratu_android::{LockedPixels, SharedBuffer, SurfaceControl, SurfaceTransaction, Window};
use aratu_raster::{Area, Surface};
use aratu_surfaces::{Compositor, GroupPlace, TileContent};

use super::state::lock;

pub(super) type SharedTransaction = Arc<Mutex<SurfaceTransaction>>;

pub(super) struct WindowCompositor {
    window: Option<SurfaceControl>,
    transaction: SharedTransaction,
}

pub(super) struct Group {
    surface: SurfaceControl,
}

// A surface gives back neither its buffer nor its color, but for another of the same kind.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Color,
    Buffer,
}

pub(super) struct Tile {
    group: SurfaceControl,
    shown: Option<(SurfaceControl, Kind)>,
}

pub(super) struct Pixels<'a>(LockedPixels<'a>);

impl Surface for Pixels<'_> {
    fn size(&self) -> (u32, u32) {
        self.0.size().into()
    }

    fn stride(&self) -> usize {
        self.0.stride()
    }

    fn pixels(&mut self) -> &mut [u32] {
        self.0.pixels()
    }
}

impl WindowCompositor {
    pub(super) fn is_supported() -> bool {
        SurfaceTransaction::new().is_some()
    }

    // Before `set_window` it only has buffers.
    pub(super) fn new() -> Option<Self> {
        Some(Self {
            window: None,
            transaction: Arc::new(Mutex::new(SurfaceTransaction::new()?)),
        })
    }

    pub(super) fn set_window(&mut self, window: &Window) -> io::Result<()> {
        let surface = SurfaceControl::over_window(window, c"aratu")?;
        let mut transaction = lock(&self.transaction);
        transaction.set_order(&surface, 1);
        transaction.set_visible(&surface, true);
        self.window = Some(surface);
        Ok(())
    }

    pub(super) fn transaction(&self) -> SharedTransaction {
        Arc::clone(&self.transaction)
    }
}

fn edges(area: &Area) -> [i32; 4] {
    let Area { across, down } = area;
    [across.start, down.start, across.end, down.end]
}

impl Compositor for WindowCompositor {
    type Error = io::Error;
    type Group = Group;
    type Tile = Tile;
    type Buffer = SharedBuffer;
    type Pixels<'a> = Pixels<'a>;

    fn can_scale(&self) -> bool {
        true
    }

    fn create_group(&mut self) -> io::Result<Group> {
        let window = self.window.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        let surface = SurfaceControl::inside(window, c"group")?;
        lock(&self.transaction).set_visible(&surface, true);
        Ok(Group { surface })
    }

    fn remove_group(&mut self, group: Group) {
        lock(&self.transaction).remove(&group.surface);
    }

    fn create_tile(&mut self, group: &Group) -> io::Result<Tile> {
        Ok(Tile {
            group: group.surface.clone(),
            shown: None,
        })
    }

    fn remove_tile(&mut self, tile: Tile) {
        if let Some((surface, _)) = tile.shown {
            lock(&self.transaction).remove(&surface);
        }
    }

    fn create_buffer(&mut self, size: [u32; 2]) -> io::Result<SharedBuffer> {
        SharedBuffer::allocate(size)
    }

    fn is_free(&self, buffer: &SharedBuffer) -> bool {
        buffer.is_free()
    }

    fn pixels<'a>(&mut self, buffer: &'a mut SharedBuffer) -> io::Result<Pixels<'a>> {
        buffer.lock().map(Pixels)
    }

    fn place(&mut self, group: &Group, place: &GroupPlace) {
        let mut transaction = lock(&self.transaction);
        transaction.set_order(&group.surface, place.order);
        transaction.set_position(&group.surface, place.position);
        transaction.set_scale(&group.surface, place.scale);
        transaction.set_crop(&group.surface, edges(&place.crop));
        transaction.set_opacity(&group.surface, place.opacity);
    }

    fn show(
        &mut self,
        tile: &mut Tile,
        area: &Area,
        content: TileContent<'_, SharedBuffer>,
    ) -> io::Result<()> {
        let mut transaction = lock(&self.transaction);
        let shown = &mut tile.shown;
        let kind = match content {
            TileContent::Nothing => {
                if let Some((surface, _)) = shown {
                    transaction.set_visible(surface, false);
                }
                return Ok(());
            }
            TileContent::Color(_) => Kind::Color,
            TileContent::Buffer { .. } => Kind::Buffer,
        };
        if let Some((other, _)) = shown.take_if(|(_, before)| *before != kind) {
            transaction.remove(&other);
        }
        let (surface, _) = match shown {
            Some(shown) => shown,
            none => none.insert((SurfaceControl::inside(&tile.group, c"tile")?, kind)),
        };
        let corner = match content {
            TileContent::Buffer {
                buffer,
                corner,
                is_opaque,
            } => {
                transaction.set_buffer(surface, buffer, is_opaque);
                corner
            }
            TileContent::Color(color) => {
                transaction.set_color(surface, color);
                area.origin()
            }
            TileContent::Nothing => area.origin(),
        };
        transaction.set_position(surface, corner);
        transaction.set_crop(surface, edges(&area.moved(corner.map(|side| -side))));
        transaction.set_visible(surface, true);
        Ok(())
    }

    fn commit(&mut self) {}
}
