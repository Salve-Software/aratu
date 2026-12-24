//! The tiles of a group: each is a surface with a buffer, with a color, or with nothing.

use aratu_raster::{Area, Content, Raster};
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

    pub(crate) fn stock(&mut self, size: [u32; 2], buffer: B) {
        self.0.push((size, buffer));
    }

    fn put(&mut self, size: [u32; 2], buffer: B) {
        if self.0.len() >= MOST_SPARE_BUFFERS {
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
    shown: Area,
    is_opaque: bool,
}

enum Face<B> {
    Nothing,
    Color(Area, Rgba),
    Sheet(Sheet<B>),
}

impl<B> Face<B> {
    fn area(&self) -> Option<&Area> {
        match self {
            Self::Nothing => None,
            Self::Color(area, _) => Some(area),
            Self::Sheet(sheet) => Some(&sheet.shown),
        }
    }
}

pub(crate) struct Tile<C: Compositor> {
    pub(crate) cell: Area,
    pub(crate) damage: Area,
    surface: Option<C::Tile>,
    face: Face<C::Buffer>,
    backs: Vec<Sheet<C::Buffer>>,
    pub(crate) drawn_in: u64,
    is_shown: bool,
    is_on_screen: bool,
}

pub(crate) struct TileContext<'a, C: Compositor> {
    pub(crate) compositor: &'a mut C,
    pub(crate) raster: &'a Raster,
    pub(crate) spare: &'a mut SpareBuffers<C::Buffer>,
    pub(crate) layers: &'a [(u32, Placement)],
    pub(crate) frame: u64,
    pub(crate) first_uses: usize,
}

pub(crate) struct Undrawn<'a, B> {
    pub(crate) buffer: &'a mut B,
    pub(crate) buffer_corner: [i32; 2],
    pub(crate) area: Area,
}

pub(crate) fn pixels_in(area: &Area) -> u64 {
    let [width, height] = area.size().map(u64::from);
    width * height
}

pub(crate) fn parts_outside(area: &Area, other: &Area) -> [Area; 4] {
    let inside = area.within(other);
    if inside.is_empty() {
        return [area.clone(), Area::EMPTY, Area::EMPTY, Area::EMPTY];
    }
    let rows = |down| Area {
        across: area.across.clone(),
        down,
    };
    let columns = |across| Area {
        across,
        down: inside.down.clone(),
    };
    [
        rows(area.down.start..inside.down.start),
        rows(inside.down.end..area.down.end),
        columns(area.across.start..inside.across.start),
        columns(inside.across.end..area.across.end),
    ]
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
            is_on_screen: false,
        }
    }

    pub(crate) fn is_in(&self, area: &Area) -> bool {
        !self.cell.within(area).is_empty()
    }

    pub(crate) fn update_face(&mut self, context: &mut TileContext<'_, C>) -> Result<(), C::Error> {
        let damage = std::mem::replace(&mut self.damage, Area::EMPTY);
        if damage.is_empty() {
            return Ok(());
        }
        let face = match context.raster.content(context.layers, &self.cell) {
            Content::Nothing => Face::Nothing,
            Content::Plain { area, color } => Face::Color(area, color),
            Content::Painted { area, is_opaque } => {
                let mut sheet = self.sheet_for(&area, &damage, context)?;
                for part in parts_outside(&area, &sheet.shown) {
                    sheet.stale = sheet.stale.around(&part);
                }
                sheet.stale = sheet.stale.within(&area);
                self.face = Face::Sheet(Sheet {
                    shown: area,
                    is_opaque,
                    ..sheet
                });
                self.drawn_in = context.frame;
                self.is_shown = false;
                return Ok(());
            }
        };
        self.is_shown = false;
        if let Face::Sheet(old) = std::mem::replace(&mut self.face, face) {
            context.spare.put(old.area.size(), old.buffer);
        }
        self.drop_backs(context.spare);
        Ok(())
    }

    pub(crate) fn take_undrawn(&mut self) -> Option<Undrawn<'_, C::Buffer>> {
        let Face::Sheet(sheet) = &mut self.face else {
            return None;
        };
        let area = std::mem::replace(&mut sheet.stale, Area::EMPTY);
        (!area.is_empty()).then(|| Undrawn {
            buffer: &mut sheet.buffer,
            buffer_corner: sheet.area.origin(),
            area,
        })
    }

    // The buffer on the screen cannot be drawn into. Those before it can, and lack little.
    fn sheet_for(
        &mut self,
        content: &Area,
        damage: &Area,
        context: &mut TileContext<'_, C>,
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
            context.spare.put(back.area.size(), back.buffer);
        }
        for back in &mut self.backs {
            back.stale = back.stale.around(damage).within(&back.shown);
        }
        let compositor = &mut *context.compositor;
        let free = (self.backs.iter().enumerate())
            .filter(|(_, back)| compositor.is_free(&back.buffer))
            .min_by_key(|(_, back)| pixels_in(&back.stale));
        if let Some((at, _)) = free {
            return Ok(self.backs.remove(at));
        }
        if self.backs.len() > MOST_HELD_BY_THE_SYSTEM {
            let oldest = self.backs.remove(0);
            context.spare.put(oldest.area.size(), oldest.buffer);
        }
        context.first_uses += 1;
        let spare = (context.spare).take(area.size(), |buffer| compositor.is_free(buffer));
        Ok(Sheet {
            buffer: spare.map_or_else(|| compositor.create_buffer(area.size()), Ok)?,
            stale: Area::EMPTY,
            area,
            shown: Area::EMPTY,
            is_opaque: false,
        })
    }

    // Android shows all of a tile that has nothing in the crop of its group, also what was not drawn.
    pub(crate) fn show_through(
        &mut self,
        crop: &Area,
        compositor: &mut C,
        group: &C::Group,
    ) -> Result<(), C::Error> {
        let painted = self.face.area();
        if painted.is_some_and(|area| area.within(crop).is_empty()) {
            return self.hide(compositor);
        }
        if self.is_shown {
            return Ok(());
        }
        let surface = match (&mut self.surface, &self.face) {
            (None, Face::Nothing) => return Ok(()),
            (Some(surface), _) => surface,
            (None, _) => {
                let made = compositor.create_tile(group)?;
                self.surface.insert(made)
            }
        };
        let content = match &self.face {
            Face::Nothing => TileContent::Nothing,
            Face::Color(_, color) => TileContent::Color(*color),
            Face::Sheet(sheet) => TileContent::Buffer {
                buffer: &sheet.buffer,
                corner: sheet.area.origin(),
                is_opaque: sheet.is_opaque,
            },
        };
        self.is_on_screen = !matches!(content, TileContent::Nothing);
        compositor.show(surface, self.face.area().unwrap_or(&self.cell), content)?;
        self.is_shown = true;
        Ok(())
    }

    pub(crate) fn hide(&mut self, compositor: &mut C) -> Result<(), C::Error> {
        self.is_shown = false;
        let is_on_screen = std::mem::take(&mut self.is_on_screen);
        match self.surface.as_mut().filter(|_| is_on_screen) {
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
