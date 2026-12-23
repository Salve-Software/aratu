//! The tiles of a group: each is a surface with a buffer, with a color, or with nothing.

use aratu_raster::{Area, Content, Part, Raster};
use aratu_scene::{Placement, Rgba};

use crate::compositor::{Compositor, TileContent};

// Buffers have sides of whole steps, so that one can be used again after what it shows grows.
const SIDE_STEP: i32 = 64;
const MOST_SPARE_BUFFERS: usize = 3;
const MOST_HELD_BY_THE_SYSTEM: usize = 3;

pub(crate) struct SpareBuffers<B>(Vec<([u32; 2], B)>);

impl<B> Default for SpareBuffers<B> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<B> SpareBuffers<B> {
    pub(crate) fn clear(&mut self) {
        self.0 = Vec::new();
    }

    fn put(&mut self, size: [u32; 2], buffer: B) {
        if self.0.len() == MOST_SPARE_BUFFERS {
            self.0.remove(0);
        }
        self.0.push((size, buffer));
    }

    fn take(&mut self, size: [u32; 2], is_free: impl Fn(&B) -> bool) -> Option<B> {
        let fits = |(own, buffer): &([u32; 2], B)| *own == size && is_free(buffer);
        let at = self.0.iter().position(fits)?;
        Some(self.0.swap_remove(at).1)
    }
}

struct Sheet<B> {
    buffer: B,
    area: Area,
    stale: Area,
    is_opaque: bool,
}

enum Face<B> {
    Nothing,
    Color(Rgba),
    Sheet(Sheet<B>),
}

pub(crate) struct Tile<C: Compositor> {
    pub(crate) cell: Area,
    pub(crate) damage: Area,
    surface: Option<C::Tile>,
    face: Face<C::Buffer>,
    backs: Vec<Sheet<C::Buffer>>,
    pub(crate) drawn_in: u64,
    is_shown: bool,
}

pub(crate) struct Brush<'a, C: Compositor> {
    pub(crate) compositor: &'a mut C,
    pub(crate) raster: &'a mut Raster,
    pub(crate) spare: &'a mut SpareBuffers<C::Buffer>,
    pub(crate) group: &'a C::Group,
    pub(crate) layers: &'a [(u32, Placement)],
    pub(crate) clear: Rgba,
    pub(crate) frame: u64,
    pub(crate) pixels_drawn: u64,
}

fn pixels_in(area: &Area) -> u64 {
    let [width, height] = area.size().map(u64::from);
    width * height
}

fn fitted(content: &Area, cell: &Area) -> Area {
    let [left, top] = cell.origin();
    let grown = |from: i32, start: i32, end: i32| {
        let steps = |side: i32| (side - from).div_euclid(SIDE_STEP) * SIDE_STEP + from;
        steps(start)..steps(end + SIDE_STEP - 1)
    };
    let area = Area {
        across: grown(left, content.across.start, content.across.end),
        down: grown(top, content.down.start, content.down.end),
    };
    area.within(cell)
}

fn has_room(area: &Area, content: &Area, cell: &Area) -> bool {
    content.within(area) == *content && pixels_in(area) <= 2 * pixels_in(&fitted(content, cell))
}

impl<C: Compositor> Tile<C> {
    pub(crate) fn new(cell: Area) -> Self {
        Self {
            damage: cell.clone(),
            cell,
            surface: None,
            face: Face::Nothing,
            backs: Vec::new(),
            drawn_in: 0,
            is_shown: false,
        }
    }

    pub(crate) fn refresh(&mut self, brush: &mut Brush<'_, C>) -> Result<(), C::Error> {
        let damage = std::mem::replace(&mut self.damage, Area::EMPTY);
        if damage.is_empty() {
            return Ok(());
        }
        let content = brush.raster.content(&Part {
            layers: brush.layers,
            clear: brush.clear,
            corner: self.cell.origin(),
            area: self.cell.clone(),
        });
        let face = match content {
            Content::Nothing => Face::Nothing,
            Content::Plain(color) => Face::Color(color),
            Content::Painted { area, is_opaque } => {
                let mut sheet = self.sheet_for(&area, &damage, brush)?;
                let stale = std::mem::replace(&mut sheet.stale, Area::EMPTY);
                brush.pixels_drawn += pixels_in(&stale);
                let part = Part {
                    layers: brush.layers,
                    clear: brush.clear,
                    corner: sheet.area.origin(),
                    area: stale,
                };
                let mut pixels = brush.compositor.pixels(&mut sheet.buffer)?;
                brush.raster.draw_part(&mut pixels, &part);
                drop(pixels);
                sheet.is_opaque = is_opaque;
                self.drawn_in = brush.frame;
                self.face = Face::Sheet(sheet);
                self.is_shown = false;
                return Ok(());
            }
        };
        self.is_shown = false;
        if let Face::Sheet(old) = std::mem::replace(&mut self.face, face) {
            brush.spare.put(old.area.size(), old.buffer);
        }
        self.drop_backs(brush.spare);
        Ok(())
    }

    // The buffer on the screen cannot be drawn into. Those before it can, and lack little.
    fn sheet_for(
        &mut self,
        content: &Area,
        damage: &Area,
        brush: &mut Brush<'_, C>,
    ) -> Result<Sheet<C::Buffer>, C::Error> {
        let front = match std::mem::replace(&mut self.face, Face::Nothing) {
            Face::Sheet(front) => Some(front),
            _ => None,
        };
        let kept = front.as_ref().map(|front| front.area.clone());
        let kept = kept.filter(|area| has_room(area, content, &self.cell));
        let area = kept.unwrap_or_else(|| fitted(content, &self.cell));
        self.backs.extend(front);
        for back in self.backs.extract_if(.., |back| back.area != area) {
            brush.spare.put(back.area.size(), back.buffer);
        }
        for back in &mut self.backs {
            back.stale = back.stale.around(damage).within(&area);
        }
        let compositor = &mut *brush.compositor;
        let free = (self.backs.iter().enumerate())
            .filter(|(_, back)| compositor.is_free(&back.buffer))
            .min_by_key(|(_, back)| pixels_in(&back.stale));
        if let Some((at, _)) = free {
            return Ok(self.backs.remove(at));
        }
        if self.backs.len() > MOST_HELD_BY_THE_SYSTEM {
            let oldest = self.backs.remove(0);
            brush.spare.put(oldest.area.size(), oldest.buffer);
        }
        let spare = (brush.spare).take(area.size(), |buffer| compositor.is_free(buffer));
        Ok(Sheet {
            buffer: spare.map_or_else(|| compositor.create_buffer(area.size()), Ok)?,
            stale: area.clone(),
            area,
            is_opaque: false,
        })
    }

    pub(crate) fn show(&mut self, brush: &mut Brush<'_, C>) -> Result<(), C::Error> {
        if self.is_shown {
            return Ok(());
        }
        let surface = match (&mut self.surface, &self.face) {
            (None, Face::Nothing) => return Ok(()),
            (Some(surface), _) => surface,
            (None, _) => {
                let made = brush.compositor.create_tile(brush.group)?;
                self.surface.insert(made)
            }
        };
        let (area, content) = match &self.face {
            Face::Nothing => (&self.cell, TileContent::Nothing),
            Face::Color(color) => (&self.cell, TileContent::Color(*color)),
            Face::Sheet(Sheet {
                buffer,
                area,
                is_opaque,
                ..
            }) => {
                let is_opaque = *is_opaque;
                (area, TileContent::Buffer { buffer, is_opaque })
            }
        };
        brush.compositor.show(surface, area, content)?;
        self.is_shown = true;
        Ok(())
    }

    pub(crate) fn hide(&mut self, compositor: &mut C) -> Result<(), C::Error> {
        let is_shown = std::mem::take(&mut self.is_shown);
        match self.surface.as_mut().filter(|_| is_shown) {
            Some(surface) => compositor.show(surface, &self.cell, TileContent::Nothing),
            None => Ok(()),
        }
    }

    pub(crate) fn remove(mut self, compositor: &mut C, spare: &mut SpareBuffers<C::Buffer>) {
        if let Some(surface) = self.surface.take() {
            compositor.remove_tile(surface);
        }
        self.drop_backs(spare);
        if let Face::Sheet(sheet) = self.face {
            spare.put(sheet.area.size(), sheet.buffer);
        }
    }

    pub(crate) fn drop_backs(&mut self, spare: &mut SpareBuffers<C::Buffer>) {
        self.keep_backs(0, spare);
    }

    pub(crate) fn drop_backs_but_the_freshest(&mut self, spare: &mut SpareBuffers<C::Buffer>) {
        let lacks = |back: &Sheet<C::Buffer>| pixels_in(&back.stale);
        self.backs.sort_by_key(lacks);
        let first = self.backs.first();
        let is_fresh = first.is_some_and(|back| 2 * lacks(back) < pixels_in(&back.area));
        self.keep_backs(usize::from(is_fresh), spare);
    }

    fn keep_backs(&mut self, count: usize, spare: &mut SpareBuffers<C::Buffer>) {
        for back in self.backs.drain(count..) {
            spare.put(back.area.size(), back.buffer);
        }
    }
}
