//! A layer of the scene, which Core Animation has while something of it is near sight.

use aratu_render::SyncStats;
use aratu_scene::{Images, Layer, Placement, Rect};

use super::holder::Holder;
use super::images::ImageSurfaces;
use super::layer_nodes::{AHEAD, KEPT, NEAR, Resources};
use super::leeway::Leeway;
use super::shown::Shown;
use super::sight::{Screen, content_of, is_content_in, is_transparent};
use crate::pages::{NewText, Pages};

#[derive(Default)]
pub(super) struct SceneLayer {
    pub(super) shown: Option<Shown>,
    content: Rect,
    placed: Option<Placement>,
    is_blank: bool,
    pub(super) track_changed: bool,
    made_along_its_track_for: Option<Rect>,
    has_at_most_moved: bool,
    pub(super) leeway: Option<Leeway>,
}

impl SceneLayer {
    // Returns how many texels its new text takes.
    pub(super) fn sync(
        &mut self,
        layer: &mut Layer,
        resources: &mut Resources<'_>,
        pages: &mut Pages,
        stats: &mut SyncStats,
    ) -> NewText {
        let was_blank = std::mem::replace(&mut self.is_blank, is_bare(layer));
        self.has_at_most_moved = was_blank == self.is_blank && layer.has_at_most_moved();
        if self.has_at_most_moved && self.goes_along(layer, resources.screen.rect, stats) {
            return NewText::default();
        }
        self.leeway = None;
        self.track_changed = layer.take_track_change();
        if self.is_blank {
            if !was_blank {
                self.sync_shown(layer, resources, pages, stats);
            }
            self.placed = None;
            layer.forget_changes();
            return NewText::default();
        }
        if was_blank || has_new_content(layer) || layer.shapes().is_some() {
            self.content = content_of(layer);
        }
        if was_blank && let Some(shown) = &mut self.shown {
            shown.holder.put(&layer.placement());
            self.renew(layer);
        }
        let is_as_before = !(was_blank || self.track_changed || has_new_content(layer));
        if !(is_as_before && self.has_all_along_its_track(layer, resources)) {
            self.made_along_its_track_for = None;
            self.follow_sight(layer, resources, pages);
        }
        self.sync_shown(layer, resources, pages, stats)
    }

    fn has_all_along_its_track(&self, layer: &Layer, resources: &Resources<'_>) -> bool {
        let is_on_its_way = layer.track_by(|| resources.screen.now).is_some();
        is_on_its_way && self.made_along_its_track_for == Some(resources.screen.rect)
    }

    fn goes_along(&mut self, layer: &mut Layer, screen: Rect, stats: &mut SyncStats) -> bool {
        let Some(leeway) = self.leeway.filter(|leeway| leeway.is_for(screen)) else {
            return false;
        };
        if layer.offset_changed()
            && let Some(before) = self.placed
        {
            let place = layer.placement();
            if !leeway.holds(&before, &place) {
                return false;
            }
            if let Some(shown) = &mut self.shown {
                shown.holder.go_to(&place, stats);
            }
            self.placed = Some(place);
        }
        layer.take_offset_change();
        self.track_changed = false;
        true
    }

    fn sync_shown(
        &mut self,
        layer: &mut Layer,
        resources: &mut Resources<'_>,
        pages: &mut Pages,
        stats: &mut SyncStats,
    ) -> NewText {
        let placement = layer.placement();
        let before = self.placed.replace(placement).unwrap_or(placement);
        let Some(shown) = &mut self.shown else {
            layer.forget_changes();
            return NewText::default();
        };
        let changed = (has_new_content(layer), self.track_changed);
        shown.sync(layer, &before, changed, resources, stats);
        let runs = shown.runs();
        runs.map_or_else(NewText::default, |runs| {
            let stretch = layer.stretch();
            runs.plan(&mut layer.glyphs, stretch, pages, resources.scale)
        })
    }

    fn renew(&mut self, layer: &mut Layer) {
        layer.invalidate();
        self.track_changed = layer.take_track_change();
    }

    fn follow_sight(
        &mut self,
        layer: &mut Layer,
        resources: &mut Resources<'_>,
        pages: &mut Pages,
    ) {
        let screen = &resources.screen;
        if self.shown.is_none() {
            if self.is_within(NEAR, layer, screen) {
                self.make(layer);
            }
        } else if !self.is_kept(layer, screen)
            && let Some(shown) = self.shown.take()
        {
            shown.leave(pages);
        }
    }

    fn is_kept(&self, layer: &Layer, screen: &Screen) -> bool {
        let area = screen.part_of(layer, KEPT);
        area.is_some_and(|area| is_content_in(self.content, layer, area))
    }

    fn is_within(&self, around: f32, layer: &Layer, screen: &Screen) -> bool {
        let area = screen.part_of(layer, around);
        area.is_some_and(|area| is_content_in(self.content, layer, area))
            && !is_transparent(layer, screen.now)
    }

    fn make(&mut self, layer: &mut Layer) {
        let place = self.placed.unwrap_or(layer.placement());
        self.shown = Some(Shown::new(layer, &place));
        self.renew(layer);
    }

    // Returns whether all that is near was made.
    pub(super) fn make_ahead(
        &mut self,
        layer: &mut Layer,
        resources: &mut Resources<'_>,
        pages: &mut Pages,
        groups_left: &mut usize,
        stats: &mut SyncStats,
    ) -> (bool, NewText) {
        let mut new_text = NewText::default();
        if self.leeway.is_some() || self.made_along_its_track_for.is_some() {
            return (true, new_text);
        }
        let is_to_be_made = || self.is_within(AHEAD[0], layer, &resources.screen);
        if self.is_blank || self.shown.is_none() && !is_to_be_made() {
            self.note_all_made(layer, resources);
            return (true, new_text);
        }
        if self.shown.is_none() {
            if *groups_left == 0 {
                return (false, new_text);
            }
            *groups_left -= 1;
            self.make(layer);
            new_text = self.sync_shown(layer, resources, pages, stats);
        }
        let Some(shown) = &mut self.shown else {
            return (true, new_text);
        };
        let is_done = shown.make_ahead(layer, resources, groups_left, stats);
        if is_done {
            self.note_all_made(layer, resources);
        }
        (is_done, new_text)
    }

    fn note_all_made(&mut self, layer: &Layer, resources: &Resources<'_>) {
        let (shown, screen) = (self.shown.as_ref(), &resources.screen);
        if layer.track_by(|| screen.now).is_some() {
            self.made_along_its_track_for = Some(screen.rect);
        } else if self.has_at_most_moved {
            self.leeway = Leeway::of(layer, shown, self.content, screen);
        }
    }

    pub(super) fn is_blank(&self) -> bool {
        self.is_blank
    }

    pub(super) fn is_to_be_stacked(&self) -> bool {
        let shown = self.shown.as_ref().filter(|_| !self.is_blank);
        shown.is_some_and(|shown| shown.holder.place_in_stack().is_none())
    }

    pub(super) fn holder_mut(&mut self) -> Option<&mut Holder> {
        self.shown.as_mut().map(|shown| &mut shown.holder)
    }

    pub(super) fn drop_if_blank(&mut self, pages: &mut Pages) {
        if self.is_blank
            && let Some(shown) = self.shown.take()
        {
            shown.leave(pages);
        }
    }

    pub(super) fn reload_images(
        &self,
        layer: &Layer,
        images: &Images,
        surfaces: &mut ImageSurfaces,
    ) {
        if let Some(shown) = &self.shown {
            shown.reload_images(layer.stretch(), images, surfaces);
        }
    }
}

fn is_bare(layer: &Layer) -> bool {
    let is_empty = layer.quads.is_empty() && layer.pictures.is_empty() && layer.glyphs.is_empty();
    is_empty && layer.shapes().is_none()
}

fn has_new_content(layer: &Layer) -> bool {
    layer.quads.is_dirty() || layer.pictures.is_dirty() || layer.glyphs.is_dirty()
}
