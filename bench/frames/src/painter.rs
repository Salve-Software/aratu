//! The painter of Android with a compositor that only holds what it is told, in memory.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use aratu_raster::{Area, Bitmap, Surface};
use aratu_render::{ChangeTracker, SceneChanges, Viewport};
use aratu_scene::{Rgba, Scene};
use aratu_surfaces::{Compositor, Errand, GroupPlace, SurfaceTree, TileContent};

use crate::system::{SCALE, SIZE};

const REFRESH: Duration = Duration::from_micros(8_333);

pub(crate) struct Painter {
    tree: SurfaceTree<Memory>,
    tracker: ChangeTracker,
    message: SceneChanges,
    now: Instant,
}

struct Memory;

struct Buffer {
    bitmap: Bitmap,
    is_shown: Arc<AtomicBool>,
}

struct Pixels<'a>(&'a mut Bitmap);

#[derive(Default)]
struct Tile(Option<Arc<AtomicBool>>);

impl Default for Painter {
    fn default() -> Self {
        Self {
            tree: SurfaceTree::new(Memory),
            tracker: ChangeTracker::default(),
            message: SceneChanges::default(),
            now: Instant::now(),
        }
    }
}

impl Painter {
    pub(crate) fn draw(&mut self, scene: &mut Scene) {
        let [width, height] = SIZE.map(|side| (side * SCALE) as u32);
        let viewport = Viewport {
            width,
            height,
            scale: SCALE,
        };
        let (tracker, message) = (&mut self.tracker, &mut self.message);
        tracker.collect(scene, viewport, self.now, message);
        let Ok(_) = self.tree.render(message, Rgba::WHITE, self.now);
        self.now += REFRESH;
    }
}

impl Surface for Pixels<'_> {
    fn size(&self) -> (u32, u32) {
        self.0.size()
    }

    fn stride(&self) -> usize {
        self.0.stride()
    }

    fn pixels(&mut self) -> &mut [u32] {
        self.0.pixels()
    }
}

impl Tile {
    fn show(&mut self, buffer: Option<&Arc<AtomicBool>>) {
        if let Some(before) = self.0.take() {
            before.store(false, Ordering::Relaxed);
        }
        self.0 = buffer.cloned();
        if let Some(now) = &self.0 {
            now.store(true, Ordering::Relaxed);
        }
    }
}

impl Compositor for Memory {
    type Error = std::convert::Infallible;
    type Group = ();
    type Tile = Tile;
    type Buffer = Buffer;
    type Pixels<'a> = Pixels<'a>;

    fn can_scale(&self) -> bool {
        true
    }

    fn create_group(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    fn remove_group(&mut self, (): ()) {}

    fn create_tile(&mut self, (): &()) -> Result<Tile, Self::Error> {
        Ok(Tile::default())
    }

    fn remove_tile(&mut self, mut tile: Tile) {
        tile.show(None);
    }

    fn create_buffer(&mut self, [width, height]: [u32; 2]) -> Result<Buffer, Self::Error> {
        Ok(Buffer {
            bitmap: Bitmap::new(width, height),
            is_shown: Arc::default(),
        })
    }

    fn is_free(&self, buffer: &Buffer) -> bool {
        !buffer.is_shown.load(Ordering::Relaxed)
    }

    fn pixels<'a>(&mut self, buffer: &'a mut Buffer) -> Result<Pixels<'a>, Self::Error> {
        Ok(Pixels(&mut buffer.bitmap))
    }

    fn send(&mut self, _: Errand<Buffer>) {
        unreachable!("nothing is drawn ahead here");
    }

    fn receive(&mut self, _: bool) -> Result<Option<Errand<Buffer>>, Self::Error> {
        Ok(None)
    }

    fn place(&mut self, (): &mut (), _: &GroupPlace) {}

    fn show(
        &mut self,
        tile: &mut Tile,
        _: &Area,
        content: TileContent<'_, Buffer>,
    ) -> Result<(), Self::Error> {
        tile.show(match content {
            TileContent::Buffer { buffer, .. } => Some(&buffer.is_shown),
            TileContent::Nothing | TileContent::Color(_) => None,
        });
        Ok(())
    }

    fn commit(&mut self) {}
}
