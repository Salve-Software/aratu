//! Layers: what is drawn together, goes together and is cut to one box.

use std::time::Instant;

use crate::{GlyphStyle, ImageStyle, Placement, QuadId, QuadStyle, Rect, Store, Track, Transform};

/// What another shows in a layer, over all that is the layer's own: by its number, in the box of a
/// slot, as large and as round as that is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guest {
    pub number: u32,
    pub slot: u32,
    pub rect: Rect,
    pub style: QuadStyle,
}

/// What one offset moves together: quads paint first, then images, then glyphs, in slot order.
pub struct Layer {
    pub quads: Store<QuadStyle>,
    pub pictures: Store<ImageStyle>,
    pub glyphs: Store<GlyphStyle>,
    placement: Placement,
    track: Option<Track>,
    guest: Option<(u32, QuadId)>,
    dirty_offset: bool,
    dirty_clip: bool,
    dirty_track: bool,
    dirty_guest: bool,
    hit_testable: bool,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            quads: Store::default(),
            pictures: Store::default(),
            glyphs: Store::default(),
            placement: Placement::default(),
            track: None,
            guest: None,
            dirty_offset: false,
            dirty_clip: false,
            dirty_track: false,
            dirty_guest: false,
            hit_testable: true,
        }
    }
}

impl Layer {
    /// Bytes its quads, pictures and glyphs hold on to.
    pub fn bytes(&self) -> usize {
        self.quads.bytes() + self.pictures.bytes() + self.glyphs.bytes()
    }

    /// Decorative layers can pass pointer input through to the content below.
    pub fn set_hit_testable(&mut self, enabled: bool) {
        self.hit_testable = enabled;
    }

    pub fn hit_testable(&self) -> bool {
        self.hit_testable
    }

    /// Who shows something of its own in the layer.
    pub fn guest(&self) -> Option<Guest> {
        let (number, place) = self.guest?;
        let slot = self.quads.slot(place)?;
        Some(Guest {
            number,
            slot: place.slot,
            rect: self.quads.rects[slot],
            style: self.quads.styles[slot],
        })
    }

    /// Has something of another's, known by a number, show where a box of the layer is.
    pub fn set_guest(&mut self, guest: Option<(u32, QuadId)>) {
        if self.guest != guest {
            self.guest = guest;
            self.dirty_guest = true;
        }
    }

    /// Where the layer is, or where it ends up when it follows a track.
    pub fn placement(&self) -> Placement {
        self.placement
    }

    /// Puts the layer somewhere, off any track it followed.
    pub fn place(&mut self, placement: Placement) {
        self.set_offset(placement.offset);
        self.set_stretch(placement.stretch);
        self.set_transform(placement.transform);
        self.set_opacity(placement.opacity);
        self.set_clip(placement.clip);
        self.dirty_track |= self.track.take().is_some();
    }

    /// Where the layer is drawn at an instant.
    pub fn placement_at(&self, now: Instant) -> Placement {
        match &self.track {
            Some(track) if now < track.end() => track.at(now),
            _ => self.placement,
        }
    }

    /// Every place the layer has from an instant on, until it is told otherwise.
    pub(crate) fn places_from(&self, now: Instant) -> &[Placement] {
        match &self.track {
            Some(track) if now < track.end() => track.places_from(now),
            _ => std::slice::from_ref(&self.placement),
        }
    }

    pub fn track(&self) -> Option<&Track> {
        self.track.as_ref()
    }

    /// Sends the layer along a track, to stay at its end.
    pub(crate) fn follow(&mut self, track: Track) {
        self.place(track.last());
        self.track = Some(track);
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

    /// Has its boxes and pictures be wider and taller by so much; it goes with the offset.
    pub fn set_stretch(&mut self, stretch: [f32; 2]) {
        if self.placement.stretch != stretch {
            self.placement.stretch = stretch;
            self.dirty_offset = true;
        }
    }

    pub fn transform(&self) -> Transform {
        self.placement.transform
    }

    /// Scales and turns the layer after its offset; it travels with the offset to a backend.
    pub fn set_transform(&mut self, transform: Transform) {
        if self.placement.transform != transform {
            self.placement.transform = transform;
            self.dirty_offset = true;
        }
    }

    pub fn opacity(&self) -> f32 {
        self.placement.opacity
    }

    /// How much of the layer shows, from 0 to 1; it travels to a backend with the offset.
    pub fn set_opacity(&mut self, opacity: f32) {
        if self.placement.opacity != opacity {
            self.placement.opacity = opacity;
            self.dirty_offset = true;
        }
    }

    /// The part of the view the layer may paint, which its offset does not move.
    pub fn clip(&self) -> Option<Rect> {
        self.placement.clip
    }

    pub fn set_clip(&mut self, clip: Option<Rect>) {
        if self.placement.clip != clip {
            self.placement.clip = clip;
            self.dirty_clip = true;
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty_offset
            || self.dirty_clip
            || self.dirty_track
            || self.dirty_guest
            || self.quads.is_dirty()
            || self.pictures.is_dirty()
            || self.glyphs.is_dirty()
    }

    pub fn invalidate(&mut self) {
        self.quads.invalidate();
        self.pictures.invalidate();
        self.glyphs.invalidate();
        self.dirty_offset = true;
        self.dirty_clip = true;
        self.dirty_track = true;
        self.dirty_guest = true;
    }

    /// The offset, opacity or transform changed since a backend last took the change.
    pub fn offset_changed(&self) -> bool {
        self.dirty_offset
    }

    pub fn take_offset_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_offset)
    }

    pub fn take_clip_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_clip)
    }

    /// Whether another came to show something in the layer, or left it, since the last call.
    pub fn take_guest_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_guest)
    }

    /// Whether the layer was put on a track, or off one, since the last call.
    pub fn take_track_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_track)
    }

    /// Where a layer on a track is now, for a backend that draws each frame; at its end, for good.
    pub fn advance(&mut self, now: Instant) -> Option<Placement> {
        self.dirty_track = false;
        let track = self.track.as_ref()?;
        if now < track.end() {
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
    fn moving_the_layer_changes_no_instance_data() {
        let mut layer = Layer::default();
        layer.quads.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        flushed_rect_runs(&mut layer.quads);
        layer.quads.flush_styles(|_, _| {});
        assert!(!layer.take_offset_change());

        layer.set_offset([0.0, -300.0]);
        assert!(layer.is_dirty());
        assert_eq!(flushed_rect_runs(&mut layer.quads), []);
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
    fn a_guest_is_where_its_box_is_until_the_box_goes() {
        let mut layer = Layer::default();
        layer.quads.insert(Rect::new(0.0, 0.0, 50.0, 50.0), RED);
        let clear = QuadStyle::default().radius(6.0);
        let place = layer.quads.insert(Rect::new(5.0, 5.0, 20.0, 10.0), clear);
        layer.set_guest(Some((7, place)));
        assert!(layer.take_guest_change() && !layer.take_guest_change());
        layer.set_guest(Some((7, place)));
        assert!(!layer.take_guest_change(), "it is there already");

        layer.quads.set_position(place, 9.0, 5.0);
        let guest = layer.guest().expect("it is in the layer");
        assert_eq!((guest.number, guest.slot), (7, 1));
        assert_eq!(guest.rect, Rect::new(9.0, 5.0, 20.0, 10.0));
        assert_eq!(guest.style, clear);

        layer.quads.remove(place);
        assert_eq!(layer.guest(), None);
    }

    #[test]
    fn quads_and_glyphs_keep_separate_slots_and_dirty_pages() {
        let mut layer = Layer::default();
        layer.quads.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        flushed_rect_runs(&mut layer.quads);
        layer.quads.flush_styles(|_, _| {});

        let glyph = GlyphStyle::new(0, 0, 8, 8, Rgba::WHITE);
        layer.glyphs.insert(Rect::new(0.0, 0.0, 8.0, 8.0), glyph);

        assert!(!layer.quads.is_dirty());
        assert!(layer.glyphs.is_dirty());
        assert_eq!((layer.quads.slots(), layer.glyphs.slots()), (1, 1));
    }
}
