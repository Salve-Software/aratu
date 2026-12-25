//! A compositor in memory, which puts its surfaces together when a test looks at the screen.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};

use aratu_raster::{Area, Surface};
use aratu_scene::Rgba;
use aratu_surfaces::{Compositor, Errand, GroupPlace, TileContent};

const NEVER_DRAWN: u32 = 0xdead_beef;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct GroupId(u32);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TileId(GroupId, u32);

#[derive(Debug)]
pub(crate) struct Failure;

struct Memory {
    size: [u32; 2],
    pixels: Mutex<Vec<u32>>,
    showings: AtomicU32,
}

pub(crate) struct Buffer(Arc<Memory>);

// It has the pixels of a buffer, and gives them back.
pub(crate) struct Pixels<'a> {
    memory: &'a Memory,
    pixels: Vec<u32>,
}

impl Drop for Pixels<'_> {
    fn drop(&mut self) {
        *self.memory.pixels.lock().unwrap() = std::mem::take(&mut self.pixels);
    }
}

impl Surface for Pixels<'_> {
    fn size(&self) -> (u32, u32) {
        self.memory.size.into()
    }

    fn stride(&self) -> usize {
        self.memory.size[0] as usize
    }

    fn pixels(&mut self) -> &mut [u32] {
        &mut self.pixels
    }
}

enum Shown {
    Color(Rgba),
    Buffer {
        memory: Arc<Memory>,
        first_shown: [i32; 2],
        is_opaque: bool,
    },
}

impl Shown {
    fn hold(&self) {
        if let Self::Buffer { memory, .. } = self {
            memory.showings.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn release(&self) {
        if let Self::Buffer { memory, .. } = self {
            memory.showings.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

enum Told {
    Place(GroupId, GroupPlace),
    Show(TileId, Option<(Area, Shown)>),
    RemoveGroup(GroupId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) placed: u32,
    pub(crate) shown: u32,
    pub(crate) buffers: u32,
    pub(crate) groups: u32,
}

#[derive(Default)]
pub(crate) struct Screen {
    told: Vec<Told>,
    places: BTreeMap<GroupId, GroupPlace>,
    tiles: BTreeMap<TileId, (Area, Shown)>,
    made: u32,
    buffers: Vec<Weak<Memory>>,
    replaced: VecDeque<Vec<Shown>>,
    pub(crate) counts: Counts,
    pub(crate) frames_held: usize,
    pub(crate) can_scale: bool,
    pub(crate) is_slow: bool,
    pub(crate) fails_next: bool,
    errand: Option<Errand<Buffer>>,
}

impl Screen {
    fn next(&mut self) -> u32 {
        self.made += 1;
        self.made
    }

    pub(crate) fn places(&self) -> impl Iterator<Item = &GroupPlace> {
        self.places.values()
    }

    pub(crate) fn shown_tiles(&self) -> usize {
        self.tiles.len()
    }

    pub(crate) fn shown_buffers(&self) -> usize {
        let is_buffer = |shown: &&(Area, Shown)| matches!(shown.1, Shown::Buffer { .. });
        self.tiles.values().filter(is_buffer).count()
    }

    pub(crate) fn kept_buffers(&self) -> usize {
        let is_kept = |buffer: &&Weak<Memory>| buffer.strong_count() > 0;
        self.buffers.iter().filter(is_kept).count()
    }

    pub(crate) fn picture(&self, [width, height]: [u32; 2]) -> Vec<u8> {
        let window = Area::new([0, 0], [width, height]);
        let mut frame = vec![[0.0_f32; 4]; (width * height) as usize];
        let mut groups: Vec<_> = self.places.iter().collect();
        groups.sort_by_key(|(_, place)| place.order);
        for (group, place) in groups {
            let own = self.tiles.iter().filter(|(tile, _)| tile.0 == *group);
            for (area, shown) in own.map(|(_, tile)| tile) {
                let seen = area.within(&place.crop);
                assert!(
                    !seen.is_empty(),
                    "Android shows all of a tile that is out of the crop"
                );
                let reached = in_window(&seen, place).within(&window);
                for y in reached.down.clone() {
                    for x in reached.across.clone() {
                        let [right, below] = pixel_under([x, y], place);
                        if !(seen.across.contains(&right) && seen.down.contains(&below)) {
                            continue;
                        }
                        let at = [right - area.across.start, below - area.down.start];
                        let color = color_at(shown, at).map(|side| side * place.opacity);
                        let below = &mut frame[(y as u32 * width + x as u32) as usize];
                        for (channel, below) in color.iter().zip(below.iter_mut()) {
                            *below = channel + *below * (1.0 - color[3]);
                        }
                    }
                }
            }
        }
        let channel = |side: f32| (side.clamp(0.0, 1.0) * 255.0).round() as u8;
        frame.iter().flatten().map(|side| channel(*side)).collect()
    }
}

fn in_window(area: &Area, place: &GroupPlace) -> Area {
    let edge = |axis: usize, at: i32| place.position[axis] as f32 + at as f32 * place.scale[axis];
    let range = |axis: usize, from: i32, to: i32| {
        edge(axis, from).floor() as i32..edge(axis, to).ceil() as i32
    };
    Area {
        across: range(0, area.across.start, area.across.end),
        down: range(1, area.down.start, area.down.end),
    }
}

fn pixel_under(at: [i32; 2], place: &GroupPlace) -> [i32; 2] {
    [0, 1].map(|axis| {
        let from = (at[axis] - place.position[axis]) as f32 + 0.5;
        (from / place.scale[axis]).floor() as i32
    })
}

fn color_at(shown: &Shown, [x, y]: [i32; 2]) -> [f32; 4] {
    match shown {
        Shown::Color(Rgba([r, g, b, a])) => {
            let alpha = f32::from(*a) / 255.0;
            let [r, g, b] = [r, g, b].map(|side| f32::from(*side) / 255.0 * alpha);
            [r, g, b, alpha]
        }
        Shown::Buffer {
            memory,
            first_shown: [right, below],
            is_opaque,
        } => {
            let [x, y] = [x + right, y + below];
            let at = y as usize * memory.size[0] as usize + x as usize;
            let pixel = memory.pixels.lock().unwrap()[at];
            assert_ne!(pixel, NEVER_DRAWN, "({x}, {y}) of a tile was not drawn");
            let color = pixel.to_le_bytes();
            assert!(!is_opaque || color[3] == u8::MAX, "{color:?} is not opaque");
            color.map(|side| f32::from(side) / 255.0)
        }
    }
}

impl Compositor for Screen {
    type Error = Failure;
    type Group = GroupId;
    type Tile = TileId;
    type Buffer = Buffer;
    type Pixels<'a> = Pixels<'a>;

    fn can_scale(&self) -> bool {
        self.can_scale
    }

    fn create_group(&mut self) -> Result<GroupId, Failure> {
        self.counts.groups += 1;
        Ok(GroupId(self.next()))
    }

    fn remove_group(&mut self, group: GroupId) {
        self.told.push(Told::RemoveGroup(group));
    }

    fn create_tile(&mut self, group: &GroupId) -> Result<TileId, Failure> {
        Ok(TileId(*group, self.next()))
    }

    fn remove_tile(&mut self, tile: TileId) {
        self.told.push(Told::Show(tile, None));
    }

    fn create_buffer(&mut self, size: [u32; 2]) -> Result<Buffer, Failure> {
        self.counts.buffers += 1;
        let memory = Arc::new(Memory {
            size,
            pixels: Mutex::new(vec![NEVER_DRAWN; (size[0] * size[1]) as usize]),
            showings: AtomicU32::new(0),
        });
        self.buffers.push(Arc::downgrade(&memory));
        Ok(Buffer(memory))
    }

    fn is_free(&self, buffer: &Buffer) -> bool {
        buffer.0.showings.load(Ordering::Relaxed) == 0
    }

    fn pixels<'a>(&mut self, buffer: &'a mut Buffer) -> Result<Pixels<'a>, Failure> {
        assert!(self.is_free(buffer), "it is on the screen");
        Ok(Pixels {
            pixels: std::mem::take(&mut buffer.0.pixels.lock().unwrap()),
            memory: &buffer.0,
        })
    }

    fn send(&mut self, errand: Errand<Buffer>) {
        assert!(self.errand.replace(errand).is_none(), "one at a time");
    }

    fn receive(&mut self, is_awaited: bool) -> Result<Option<Errand<Buffer>>, Failure> {
        if self.is_slow && !is_awaited {
            return Ok(None);
        }
        let mut errand = self.errand.take().expect("something to wait for");
        if std::mem::take(&mut self.fails_next) {
            return Err(Failure);
        }
        let mut buffer = match errand.buffer().take() {
            Some(buffer) => buffer,
            None => self.create_buffer(errand.size())?,
        };
        errand.draw(&mut self.pixels(&mut buffer)?);
        *errand.buffer() = Some(buffer);
        Ok(Some(errand))
    }

    fn place(&mut self, group: &mut GroupId, place: &GroupPlace) {
        self.counts.placed += 1;
        self.told.push(Told::Place(*group, place.clone()));
    }

    fn show(
        &mut self,
        tile: &mut TileId,
        area: &Area,
        content: TileContent<'_, Buffer>,
    ) -> Result<(), Failure> {
        self.counts.shown += 1;
        let shown = match content {
            TileContent::Nothing => None,
            TileContent::Color(color) => Some(Shown::Color(color)),
            TileContent::Buffer {
                buffer,
                corner,
                is_opaque,
            } => {
                assert!(
                    Area::new(corner, buffer.0.size).has(area),
                    "past its pixels"
                );
                let from = [0, 1].map(|axis| area.origin()[axis] - corner[axis]);
                Some(Shown::Buffer {
                    memory: Arc::clone(&buffer.0),
                    first_shown: from,
                    is_opaque,
                })
            }
        };
        if let Some(shown) = &shown {
            shown.hold();
        }
        let shown = shown.map(|shown| (area.clone(), shown));
        self.told.push(Told::Show(*tile, shown));
        Ok(())
    }

    fn commit(&mut self) {
        let mut replaced = Vec::new();
        for told in std::mem::take(&mut self.told) {
            match told {
                Told::Place(group, place) => drop(self.places.insert(group, place)),
                Told::RemoveGroup(group) => {
                    self.places.remove(&group);
                    let own = |tile: &TileId| tile.0 == group;
                    assert!(!self.tiles.keys().any(own), "its tiles leave before it");
                }
                Told::Show(tile, shown) => {
                    let before = match shown {
                        Some(shown) => self.tiles.insert(tile, shown),
                        None => self.tiles.remove(&tile),
                    };
                    replaced.extend(before.map(|(_, before)| before));
                }
            }
        }
        self.replaced.push_back(replaced);
        while self.replaced.len() > self.frames_held {
            let free = self.replaced.pop_front().into_iter().flatten();
            free.for_each(|shown| shown.release());
        }
    }
}
