//! The color behind all of the groups. None is drawn over it, so each looks the same wherever it goes.

use aratu_raster::Area;
use aratu_scene::Rgba;

use crate::compositor::{Compositor, GroupPlace, TileContent};

const UNDER_THE_GROUPS: i32 = -1;

pub(crate) struct Backdrop<C: Compositor>(Option<Shown<C>>);

struct Shown<C: Compositor> {
    group: C::Group,
    tile: C::Tile,
    color: Rgba,
}

impl<C: Compositor> Default for Backdrop<C> {
    fn default() -> Self {
        Self(None)
    }
}

impl<C: Compositor> Backdrop<C> {
    pub(crate) fn show(
        &mut self,
        compositor: &mut C,
        window: &Area,
        color: Rgba,
    ) -> Result<(), C::Error> {
        if let Some(shown) = &mut self.0 {
            return shown.recolor(compositor, window, color);
        }
        let group = compositor.create_group()?;
        let place = GroupPlace {
            order: UNDER_THE_GROUPS,
            position: [0, 0],
            crop: window.clone(),
            opacity: 1.0,
        };
        compositor.place(&group, &place);
        let shown = self.0.insert(Shown {
            tile: compositor.create_tile(&group)?,
            group,
            color: Rgba::TRANSPARENT,
        });
        shown.recolor(compositor, window, color)
    }

    pub(crate) fn remove(&mut self, compositor: &mut C) {
        if let Some(Shown { group, tile, .. }) = self.0.take() {
            compositor.remove_tile(tile);
            compositor.remove_group(group);
        }
    }
}

impl<C: Compositor> Shown<C> {
    fn recolor(&mut self, compositor: &mut C, window: &Area, color: Rgba) -> Result<(), C::Error> {
        if std::mem::replace(&mut self.color, color) == color {
            return Ok(());
        }
        let content = match color {
            Rgba([.., 0]) => TileContent::Nothing,
            color => TileContent::Color(color),
        };
        compositor.show(&mut self.tile, window, content)
    }
}
