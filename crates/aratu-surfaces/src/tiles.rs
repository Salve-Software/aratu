//! The tiles of a group: each is a surface with a buffer, with a color, or with nothing.

use aratu_raster::{Area, Content, Raster};
use aratu_scene::{Placement, Rgba};

use crate::buffers::{SpareBuffers, fitted, fitted_with_room, has_room, most_pixels, pixels_in};
use crate::compositor::{Compositor, TileContent};

const MOST_HELD_BY_THE_SYSTEM: usize = 3;

pub(crate) struct Sheet<B> {
    pub(crate) buffer: Option<B>,
    pub(crate) area: Area,
    stale: Area,
    shown: Area,
    is_opaque: bool,
}

impl<B> Sheet<B> {
    pub(crate) fn blank(area: Area) -> Self {
        Self {
            buffer: None,
            area,
            stale: Area::EMPTY,
            shown: Area::EMPTY,
            is_opaque: false,
        }
    }

    pub(crate) fn take_stale(&mut self) -> Area {
        std::mem::replace(&mut self.stale, Area::EMPTY)
    }

    pub(crate) fn put_away(self, spare: &mut SpareBuffers<B>) {
        if let Some(buffer) = self.buffer {
            spare.put(self.area.size(), buffer);
        }
    }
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
    pub(crate) is_lent: bool,
    is_shown: bool,
    is_on_screen: bool,
}

pub(crate) struct TileContext<'a, C: Compositor> {
    pub(crate) compositor: &'a C,
    pub(crate) raster: &'a Raster,
    pub(crate) spare: &'a mut SpareBuffers<C::Buffer>,
    pub(crate) layers: &'a [(u32, Placement)],
    pub(crate) frame: u64,
    pub(crate) first_uses: usize,
}

pub(crate) struct Undrawn<'a, B> {
    pub(crate) buffer: &'a mut Option<B>,
    pub(crate) buffer_area: Area,
    pub(crate) area: Area,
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

impl<C: Compositor> Tile<C> {
    pub(crate) fn new(cell: Area) -> Self {
        Self {
            damage: cell.clone(),
            cell,
            surface: None,
            face: Face::Nothing,
            backs: Vec::new(),
            drawn_in: 0,
            is_lent: false,
            is_shown: false,
            is_on_screen: false,
        }
    }

    pub(crate) fn is_in(&self, area: &Area) -> bool {
        !self.cell.within(area).is_empty()
    }

    pub(crate) fn update_face(&mut self, context: &mut TileContext<'_, C>) {
        let damage = std::mem::replace(&mut self.damage, Area::EMPTY);
        if damage.is_empty() {
            return;
        }
        let face = match context.raster.content(context.layers, &self.cell) {
            Content::Nothing => Face::Nothing,
            Content::Plain { area, color } => Face::Color(area, color),
            Content::Painted { area, is_opaque } => {
                let mut sheet = self.sheet_for(&area, &damage, context);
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
                return;
            }
        };
        self.is_shown = false;
        if let Face::Sheet(old) = std::mem::replace(&mut self.face, face) {
            old.put_away(context.spare);
        }
        self.drop_backs(context.spare);
    }

    pub(crate) fn take_undrawn(&mut self) -> Option<Undrawn<'_, C::Buffer>> {
        let Face::Sheet(sheet) = &mut self.face else {
            return None;
        };
        let area = sheet.take_stale();
        (!area.is_empty()).then(|| Undrawn {
            buffer: &mut sheet.buffer,
            buffer_area: sheet.area.clone(),
            area,
        })
    }

    pub(crate) fn lend(&mut self) -> Option<Sheet<C::Buffer>> {
        let face = std::mem::replace(&mut self.face, Face::Nothing);
        match face {
            Face::Sheet(sheet) if !sheet.stale.is_empty() => {
                self.is_lent = true;
                Some(sheet)
            }
            other => {
                self.face = other;
                None
            }
        }
    }

    pub(crate) fn take_back(&mut self, sheet: Sheet<C::Buffer>) {
        self.is_lent = false;
        self.face = Face::Sheet(sheet);
    }

    pub(crate) fn draw_again(&mut self) {
        (self.is_lent, self.damage) = (false, self.cell.clone());
    }

    // The buffer on the screen cannot be drawn into. Those before it can, and lack little.
    fn sheet_for(
        &mut self,
        content: &Area,
        damage: &Area,
        context: &mut TileContext<'_, C>,
    ) -> Sheet<C::Buffer> {
        let front = match std::mem::replace(&mut self.face, Face::Nothing) {
            Face::Sheet(front) => Some(front),
            _ => None,
        };
        let most = most_pixels(content, &self.cell);
        let (area, most) = match &front {
            Some(Sheet { area, .. }) if has_room(area, content, &self.cell) => {
                (area.clone(), pixels_in(area))
            }
            Some(front) => (fitted_with_room(content, &front.shown, &self.cell), most),
            None => (fitted(content, &self.cell), most),
        };
        self.backs.extend(front);
        for back in self.backs.extract_if(.., |back| back.area != area) {
            back.put_away(context.spare);
        }
        for back in &mut self.backs {
            back.stale = back.stale.around(damage).within(&back.shown);
        }
        let is_free = |buffer: &C::Buffer| context.compositor.is_free(buffer);
        let free = (self.backs.iter().enumerate())
            .filter(|(_, back)| back.buffer.as_ref().is_some_and(is_free))
            .min_by_key(|(_, back)| pixels_in(&back.stale));
        if let Some((at, _)) = free {
            return self.backs.remove(at);
        }
        if self.backs.len() > MOST_HELD_BY_THE_SYSTEM {
            self.backs.remove(0).put_away(context.spare);
        }
        context.first_uses += 1;
        match (context.spare).take(&area, (&self.cell, most), is_free) {
            Some((area, buffer)) => Sheet {
                buffer: Some(buffer),
                ..Sheet::blank(area)
            },
            None => Sheet::blank(area),
        }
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
            Face::Color(_, color) => TileContent::Color(*color),
            Face::Sheet(Sheet {
                buffer: Some(buffer),
                area,
                is_opaque,
                ..
            }) => TileContent::Buffer {
                buffer,
                corner: area.origin(),
                is_opaque: *is_opaque,
            },
            Face::Nothing | Face::Sheet(_) => TileContent::Nothing,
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
            sheet.put_away(spare);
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
            back.put_away(spare);
        }
    }
}
