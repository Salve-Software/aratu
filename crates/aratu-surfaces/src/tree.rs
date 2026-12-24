//! The groups of a scene on the screen, brought up to date by each message.

use std::time::Instant;

use aratu_raster::{Area, Part, Raster};
use aratu_render::{SceneChanges, SceneMirror, Viewport};
use aratu_scene::{Placement, Rgba};

use crate::arrangement::{Arrangement, Lead, Span};
use crate::changes::{Changes, Damage};
use crate::compositor::{Compositor, GroupPlace};
use crate::tiles::{SpareBuffers, Tile, TileContext, pixels_in};

const TILES_DOWN_THE_WINDOW: u32 = 4;
const TILE_STEP: u32 = 64;
const TILES_AHEAD: i32 = 1;
const TILES_KEPT: i32 = 2;

/// Shows a scene through a compositor. Each frame costs what its message changed: what only moves is
/// not drawn again.
pub struct SurfaceTree<C: Compositor> {
    compositor: C,
    raster: Raster,
    arrangement: Arrangement,
    groups: Vec<Group<C>>,
    changes: Changes,
    damage: Damage,
    spare: SpareBuffers<C::Buffer>,
    viewport: Option<Viewport>,
    clear: Rgba,
    frame: u64,
}

struct Group<C: Compositor> {
    lead: Lead,
    surface: C::Group,
    sent: Option<GroupPlace>,
    members: Vec<(u32, Placement)>,
    scrolls: [bool; 2],
    clear: Rgba,
    tiles: Vec<Tile<C>>,
}

/// What a frame took: the pixels it drew, and the groups there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameWork {
    pub pixels: u64,
    pub groups: usize,
}

fn tile_size(viewport: Viewport) -> [i32; 2] {
    let down = viewport.height.div_ceil(TILES_DOWN_THE_WINDOW);
    [viewport.width, down.next_multiple_of(TILE_STEP)].map(|side| side.max(1) as i32)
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

impl<C: Compositor> Group<C> {
    fn crop(&self) -> Area {
        (self.sent.as_ref()).map_or(Area::EMPTY, |place| place.crop.clone())
    }

    fn area_around(&self, [width, height]: [i32; 2], tiles: i32) -> Area {
        let crop = self.crop();
        let [beside, below] = self.scrolls.map(i32::from);
        let (across, down) = (tiles * width * beside, tiles * height * below);
        Area {
            across: crop.across.start - across..crop.across.end + across,
            down: crop.down.start - down..crop.down.end + down,
        }
    }

    fn tile_at(&mut self, cell: Area) -> &mut Tile<C> {
        let known = self.tiles.iter().position(|tile| tile.cell == cell);
        let at = known.unwrap_or_else(|| {
            self.tiles.push(Tile::new(cell));
            self.tiles.len() - 1
        });
        &mut self.tiles[at]
    }

    fn remove(self, compositor: &mut C, spare: &mut SpareBuffers<C::Buffer>) {
        for tile in self.tiles {
            tile.remove(compositor, spare);
        }
        compositor.remove_group(self.surface);
    }
}

impl<C: Compositor> SurfaceTree<C> {
    pub fn new(compositor: C) -> Self {
        Self {
            compositor,
            raster: Raster::default(),
            arrangement: Arrangement::default(),
            groups: Vec::new(),
            changes: Changes::default(),
            damage: Damage::default(),
            spare: SpareBuffers::default(),
            viewport: None,
            clear: Rgba::TRANSPARENT,
            frame: 0,
        }
    }

    pub fn compositor(&self) -> &C {
        &self.compositor
    }

    pub fn compositor_mut(&mut self) -> &mut C {
        &mut self.compositor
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
        self.changes.clear();
        let changes = &mut self.changes;
        (self.raster).apply(message, |layer, rect| changes.push(layer as u32, rect));
        message.clear();
        self.raster.advance_tracks(now);
        self.clear = clear;
        self.show_scene()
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

    fn show_scene(&mut self) -> Result<FrameWork, C::Error> {
        let Some(viewport) = self.raster.scene().viewport() else {
            return Ok(FrameWork::default());
        };
        if self.viewport.replace(viewport) != Some(viewport) {
            self.remove_groups();
        }
        let window = Area::new([0, 0], [viewport.width, viewport.height]);
        (self.arrangement).update(&self.raster, viewport.scale, &window, &self.changes);
        self.match_groups()?;
        self.frame += 1;
        for at in 0..self.groups.len() {
            let span = self.arrangement.groups[at].clone();
            self.update_group(at, &span);
            self.update_tiles(at, tile_size(viewport))?;
        }
        let pixels = self.draw_tiles()?;
        self.show_tiles()?;
        self.compositor.commit();
        Ok(FrameWork {
            pixels,
            groups: self.groups.len(),
        })
    }

    fn match_groups(&mut self) -> Result<(), C::Error> {
        let mut before = std::mem::take(&mut self.groups);
        for span in &self.arrangement.groups {
            let known = before.iter().position(|group| group.lead == span.lead);
            let group = match known {
                Some(at) => before.swap_remove(at),
                None => Group {
                    lead: span.lead,
                    surface: self.compositor.create_group()?,
                    sent: None,
                    members: Vec::new(),
                    scrolls: span.scrolls,
                    clear: Rgba::TRANSPARENT,
                    tiles: Vec::new(),
                },
            };
            self.groups.push(group);
        }
        for group in before {
            group.remove(&mut self.compositor, &mut self.spare);
        }
        Ok(())
    }

    fn update_group(&mut self, at: usize, span: &Span) {
        let members = &self.arrangement.members[span.members.clone()];
        self.damage.clear();
        let group = &mut self.groups[at];
        let is_base = at == 0;
        let clear = if is_base {
            self.clear
        } else {
            Rgba::TRANSPARENT
        };
        if group.members != members {
            add_member_changes(&self.raster, &group.members, members, &mut self.damage);
        }
        for layer in self.changes.layers() {
            let places = [&group.members[..], members].map(|members| {
                let own = members.iter().find(|(index, _)| *index == layer);
                own.map(|(_, place)| place)
            });
            for rect in self.changes.of(layer) {
                for place in places.into_iter().flatten() {
                    self.damage.add(&self.raster.area_reached(rect, place));
                }
            }
        }
        let is_recolored = std::mem::replace(&mut group.clear, clear) != clear;
        for tile in &mut group.tiles {
            let damage = if is_recolored {
                tile.cell.clone()
            } else {
                self.damage.within(&tile.cell)
            };
            tile.damage = tile.damage.around(&damage);
        }
        group.members.clear();
        group.members.extend_from_slice(members);
        group.scrolls = span.scrolls;
        if group.sent.as_ref() != Some(&span.place) {
            self.compositor.place(&group.surface, &span.place);
            group.sent = Some(span.place.clone());
        }
    }

    fn update_tiles(&mut self, at: usize, tile: [i32; 2]) -> Result<(), C::Error> {
        let group = &mut self.groups[at];
        let sight = group.crop();
        for cell in cells_in(&sight, tile) {
            group.tile_at(cell);
        }
        let kept = group.area_around(tile, TILES_KEPT);
        let mut context = TileContext {
            compositor: &mut self.compositor,
            raster: &self.raster,
            spare: &mut self.spare,
            layers: &group.members,
            clear: group.clear,
            frame: self.frame,
        };
        let mut next = 0;
        while let Some(tile) = group.tiles.get_mut(next) {
            if tile.is_in(&sight) {
                tile.update_face(&mut context)?;
            } else if tile.is_in(&kept) {
                tile.hide(context.compositor)?;
            } else {
                let gone = group.tiles.swap_remove(next);
                gone.remove(context.compositor, context.spare);
                continue;
            }
            next += 1;
        }
        Ok(())
    }

    // All that is new in a frame goes to the threads together.
    fn draw_tiles(&mut self) -> Result<u64, C::Error> {
        let mut parts = Vec::new();
        for group in &mut self.groups {
            for tile in &mut group.tiles {
                let Some(undrawn) = tile.take_undrawn() else {
                    continue;
                };
                let part = Part {
                    layers: &group.members,
                    clear: group.clear,
                    corner: undrawn.buffer_corner,
                    area: undrawn.area,
                };
                parts.push((self.compositor.pixels(undrawn.buffer)?, part));
            }
        }
        let pixels = parts.iter().map(|(_, part)| pixels_in(&part.area)).sum();
        if pixels > 0 {
            let parts = parts.iter_mut().map(|(pixels, part)| (pixels, &*part));
            self.raster.draw_parts(parts);
        }
        Ok(pixels)
    }

    fn show_tiles(&mut self) -> Result<(), C::Error> {
        for group in &mut self.groups {
            let sight = group.crop();
            for tile in group.tiles.iter_mut().filter(|tile| tile.is_in(&sight)) {
                tile.show(&mut self.compositor, &group.surface)?;
            }
        }
        Ok(())
    }

    /// Draws one tile that is about to come in sight. Returns `false` when none was left.
    pub fn prepare(&mut self) -> Result<bool, C::Error> {
        let Some(viewport) = self.viewport else {
            return Ok(false);
        };
        let size = tile_size(viewport);
        for group in &mut self.groups {
            let ahead = group.area_around(size, TILES_AHEAD);
            for cell in cells_in(&ahead, size) {
                group.tile_at(cell);
            }
            let is_next = |tile: &&mut Tile<C>| !tile.damage.is_empty() && tile.is_in(&ahead);
            if let Some(tile) = group.tiles.iter_mut().find(is_next) {
                tile.update_face(&mut TileContext {
                    compositor: &mut self.compositor,
                    raster: &self.raster,
                    spare: &mut self.spare,
                    layers: &group.members,
                    clear: group.clear,
                    frame: self.frame,
                })?;
                self.draw_tiles()?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Frees the buffers that only frames in a row need, except where the next change is likely, and
    /// puts what no longer moves back together.
    pub fn rest(&mut self) -> Result<(), C::Error> {
        if !self.arrangement.has_settled() {
            self.arrangement.settle();
            self.changes.clear();
            self.show_scene()?;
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
        self.spare.clear();
    }
}

fn add_member_changes(
    raster: &Raster,
    before: &[(u32, Placement)],
    now: &[(u32, Placement)],
    damage: &mut Damage,
) {
    let mut add = |(index, place): &(u32, Placement)| {
        if let Some(bounds) = raster.bounds(*index) {
            damage.add(&raster.area_reached(bounds, place));
        }
    };
    let mut next = 0;
    for member in before {
        match now[next..].iter().position(|other| other == member) {
            Some(skipped) => {
                now[next..next + skipped].iter().for_each(&mut add);
                next += skipped + 1;
            }
            None => add(member),
        }
    }
    now[next..].iter().for_each(add);
}
