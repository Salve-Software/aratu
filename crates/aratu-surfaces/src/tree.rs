//! The groups of a scene on the screen, brought up to date by each message.

use std::time::{Duration, Instant};

use aratu_raster::{Area, Part, Raster};
use aratu_render::{SceneChanges, SceneMirror, Viewport};
use aratu_scene::Rgba;

use crate::arrangement::Arrangement;
use crate::backdrop::Backdrop;
use crate::buffers::{SpareBuffers, pixels_in};
use crate::changes::{Changes, Damage};
use crate::compositor::Compositor;
use crate::group::{Group, regroup};
use crate::tiles::{Tile, TileContext};
use crate::view::View;

const NEXT_FRAME: Duration = Duration::from_millis(8);
const SOON: Duration = Duration::from_millis(100);
const TILES_DOWN_THE_WINDOW: u32 = 4;
const TILE_STEP: u32 = 64;
const TILES_AHEAD: i32 = 1;
const TILES_KEPT: i32 = 2;
const TILES_NEAR: i32 = 3;

/// Shows a scene through a compositor. Each frame costs what its message changed: what only moves is
/// not drawn again.
pub struct SurfaceTree<C: Compositor> {
    compositor: C,
    raster: Raster,
    arrangement: Arrangement,
    backdrop: Backdrop<C>,
    groups: Vec<Group<C>>,
    changes: Changes,
    damage: Damage,
    spare: SpareBuffers<C::Buffer>,
    viewport: Option<Viewport>,
    clear: Rgba,
    now: Instant,
    frame: u64,
}

/// What a frame took: the pixels it drew, for how long until the system had them back, the groups
/// there are, and the buffers that were drawn in for the first time, which has to be all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameWork {
    pub pixels: u64,
    pub drawing: Duration,
    pub groups: usize,
    pub first_uses: usize,
}

/// Returns the size of the largest tiles, and of most, in a window of a size in pixels.
pub fn tile_size([width, height]: [u32; 2]) -> [u32; 2] {
    let down = height.div_ceil(TILES_DOWN_THE_WINDOW);
    [width, down.next_multiple_of(TILE_STEP)].map(|side| side.max(1))
}

fn cell_size(viewport: Viewport) -> [i32; 2] {
    tile_size([viewport.width, viewport.height]).map(|side| side as i32)
}

fn cells_in(area: &Area, [width, height]: [i32; 2]) -> impl Iterator<Item = Area> {
    let count = |start: i32, end: i32, side: i32| {
        let is_empty = start >= end;
        let last = if is_empty { start } else { end + side - 1 };
        start.div_euclid(side)..last.div_euclid(side)
    };
    let across = count(area.across.start, area.across.end, width);
    let down = count(area.down.start, area.down.end, height);
    down.flat_map(move |y| across.clone().map(move |x| (x, y)))
        .map(move |(x, y)| Area {
            across: x * width..(x + 1) * width,
            down: y * height..(y + 1) * height,
        })
}

impl<C: Compositor> SurfaceTree<C> {
    pub fn new(compositor: C) -> Self {
        Self {
            compositor,
            raster: Raster::default(),
            arrangement: Arrangement::default(),
            backdrop: Backdrop::default(),
            groups: Vec::new(),
            changes: Changes::default(),
            damage: Damage::default(),
            spare: SpareBuffers::default(),
            viewport: None,
            clear: Rgba::TRANSPARENT,
            now: Instant::now(),
            frame: 0,
        }
    }

    pub fn compositor(&self) -> &C {
        &self.compositor
    }

    pub fn compositor_mut(&mut self) -> &mut C {
        &mut self.compositor
    }

    /// Takes a buffer that was made ahead, for the first tile of its size.
    pub fn stock(&mut self, size: [u32; 2], buffer: C::Buffer) {
        self.spare.stock(size, buffer);
    }

    /// Returns the scene as the last message left it.
    pub fn scene(&self) -> &SceneMirror {
        self.raster.scene()
    }

    /// Takes a message and shows the scene over a color.
    pub fn render(
        &mut self,
        message: &mut SceneChanges,
        clear: Rgba,
        now: Instant,
    ) -> Result<FrameWork, C::Error> {
        let work = self.draw(message, clear, now)?;
        self.show()?;
        Ok(work)
    }

    /// Takes a message and draws the scene for the next `show`. It asks the compositor for buffers
    /// only, so there may be no window yet.
    pub fn draw(
        &mut self,
        message: &mut SceneChanges,
        clear: Rgba,
        now: Instant,
    ) -> Result<FrameWork, C::Error> {
        self.changes.clear();
        let changes = &mut self.changes;
        (self.raster).apply(message, |layer, rect| changes.push(layer as u32, rect));
        message.clear();
        self.raster.advance_tracks(now);
        (self.clear, self.now) = (clear, now);
        self.draw_scene()
    }

    /// Shows the scene as it was last drawn.
    pub fn show(&mut self) -> Result<(), C::Error> {
        let Some(viewport) = self.viewport else {
            return Ok(());
        };
        let window = Area::new([0, 0], [viewport.width, viewport.height]);
        (self.backdrop).show(&mut self.compositor, &window, self.clear)?;
        for group in &mut self.groups {
            group.show(&mut self.compositor)?;
        }
        self.compositor.commit();
        Ok(())
    }

    /// Takes a message while something else shows the scene.
    pub fn follow(&mut self, message: &SceneChanges) {
        self.raster.apply(message, |_, _| ());
    }

    /// Takes everything off the screen, until the next `render`.
    pub fn clear(&mut self) {
        self.remove_groups();
        self.arrangement = Arrangement::default();
        self.viewport = None;
        self.compositor.commit();
    }

    fn draw_scene(&mut self) -> Result<FrameWork, C::Error> {
        let Some(viewport) = self.raster.scene().viewport() else {
            return Ok(FrameWork::default());
        };
        let before = self.viewport.replace(viewport);
        if before.is_some_and(|before| before != viewport) {
            self.remove_groups();
        }
        let largest = tile_size([viewport.width, viewport.height]);
        self.spare.make_room(TILES_DOWN_THE_WINDOW, largest);
        self.arrange(viewport);
        self.frame += 1;
        let mut first_uses = 0;
        for at in 0..self.groups.len() {
            first_uses += self.update_tiles(at, cell_size(viewport))?;
        }
        let (pixels, drawing) = self.draw_tiles()?;
        Ok(FrameWork {
            pixels,
            drawing,
            groups: self.groups.len(),
            first_uses,
        })
    }

    fn arrange(&mut self, viewport: Viewport) {
        let window = Area::new([0, 0], [viewport.width, viewport.height]);
        let [width, height] = cell_size(viewport).map(|side| side * TILES_NEAR);
        let near = Area {
            across: window.across.start - width..window.across.end + width,
            down: window.down.start - height..window.down.end + height,
        };
        let view = View {
            raster: &self.raster,
            window,
            near,
            next_frame_at: self.now + NEXT_FRAME,
            soon: self.now + SOON,
            can_scale: self.compositor.can_scale(),
        };
        self.arrangement.update(&view, &self.changes);
        let (compositor, spans) = (&mut self.compositor, &self.arrangement.groups);
        let leads = self.groups.iter().map(|group| group.lead);
        if !leads.eq(spans.iter().map(|span| span.lead)) {
            let before = std::mem::take(&mut self.groups);
            let context = (&view, &self.arrangement);
            self.groups = regroup(before, context, compositor, &mut self.spare);
        }
        for (group, span) in self.groups.iter_mut().zip(spans) {
            group.update(
                (&view, &self.arrangement),
                (span, &self.changes),
                &mut self.damage,
            );
        }
    }

    // Returns how many buffers are used for the first time. What changed out of sight waits for
    // `prepare`, which has the time between two frames.
    fn update_tiles(&mut self, at: usize, tile: [i32; 2]) -> Result<usize, C::Error> {
        let group = &mut self.groups[at];
        let sight = group.sight.clone();
        for cell in cells_in(&sight, tile) {
            if group.has_content_in(&cell) {
                group.tile_at(cell);
            }
        }
        let (kept, content) = (group.area_around(tile, TILES_KEPT), group.content.clone());
        let mut context = TileContext {
            compositor: &mut self.compositor,
            raster: &self.raster,
            spare: &mut self.spare,
            layers: &group.members,
            frame: self.frame,
            first_uses: 0,
        };
        let mut next = 0;
        while let Some(tile) = group.tiles.get_mut(next) {
            if tile.is_in(&sight) && tile.is_in(&content) {
                if !tile.damage.within(&sight).is_empty() {
                    tile.update_face(&mut context)?;
                }
            } else if tile.is_in(&kept) {
                tile.hide(context.compositor)?;
            } else {
                let gone = group.tiles.swap_remove(next);
                gone.remove(context.compositor, context.spare);
                continue;
            }
            next += 1;
        }
        Ok(context.first_uses)
    }

    // All that is new in a frame goes to the threads together.
    fn draw_tiles(&mut self) -> Result<(u64, Duration), C::Error> {
        let mut parts = Vec::new();
        for group in &mut self.groups {
            for tile in &mut group.tiles {
                let Some(undrawn) = tile.take_undrawn() else {
                    continue;
                };
                let part = Part {
                    layers: &group.members,
                    clear: Rgba::TRANSPARENT,
                    corner: undrawn.buffer_corner,
                    area: undrawn.area,
                };
                parts.push((self.compositor.pixels(undrawn.buffer)?, part));
            }
        }
        let pixels = parts.iter().map(|(_, part)| pixels_in(&part.area)).sum();
        let began = Instant::now();
        if pixels > 0 {
            let drawn = parts.iter_mut().map(|(pixels, part)| (pixels, &*part));
            self.raster.draw_parts(drawn);
        }
        drop(parts);
        Ok((pixels, began.elapsed()))
    }

    /// Draws one tile that is about to come in sight. Returns `false` when none was left.
    pub fn prepare(&mut self) -> Result<bool, C::Error> {
        let Some(viewport) = self.viewport else {
            return Ok(false);
        };
        let size = cell_size(viewport);
        for group in &mut self.groups {
            let ahead = group.area_around(size, TILES_AHEAD);
            for cell in cells_in(&ahead, size) {
                if group.has_content_in(&cell) {
                    group.tile_at(cell);
                }
            }
            let is_next = |tile: &&mut Tile<C>| !tile.damage.is_empty() && tile.is_in(&ahead);
            if let Some(tile) = group.tiles.iter_mut().find(is_next) {
                tile.update_face(&mut TileContext {
                    compositor: &mut self.compositor,
                    raster: &self.raster,
                    spare: &mut self.spare,
                    layers: &group.members,
                    frame: self.frame,
                    first_uses: 0,
                })?;
                self.draw_tiles()?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Makes one buffer for what may come next, until there are enough for a whole window. Returns
    /// `false` when there are. The next `rest` frees those that nothing took.
    pub fn stock_up(&mut self) -> Result<bool, C::Error> {
        let Some(viewport) = self.viewport else {
            return Ok(false);
        };
        let size = tile_size([viewport.width, viewport.height]);
        if self.spare.count(size) >= TILES_DOWN_THE_WINDOW as usize {
            return Ok(false);
        }
        let buffer = self.compositor.create_buffer(size)?;
        self.spare.stock(size, buffer);
        Ok(true)
    }

    /// Frees the buffers that only frames in a row need, except where the next change is likely, and
    /// puts what no longer moves back together.
    pub fn rest(&mut self) -> Result<(), C::Error> {
        if !self.arrangement.has_settled() {
            self.arrangement.settle();
            self.changes.clear();
            self.draw_scene()?;
            self.show()?;
        }
        let mut changed_last = self.tiles().map(|tile| tile.drawn_in).max();
        for tile in self.groups.iter_mut().flat_map(|group| &mut group.tiles) {
            let is_last = changed_last.take_if(|frame| *frame == tile.drawn_in);
            if is_last.is_some() {
                tile.drop_backs_but_the_freshest(&mut self.spare);
            } else {
                tile.drop_backs(&mut self.spare);
            }
        }
        self.spare.clear();
        Ok(())
    }

    fn tiles(&self) -> impl Iterator<Item = &Tile<C>> {
        self.groups.iter().flat_map(|group| &group.tiles)
    }

    fn remove_groups(&mut self) {
        for group in std::mem::take(&mut self.groups) {
            group.remove(&mut self.compositor, &mut self.spare);
        }
        self.backdrop.remove(&mut self.compositor);
        self.spare.clear();
    }
}
