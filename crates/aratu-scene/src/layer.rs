use std::time::Instant;

use crate::{
    Clip, GlyphStyle, ImageStyle, LazyStore, Placement, QuadId, QuadStyle, Rect, ShapeTracks,
    Track, Transform, shapes,
};

/// A native view shown inside a layer, on top of the layer's own content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NativeViewFrame {
    pub number: u32,
    pub slot: u32,
    pub rect: Rect,
    pub style: QuadStyle,
}

/// Content that moves, fades and is clipped together. Quads paint first, then pictures, then
/// glyphs.
pub struct Layer {
    pub quads: LazyStore<QuadStyle>,
    pub pictures: LazyStore<ImageStyle>,
    pub glyphs: LazyStore<GlyphStyle>,
    placement: Placement,
    track: Option<Box<Track>>,
    rare: Option<Box<Rare>>,
    dirty_offset: bool,
    dirty_clip: bool,
    dirty_track: bool,
    dirty_native_view: bool,
    dirty_shapes: bool,
    hit_testable: bool,
}

// What few layers have.
#[derive(Default)]
struct Rare {
    native_view: Option<(u32, QuadId)>,
    shapes: Option<ShapeTracks>,
}

const _: () = assert!(size_of::<Layer>() <= 128, "a line of the cache");

impl Default for Layer {
    fn default() -> Self {
        Self {
            quads: LazyStore::default(),
            pictures: LazyStore::default(),
            glyphs: LazyStore::default(),
            placement: Placement::default(),
            track: None,
            rare: None,
            dirty_offset: false,
            dirty_clip: false,
            dirty_track: false,
            dirty_native_view: false,
            dirty_shapes: false,
            hit_testable: true,
        }
    }
}

impl Layer {
    /// Returns the bytes allocated by its columns.
    pub fn bytes(&self) -> usize {
        self.quads.bytes() + self.pictures.bytes() + self.glyphs.bytes()
    }

    /// Sets whether pointer input stops at the layer or goes through it.
    pub fn set_hit_testable(&mut self, enabled: bool) {
        self.hit_testable = enabled;
    }

    pub fn hit_testable(&self) -> bool {
        self.hit_testable
    }

    /// Returns the native view in the layer, if any.
    pub fn native_view(&self) -> Option<NativeViewFrame> {
        let (number, place) = self.rare.as_ref()?.native_view?;
        let slot = self.quads.slot(place)?;
        Some(NativeViewFrame {
            number,
            slot: place.slot,
            rect: self.quads.rects[slot],
            style: self.quads.styles[slot],
        })
    }

    /// Shows a native view, by number, in the place of a quad.
    pub fn set_native_view(&mut self, view: Option<(u32, QuadId)>) {
        let before = self.rare.as_ref().and_then(|rare| rare.native_view);
        if before != view {
            self.rare.get_or_insert_default().native_view = view;
            self.dirty_native_view = true;
        }
    }

    /// Returns the shapes in the place of its pictures: those of its track, if that has some.
    pub fn shapes(&self) -> Option<&ShapeTracks> {
        if !shapes::are_any() {
            return None;
        }
        let along = self.track().and_then(Track::shapes);
        along.or_else(|| self.rare.as_ref()?.shapes.as_ref())
    }

    /// Sets shapes in the place of its pictures, each with one step. Only for a backend that draws them, as
    /// `aratu_shell::draws_shapes` says.
    pub fn set_shapes(&mut self, shapes: Option<ShapeTracks>) {
        let had_shapes = self.rare.as_ref().is_some_and(|rare| rare.shapes.is_some());
        if had_shapes || shapes.is_some() {
            shapes::note_some();
            self.rare.get_or_insert_default().shapes = shapes;
            self.dirty_shapes = true;
        }
    }

    /// Returns the placement of the layer, or the last one of its track.
    pub fn placement(&self) -> Placement {
        self.placement
    }

    /// Moves the layer and removes it from its track.
    pub fn place(&mut self, placement: Placement) {
        self.set_offset(placement.offset);
        self.set_stretch(placement.stretch);
        self.set_transform(placement.transform);
        self.set_opacity(placement.opacity);
        self.set_clip(placement.clip);
        self.dirty_track |= self.track.take().is_some();
    }

    /// Returns the placement at a given time, which a track may change.
    pub fn placement_at(&self, now: Instant) -> Placement {
        match &self.track {
            Some(track) if !track.is_over(now) => track.at(now),
            _ => self.placement,
        }
    }

    /// Returns the placements the layer goes through from a time on; one, when it has no track.
    pub fn placements_from(&self, now: Instant) -> &[Placement] {
        match &self.track {
            Some(track) if !track.is_over(now) => track.placements_from(now),
            _ => std::slice::from_ref(&self.placement),
        }
    }

    pub fn track(&self) -> Option<&Track> {
        self.track.as_deref()
    }

    /// Returns the track if it still goes on by this time. A backend forgets one that is over as it draws.
    pub fn track_by(&self, now: impl FnOnce() -> Instant) -> Option<&Track> {
        self.track().filter(|track| !track.is_over(now()))
    }

    pub(crate) fn set_track(&mut self, track: Track) {
        self.place(track.last());
        self.track = Some(Box::new(track));
        self.dirty_track = true;
    }

    pub fn offset(&self) -> [f32; 2] {
        self.placement.offset
    }

    pub fn set_offset(&mut self, offset: [f32; 2]) {
        if self.placement.offset != offset {
            self.placement.offset = offset;
            self.dirty_offset = true;
        }
    }

    pub fn stretch(&self) -> [f32; 2] {
        self.placement.stretch
    }

    /// Makes each quad, picture and glyph in the layer this much larger.
    pub fn set_stretch(&mut self, stretch: [f32; 2]) {
        if self.placement.stretch != stretch {
            self.placement.stretch = stretch;
            self.dirty_offset = true;
        }
    }

    pub fn transform(&self) -> Transform {
        self.placement.transform
    }

    /// Sets the scale and rotation applied after the offset.
    pub fn set_transform(&mut self, transform: Transform) {
        if self.placement.transform != transform {
            self.placement.transform = transform;
            self.dirty_offset = true;
        }
    }

    pub fn opacity(&self) -> f32 {
        self.placement.opacity
    }

    /// Sets the opacity, from 0 to 1.
    pub fn set_opacity(&mut self, opacity: f32) {
        if self.placement.opacity != opacity {
            self.placement.opacity = opacity;
            self.dirty_offset = true;
        }
    }

    /// Returns the visible part of the view, which the offset does not move.
    pub fn clip(&self) -> Option<Clip> {
        self.placement.clip
    }

    pub fn set_clip(&mut self, clip: Option<Clip>) {
        if self.placement.clip != clip {
            self.placement.clip = clip;
            self.dirty_clip = true;
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty_offset || !self.has_at_most_moved()
    }

    /// Returns whether nothing but its placement may have changed since a backend last took the changes.
    pub fn has_at_most_moved(&self) -> bool {
        let has_changed = self.dirty_clip
            || self.dirty_track
            || self.dirty_native_view
            || self.dirty_shapes
            || self.quads.is_dirty()
            || self.pictures.is_dirty()
            || self.glyphs.is_dirty();
        !has_changed
    }

    pub fn invalidate(&mut self) {
        self.quads.invalidate();
        self.pictures.invalidate();
        self.glyphs.invalidate();
        self.dirty_offset = true;
        self.dirty_clip = true;
        self.dirty_track = true;
        self.dirty_native_view = true;
        self.dirty_shapes = true;
    }

    /// Marks everything clean, for a backend that shows nothing of the layer for now.
    pub fn forget_changes(&mut self) {
        self.quads.forget_changes();
        self.pictures.forget_changes();
        self.glyphs.forget_changes();
        self.dirty_offset = false;
        self.dirty_clip = false;
        self.dirty_track = false;
        self.dirty_native_view = false;
        self.dirty_shapes = false;
    }

    /// Returns whether the placement changed since a backend last took the change.
    pub fn offset_changed(&self) -> bool {
        self.dirty_offset
    }

    pub fn take_offset_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_offset)
    }

    pub fn take_clip_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_clip)
    }

    /// Returns whether the native view changed since the last call.
    pub fn take_native_view_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_native_view)
    }

    /// Returns whether the track changed since the last call.
    pub fn take_track_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_track)
    }

    /// Returns whether the shapes that it has without a track changed since the last call.
    pub fn take_shapes_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_shapes)
    }

    /// Advances a layer on a track to `now`; a layer whose track ended stays at its end.
    pub fn advance(&mut self, now: Instant) -> Option<Placement> {
        (self.dirty_track, self.dirty_shapes) = (false, false);
        let track = self.track.as_ref()?;
        if !track.is_over(now) {
            return Some(track.at(now));
        }
        self.track = None;
        Some(self.placement)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rgba;
    use crate::store::tests::flushed_rect_runs;

    const RED: QuadStyle = QuadStyle::fill(Rgba::rgb(255, 0, 0));

    #[test]
    fn a_layer_with_its_changes_forgotten_is_clean_until_the_next_one() {
        let mut layer = Layer::default();
        let quad = layer.quads.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        layer.invalidate();
        layer.forget_changes();
        assert!(!layer.is_dirty());
        assert!(!layer.take_track_change() && !layer.take_native_view_change());

        layer.quads.set_position(quad, 5.0, 5.0);
        assert_eq!(
            flushed_rect_runs(layer.quads.as_mut().expect("a box")).len(),
            1
        );
    }

    #[test]
    fn moving_the_layer_changes_no_instance_data() {
        let mut layer = Layer::default();
        layer.quads.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        flushed_rect_runs(layer.quads.as_mut().expect("a box"));
        layer.quads.flush_styles(|_, _| {});
        assert!(!layer.take_offset_change());

        layer.set_offset([0.0, -300.0]);
        assert!(layer.is_dirty());
        assert_eq!(flushed_rect_runs(layer.quads.as_mut().expect("a box")), []);
        assert!(
            layer.offset_changed(),
            "reading leaves the change for the backend"
        );
        assert!(layer.take_offset_change());
        assert!(!layer.take_offset_change());

        layer.set_offset([0.0, -300.0]);
        assert!(!layer.is_dirty());
    }

    #[test]
    fn a_native_view_is_where_its_box_is_until_the_box_goes() {
        let mut layer = Layer::default();
        layer.quads.insert(Rect::new(0.0, 0.0, 50.0, 50.0), RED);
        let clear = QuadStyle::default().radius(6.0);
        let place = layer.quads.insert(Rect::new(5.0, 5.0, 20.0, 10.0), clear);
        layer.set_native_view(Some((7, place)));
        assert!(layer.take_native_view_change() && !layer.take_native_view_change());
        layer.set_native_view(Some((7, place)));
        assert!(!layer.take_native_view_change(), "it is there already");

        layer.quads.set_position(place, 9.0, 5.0);
        let view = layer.native_view().expect("it is in the layer");
        assert_eq!((view.number, view.slot), (7, 1));
        assert_eq!(view.rect, Rect::new(9.0, 5.0, 20.0, 10.0));
        assert_eq!(view.style, clear);

        layer.quads.remove(place);
        assert_eq!(layer.native_view(), None);
    }

    #[test]
    fn the_shapes_of_a_track_are_in_the_place_of_its_own() {
        let shapes = |side: f32| ShapeTracks {
            room: [side, side],
            shapes: Vec::new(),
        };
        let room = |layer: &Layer| layer.shapes().map(|shapes| shapes.room);
        let mut layer = Layer::default();
        layer.set_shapes(None);
        assert!(!layer.is_dirty(), "it has none already");
        layer.set_shapes(Some(shapes(5.0)));
        assert!(layer.take_shapes_change() && !layer.take_shapes_change());
        let (now, step) = (Instant::now(), std::time::Duration::from_secs(1));
        let track = Track::new(now, step, [Placement::default(); 2]);
        layer.set_track(track.clone());
        assert_eq!(room(&layer), Some([5.0; 2]));
        layer.set_track(track.with_shapes(shapes(7.0)));
        assert_eq!(room(&layer), Some([7.0; 2]));
        layer.place(Placement::default());
        assert_eq!(room(&layer), Some([5.0; 2]));
        layer.set_shapes(None);
        assert!(room(&layer).is_none() && layer.is_dirty());
    }

    #[test]
    fn quads_and_glyphs_keep_separate_slots_and_dirty_pages() {
        let mut layer = Layer::default();
        layer.quads.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        flushed_rect_runs(layer.quads.as_mut().expect("a box"));
        layer.quads.flush_styles(|_, _| {});

        let glyph = GlyphStyle::new(0, 0, 8, 8, Rgba::WHITE);
        layer.glyphs.insert(Rect::new(0.0, 0.0, 8.0, 8.0), glyph);

        assert!(!layer.quads.is_dirty());
        assert!(layer.glyphs.is_dirty());
        assert_eq!((layer.quads.slots(), layer.glyphs.slots()), (1, 1));
    }
}
