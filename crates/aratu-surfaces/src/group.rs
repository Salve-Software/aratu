//! Layers that go together, and the tiles that show them.

use std::cmp::Reverse;

use aratu_raster::{Area, Content};
use aratu_scene::Placement;

use crate::arrangement::{Arrangement, Lead, Span};
use crate::changes::{Changes, Damage};
use crate::compositor::{Compositor, GroupPlace};
use crate::tiles::{SpareBuffers, Tile, pixels_in};
use crate::view::View;

type Member = (u32, Placement);

pub(crate) struct Group<C: Compositor> {
    pub(crate) lead: Lead,
    pub(crate) members: Vec<Member>,
    pub(crate) tiles: Vec<Tile<C>>,
    surface: Option<C::Group>,
    place: Option<GroupPlace>,
    is_placed: bool,
    scrolls: [bool; 2],
}

impl<C: Compositor> Group<C> {
    pub(crate) fn new(lead: Lead) -> Self {
        Self {
            lead,
            members: Vec::new(),
            tiles: Vec::new(),
            surface: None,
            place: None,
            is_placed: false,
            scrolls: [false; 2],
        }
    }

    pub(crate) fn crop(&self) -> Area {
        (self.place.as_ref()).map_or(Area::EMPTY, |place| place.crop.clone())
    }

    pub(crate) fn area_around(&self, [width, height]: [i32; 2], tiles: i32) -> Area {
        let crop = self.crop();
        let [beside, below] = self.scrolls.map(i32::from);
        let (across, down) = (tiles * width * beside, tiles * height * below);
        Area {
            across: crop.across.start - across..crop.across.end + across,
            down: crop.down.start - down..crop.down.end + down,
        }
    }

    pub(crate) fn tile_at(&mut self, cell: Area) -> &mut Tile<C> {
        let known = self.tiles.iter().position(|tile| tile.cell == cell);
        let at = known.unwrap_or_else(|| {
            self.tiles.push(Tile::new(cell));
            self.tiles.len() - 1
        });
        &mut self.tiles[at]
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
        for tile in &mut self.tiles {
            tile.damage = tile.damage.around(&damage.within(&tile.cell));
        }
        self.members.clear();
        self.members.extend_from_slice(members);
        self.scrolls = span.scrolls;
        if self.place.as_ref() != Some(&span.place) {
            self.place = Some(span.place.clone());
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
        for tile in self.tiles.iter_mut().filter(|tile| tile.is_in(&place.crop)) {
            tile.show(compositor, surface)?;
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
        for (from, group) in before.iter().enumerate() {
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

fn parts_outside(area: &Area, other: &Area) -> [Area; 4] {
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
        let (was, is) = (shown(was), shown(is));
        pixels += pixels_in(&is);
        if was != is {
            let parts = [parts_outside(&was, &is), parts_outside(&is, &was)];
            parts.iter().flatten().for_each(|part| damage.add(part));
        }
    }
    pixels
}
