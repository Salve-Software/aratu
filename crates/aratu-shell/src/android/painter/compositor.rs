//! Shows the groups and the tiles of a scene as surfaces over the window.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use aratu_android::{
    ForeignLooper, LockedPixels, SharedBuffer, SurfaceControl, SurfaceTransaction, Window,
};
use aratu_raster::{Area, Surface};
use aratu_surfaces::{Compositor, Errand, GroupPlace, TileContent};

use super::helper::Helper;
use super::state::lock;

pub(super) type SharedTransaction = Arc<Mutex<SurfaceTransaction>>;

static HAS_WINDOW_REFUSED: AtomicBool = AtomicBool::new(false);

pub(super) struct WindowCompositor {
    window: Option<SurfaceControl>,
    root: Option<SurfaceControl>,
    transaction: SharedTransaction,
    pub(super) helper: Helper,
}

pub(super) struct Group {
    surface: SurfaceControl,
    place: Option<GroupPlace>,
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

pub(super) struct Pixels<'a>(pub(super) LockedPixels<'a>);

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
        !HAS_WINDOW_REFUSED.load(Ordering::Relaxed) && SurfaceTransaction::new().is_some()
    }

    // Before `set_window` it only has buffers, and surfaces after `start_off_screen`.
    pub(super) fn new(looper: ForeignLooper) -> Option<Self> {
        Some(Self {
            window: None,
            root: None,
            transaction: Arc::new(Mutex::new(SurfaceTransaction::new()?)),
            helper: Helper::new(looper),
        })
    }

    pub(super) fn start_off_screen(&mut self) -> bool {
        self.root = SurfaceControl::off_screen();
        if let Some(root) = &self.root {
            lock(&self.transaction).set_visible(root, true);
        }
        self.root.is_some()
    }

    pub(super) fn set_window(&mut self, window: &Window) -> io::Result<()> {
        let surface = SurfaceControl::over_window(window, c"aratu")
            .inspect_err(|_| HAS_WINDOW_REFUSED.store(true, Ordering::Relaxed))?;
        let mut transaction = lock(&self.transaction);
        transaction.set_order(&surface, 1);
        transaction.set_visible(&surface, true);
        if let Some(root) = &self.root {
            transaction.put_inside(root, &surface);
        }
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
        let parent = self.root.as_ref().or(self.window.as_ref());
        let parent = parent.ok_or(io::ErrorKind::NotConnected)?;
        let surface = SurfaceControl::inside(parent, c"group")?;
        lock(&self.transaction).set_visible(&surface, true);
        Ok(Group {
            surface,
            place: None,
        })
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

    fn send(&mut self, errand: Errand<SharedBuffer>) {
        self.helper.send(errand);
    }

    fn receive(&mut self, is_awaited: bool) -> io::Result<Option<Errand<SharedBuffer>>> {
        self.helper.receive(is_awaited)
    }

    fn place(
        &mut self,
        Group {
            surface,
            place: told,
        }: &mut Group,
        place: &GroupPlace,
    ) {
        let mut transaction = lock(&self.transaction);
        let told = told.replace(place.clone());
        let is_new = |has: fn(&GroupPlace, &GroupPlace) -> bool| {
            !told.as_ref().is_some_and(|told| has(told, place))
        };
        if is_new(|told, place| told.order == place.order) {
            transaction.set_order(surface, place.order);
        }
        if is_new(|told, place| told.position == place.position) {
            transaction.set_position(surface, place.position);
        }
        if is_new(|told, place| told.scale == place.scale) {
            transaction.set_scale(surface, place.scale);
        }
        if is_new(|told, place| told.crop == place.crop) {
            transaction.set_crop(surface, edges(&place.crop));
        }
        if is_new(|told, place| told.opacity == place.opacity) {
            transaction.set_opacity(surface, place.opacity);
        }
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
