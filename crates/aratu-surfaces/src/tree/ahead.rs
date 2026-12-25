//! What another thread does before it is needed: the tiles that are about to come in sight, and
//! buffers for a page that may open.

use aratu_raster::Area;

use super::{SurfaceTree, TILES_DOWN_THE_WINDOW, cell_size, cells_in, tile_size};
use crate::compositor::Compositor;
use crate::errand::Errand;
use crate::tiles::{Sheet, Tile, TileContext};

pub(super) const TILES_AHEAD: i32 = 1;

/// Returns how far past the edges of a window tiles are drawn, across and down, in pixels.
pub fn drawn_ahead(window: [u32; 2]) -> [u32; 2] {
    tile_size(window).map(|side| (TILES_AHEAD as u32 + 1) * side)
}

impl<C: Compositor> SurfaceTree<C> {
    /// Returns whether another thread is at work for it.
    pub fn is_helped(&self) -> bool {
        self.is_errand_out
    }

    /// Has the next tile that is about to come in sight drawn. Returns whether there is one, for
    /// this to be called again once the compositor receives it.
    pub fn prepare(&mut self) -> Result<bool, C::Error> {
        self.take_back(false)?;
        let Some(viewport) = self.viewport.filter(|_| !self.is_errand_out) else {
            return Ok(self.is_errand_out);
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
            for tile in group.tiles.iter_mut().filter(is_next) {
                tile.update_face(&mut TileContext {
                    compositor: &self.compositor,
                    raster: &self.raster,
                    spare: &mut self.spare,
                    layers: &group.members,
                    frame: self.frame,
                    first_uses: 0,
                });
                if let Some(sheet) = tile.lend() {
                    self.compositor.send(Errand {
                        sheet,
                        drawing: Some((self.raster.snapshot(), group.members.clone())),
                    });
                    self.is_errand_out = true;
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Has a buffer made for what may come next, until there are enough for a whole window. Returns
    /// as `prepare` does. The next `rest` frees those that nothing took.
    pub fn stock_up(&mut self) -> Result<bool, C::Error> {
        self.take_back(false)?;
        let Some(viewport) = self.viewport.filter(|_| !self.is_errand_out) else {
            return Ok(self.is_errand_out);
        };
        let size = tile_size([viewport.width, viewport.height]);
        if self.spare.count(size) >= TILES_DOWN_THE_WINDOW as usize {
            return Ok(false);
        }
        self.compositor.send(Errand {
            sheet: Sheet::blank(Area::new([0, 0], size)),
            drawing: None,
        });
        self.is_errand_out = true;
        Ok(true)
    }

    pub(super) fn take_back_what_is_in_sight(&mut self) -> Result<(), C::Error> {
        let is_awaited = self.groups.iter().any(|group| {
            let is_in_sight =
                |tile: &Tile<C>| tile.is_in(&group.sight) && tile.is_in(&group.content);
            let mut tiles = group.tiles.iter();
            tiles.any(|tile| tile.is_lent && is_in_sight(tile))
        });
        self.take_back(is_awaited)
    }

    pub(super) fn take_back(&mut self, is_awaited: bool) -> Result<(), C::Error> {
        if !self.is_errand_out {
            return Ok(());
        }
        let Some(received) = self.compositor.receive(is_awaited).transpose() else {
            return Ok(());
        };
        self.is_errand_out = false;
        let mut tiles = self.groups.iter_mut().flat_map(|group| &mut group.tiles);
        let lent = tiles.find(|tile| tile.is_lent);
        match (received, lent) {
            (Ok(errand), Some(tile)) if errand.has_drawing() => tile.take_back(errand.sheet),
            (Ok(errand), _) => errand.sheet.put_away(&mut self.spare),
            (Err(error), lent) => {
                lent.into_iter().for_each(Tile::draw_again);
                return Err(error);
            }
        }
        Ok(())
    }
}
