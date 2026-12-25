//! Layers that go together, and the tiles that show them.

use std::cmp::Reverse;

use aratu_raster::{Area, Content, areas_cut_by};
use aratu_scene::{Clip, LayerId, Placement, Rgba};

use crate::arrangement::masked::Cover;
use crate::arrangement::{Arrangement, Lead, Span};
use crate::buffers::SpareBuffers;
use crate::changes::{Changes, Damage};
use crate::compositor::{Compositor, GroupPlace};
use crate::tiles::Tile;
use crate::view::View;

const SAME_CORNER: f32 = 0.125;

type Member = (u32, Placement);

pub(crate) struct Group<C: Compositor> {
    pub(crate) lead: Lead,
    pub(crate) members: Vec<Member>,
    pub(crate) tiles: Vec<Tile<C>>,
    pub(crate) content: Area,
    pub(crate) sight: Area,
    pub(crate) over: Option<Cover>,
    pub(crate) clear: Rgba,
    surface: Option<C::Group>,
    place: Option<GroupPlace>,
    is_placed: bool,
    scrolls: [bool; 2],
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

fn cut_alike(one: &Clip, other: &Clip, scale: f32) -> bool {
    let [one, other] = [one, other].map(|clip| clip.in_pixels(scale));
    let is_same = |one: f32, other: f32| (one - other).abs() < SAME_CORNER;
    one.rect == other.rect
        && one.corners() == other.corners()
        && (one.round_corners().zip(other.round_corners())).all(|(one, other)| {
            let ([x, y], [other_x, other_y]) = (one.center, other.center);
            is_same(one.radius, other.radius) && is_same(x, other_x) && is_same(y, other_y)
        })
}

impl<C: Compositor> Group<C> {
    pub(crate) fn new(lead: Lead) -> Self {
        Self {
            lead,
            members: Vec::new(),
            tiles: Vec::new(),
            content: Area::EMPTY,
            sight: Area::EMPTY,
            over: None,
            clear: Rgba::TRANSPARENT,
            surface: None,
            place: None,
            is_placed: false,
            scrolls: [false; 2],
        }
    }

    pub(crate) fn mask_under(&self) -> Option<LayerId> {
        self.over.as_ref().map(|over| over.base)
    }

    pub(crate) fn has_cell(&self, cell: &Area) -> bool {
        let over = self.over.as_ref();
        over.is_none_or(|over| over.parts.contains(cell))
    }

    pub(crate) fn make_tiles(&mut self, area: &Area, size: [i32; 2]) {
        match self.over.clone() {
            Some(Cover { parts, .. }) => {
                let parts = parts
                    .into_iter()
                    .filter(|part| !part.within(area).is_empty());
                parts.for_each(|part| self.make_tile(part));
            }
            None => cells_in(area, size).for_each(|cell| self.make_tile(cell)),
        }
    }

    pub(crate) fn area_around(&self, [width, height]: [i32; 2], tiles: i32) -> Area {
        let sight = &self.sight;
        let [beside, below] = self.scrolls.map(i32::from);
        let (across, down) = (tiles * width * beside, tiles * height * below);
        Area {
            across: sight.across.start - across..sight.across.end + across,
            down: sight.down.start - down..sight.down.end + down,
        }
    }

    fn make_tile(&mut self, cell: Area) {
        let has_content = !self.content.within(&cell).is_empty();
        if has_content && !self.tiles.iter().any(|tile| tile.cell == cell) {
            self.tiles.push(Tile::new(cell));
        }
    }

    // In a group that is shown in another size, the same corners come out a little other in each
    // frame.
    pub(crate) fn keep_corners(&self, members: &mut [Member], scale: f32) {
        for ((known, before), (index, now)) in self.members.iter().zip(members) {
            let clips = before.clip.zip(now.clip).filter(|_| known == index);
            if clips.is_some_and(|(before, now)| cut_alike(&before, &now, scale)) {
                now.clip = before.clip;
            }
        }
    }

    pub(crate) fn update(
        &mut self,
        (view, arrangement): (&View<'_>, &Arrangement),
        (span, changes): (&Span, &Changes),
        damage: &mut Damage,
    ) {
        let members = &arrangement.members[span.members.clone()];
        damage.clear();
        if self.members != members {
            compare((view, arrangement), &self.members, members, damage);
        }
        for layer in changes.layers() {
            let places = [&self.members[..], members].map(|members| {
                let own = members.iter().find(|(index, _)| *index == layer);
                own.map(|(_, place)| place)
            });
            for rect in changes.of(layer) {
                for place in places.into_iter().flatten() {
                    damage.add(&view.reached(rect, place));
                }
            }
        }
        let clear = if span.over.is_some() {
            view.clear
        } else {
            Rgba::TRANSPARENT
        };
        if std::mem::replace(&mut self.clear, clear) != clear {
            self.tiles.iter_mut().for_each(Tile::draw_again);
        }
        for tile in &mut self.tiles {
            tile.damage = tile.damage.around(&damage.within(&tile.cell));
        }
        self.members.clear();
        self.members.extend_from_slice(members);
        self.scrolls = span.scrolls;
        self.over.clone_from(&span.over);
        (self.content, self.sight) = (span.content.clone(), span.place.crop.clone());
        let place = GroupPlace {
            crop: span.place.crop.within(&span.content),
            ..span.place.clone()
        };
        if self.place.as_ref() != Some(&place) {
            self.place = Some(place);
            self.is_placed = false;
        }
    }

    pub(crate) fn show(&mut self, compositor: &mut C) -> Result<(), C::Error> {
        let Some(place) = &self.place else {
            return Ok(());
        };
        let surface = match &mut self.surface {
            Some(surface) => surface,
            none => none.insert(compositor.create_group()?),
        };
        if !std::mem::replace(&mut self.is_placed, true) {
            compositor.place(surface, place);
        }
        let is_in_sight =
            |tile: &&mut Tile<C>| tile.is_in(&self.sight) && tile.is_in(&self.content);
        for tile in self.tiles.iter_mut().filter(is_in_sight) {
            tile.show_through(&place.crop, compositor, surface)?;
        }
        Ok(())
    }

    pub(crate) fn remove(self, compositor: &mut C, spare: &mut SpareBuffers<C::Buffer>) {
        for tile in self.tiles {
            tile.remove(compositor, spare);
        }
        if let Some(surface) = self.surface {
            compositor.remove_group(surface);
        }
    }
}

fn is_same_but_cut(one: &Member, other: &Member) -> bool {
    let uncut = |(index, place): &Member| {
        (
            *index,
            Placement {
                clip: None,
                ..*place
            },
        )
    };
    uncut(one) == uncut(other)
}

// Gives each new group the tiles of the one before that save the most drawing. Its lead may have
// been another: a page that starts to move takes along what was drawn of it at rest.
pub(crate) fn regroup<C: Compositor>(
    before: Vec<Group<C>>,
    (view, arrangement): (&View<'_>, &Arrangement),
    compositor: &mut C,
    spare: &mut SpareBuffers<C::Buffer>,
) -> Vec<Group<C>> {
    let heirs = heirs(&before, (view, arrangement));
    let mut before: Vec<_> = before.into_iter().map(Some).collect();
    let mut groups = Vec::with_capacity(heirs.len());
    for (span, heir) in arrangement.groups.iter().zip(heirs) {
        let heir = heir.and_then(|from| before[from].take());
        let mut group = heir.unwrap_or_else(|| Group::new(span.lead));
        group.lead = span.lead;
        groups.push(group);
    }
    for group in before.into_iter().flatten() {
        group.remove(compositor, spare);
    }
    groups
}

fn heirs<C: Compositor>(
    before: &[Group<C>],
    (view, arrangement): (&View<'_>, &Arrangement),
) -> Vec<Option<usize>> {
    let (mut pairs, mut damage) = (Vec::new(), Damage::default());
    for (at, span) in arrangement.groups.iter().enumerate() {
        let members = &arrangement.members[span.members.clone()];
        let mask = span.over.as_ref().map(|over| over.base);
        for (from, group) in before.iter().enumerate() {
            if group.mask_under() != mask {
                continue;
            }
            damage.clear();
            let kept = compare((view, arrangement), &group.members, members, &mut damage);
            let saved = kept.saturating_sub(damage.pixels());
            if saved > 0 || group.lead == span.lead {
                pairs.push((saved, at, from));
            }
        }
    }
    pairs.sort_by_key(|(saved, ..)| Reverse(*saved));
    let mut heirs = vec![None; arrangement.groups.len()];
    for (_, at, from) in pairs {
        if heirs[at].is_none() && !heirs.contains(&Some(from)) {
            heirs[at] = Some(from);
        }
    }
    heirs
}

// Adds what looks different in a group that has other members now, and returns how many pixels of
// it are of those that stayed.
fn compare(
    (view, arrangement): (&View<'_>, &Arrangement),
    before: &[Member],
    now: &[Member],
    damage: &mut Damage,
) -> u64 {
    let shown = |member: &Member| arrangement.area_shown(view, member);
    let mut add_unless_hidden = |members: &[Member], at: usize| {
        let (area, above) = (shown(&members[at]), &members[at + 1..]);
        let above = view.raster.content(above, &area);
        if !matches!(above, Content::Painted { area: covered, is_opaque: true } if covered == area)
        {
            damage.add(&area);
        }
    };
    let mut kept = Vec::new();
    let mut next = 0;
    for (at, member) in before.iter().enumerate() {
        let mut left = now[next..].iter();
        let Some(skipped) = left.position(|other| is_same_but_cut(member, other)) else {
            add_unless_hidden(before, at);
            continue;
        };
        (next..next + skipped).for_each(|new| add_unless_hidden(now, new));
        kept.push((member, &now[next + skipped]));
        next += skipped + 1;
    }
    (next..now.len()).for_each(|new| add_unless_hidden(now, new));
    let mut pixels = 0;
    for (was, is) in kept {
        if was.1.clip != is.1.clip {
            let corners = [was, is].into_iter().filter_map(|(_, place)| place.clip);
            let corners = corners.flat_map(|clip| areas_cut_by(clip, view.scale()));
            corners.for_each(|cut| damage.add(&cut));
        }
        let (was, is) = (shown(was), shown(is));
        pixels += is.pixels();
        if was != is {
            let parts = [was.outside(&is), is.outside(&was)];
            parts.iter().flatten().for_each(|part| damage.add(part));
        }
    }
    pixels
}
