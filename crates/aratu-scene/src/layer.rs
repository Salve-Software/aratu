use bytemuck::{Pod, Zeroable};

use crate::{DirtyPages, Rgba};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn at(self, x: f32, y: f32) -> Self {
        Self { x, y, ..self }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct QuadStyle {
    pub fill: Rgba,
    pub border_color: Rgba,
    pub radius: f32,
    pub border_width: f32,
}

impl QuadStyle {
    pub const fn fill(fill: Rgba) -> Self {
        Self {
            fill,
            border_color: Rgba::TRANSPARENT,
            radius: 0.0,
            border_width: 0.0,
        }
    }

    pub const fn radius(self, radius: f32) -> Self {
        Self { radius, ..self }
    }

    pub const fn border(self, width: f32, color: Rgba) -> Self {
        Self {
            border_width: width,
            border_color: color,
            ..self
        }
    }
}

/// Deixa de resolver quando o quad é removido, mesmo que o slot seja reusado.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QuadId {
    slot: u32,
    generation: u32,
}

/// Quads de um draw call, movidos juntos por um offset; a ordem dos slots é a ordem de pintura.
#[derive(Default)]
pub struct Layer {
    rects: Vec<Rect>,
    styles: Vec<QuadStyle>,
    generations: Vec<u32>,
    free: Vec<u32>,
    live: usize,
    offset: [f32; 2],
    dirty_rects: DirtyPages,
    dirty_styles: DirtyPages,
    dirty_offset: bool,
}

impl Layer {
    pub fn insert(&mut self, rect: Rect, style: QuadStyle) -> QuadId {
        let slot = match self.free.pop() {
            Some(slot) => {
                self.rects[slot as usize] = rect;
                self.styles[slot as usize] = style;
                slot
            }
            None => {
                self.rects.push(rect);
                self.styles.push(style);
                self.generations.push(0);
                self.rects.len() as u32 - 1
            }
        };
        self.dirty_rects.mark(slot as usize);
        self.dirty_styles.mark(slot as usize);
        self.live += 1;
        QuadId {
            slot,
            generation: self.generations[slot as usize],
        }
    }

    pub fn remove(&mut self, id: QuadId) -> Option<(Rect, QuadStyle)> {
        let slot = self.slot(id)?;
        let removed = (self.rects[slot], self.styles[slot]);
        self.rects[slot] = Rect::default();
        self.generations[slot] = self.generations[slot].wrapping_add(1);
        self.free.push(slot as u32);
        self.dirty_rects.mark(slot);
        self.live -= 1;
        Some(removed)
    }

    pub fn contains(&self, id: QuadId) -> bool {
        self.slot(id).is_some()
    }

    pub fn rect(&self, id: QuadId) -> Option<Rect> {
        self.slot(id).map(|slot| self.rects[slot])
    }

    pub fn style(&self, id: QuadId) -> Option<QuadStyle> {
        self.slot(id).map(|slot| self.styles[slot])
    }

    pub fn set_rect(&mut self, id: QuadId, rect: Rect) -> bool {
        let Some(slot) = self.slot(id) else {
            return false;
        };
        if self.rects[slot] != rect {
            self.rects[slot] = rect;
            self.dirty_rects.mark(slot);
        }
        true
    }

    pub fn set_position(&mut self, id: QuadId, x: f32, y: f32) -> bool {
        match self.rect(id) {
            Some(rect) => self.set_rect(id, rect.at(x, y)),
            None => false,
        }
    }

    pub fn set_style(&mut self, id: QuadId, style: QuadStyle) -> bool {
        let Some(slot) = self.slot(id) else {
            return false;
        };
        if self.styles[slot] != style {
            self.styles[slot] = style;
            self.dirty_styles.mark(slot);
        }
        true
    }

    pub fn offset(&self) -> [f32; 2] {
        self.offset
    }

    pub fn set_offset(&mut self, offset: [f32; 2]) {
        if self.offset != offset {
            self.offset = offset;
            self.dirty_offset = true;
        }
    }

    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// Tamanho das colunas contando slots livres: é o número de instâncias do draw call.
    pub fn slots(&self) -> usize {
        self.rects.len()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty_offset || !self.dirty_rects.is_empty() || !self.dirty_styles.is_empty()
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<QuadId> {
        let slot = self.rects.iter().rposition(|rect| rect.contains(x, y))?;
        Some(QuadId {
            slot: slot as u32,
            generation: self.generations[slot],
        })
    }

    pub fn invalidate(&mut self) {
        self.dirty_rects.mark_all(self.rects.len());
        self.dirty_styles.mark_all(self.styles.len());
        self.dirty_offset = true;
    }

    pub fn flush_rects(&mut self, mut upload: impl FnMut(usize, &[Rect])) {
        let rects = &self.rects;
        self.dirty_rects
            .drain(rects.len(), |run| upload(run.start, &rects[run]));
    }

    pub fn flush_styles(&mut self, mut upload: impl FnMut(usize, &[QuadStyle])) {
        let styles = &self.styles;
        self.dirty_styles
            .drain(styles.len(), |run| upload(run.start, &styles[run]));
    }

    pub fn take_offset_change(&mut self) -> bool {
        std::mem::take(&mut self.dirty_offset)
    }

    fn slot(&self, id: QuadId) -> Option<usize> {
        let slot = id.slot as usize;
        (self.generations.get(slot) == Some(&id.generation)).then_some(slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PAGE_SLOTS;

    const RED: QuadStyle = QuadStyle::fill(Rgba::rgb(255, 0, 0));

    fn flushed_rect_runs(layer: &mut Layer) -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        layer.flush_rects(|first, data| runs.push((first, data.len())));
        runs
    }

    #[test]
    fn removed_quads_stop_resolving_even_after_their_slot_is_reused() {
        let mut layer = Layer::default();
        let a = layer.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        let b = layer.insert(Rect::new(1.0, 0.0, 1.0, 1.0), RED);

        assert_eq!(layer.remove(a), Some((Rect::new(0.0, 0.0, 1.0, 1.0), RED)));
        assert!(!layer.contains(a));
        assert_eq!(layer.remove(a), None);
        assert_eq!(layer.len(), 1);

        let c = layer.insert(Rect::new(2.0, 0.0, 1.0, 1.0), RED);
        assert_eq!(layer.slots(), 2, "the freed slot is reused");
        assert!(!layer.contains(a));
        assert!(!layer.set_position(a, 9.0, 9.0));
        assert_eq!(layer.rect(c), Some(Rect::new(2.0, 0.0, 1.0, 1.0)));
        assert_eq!(layer.rect(b), Some(Rect::new(1.0, 0.0, 1.0, 1.0)));
    }

    #[test]
    fn the_most_recently_freed_slot_is_reused_first() {
        let mut layer = Layer::default();
        let ids: Vec<_> = (0..4)
            .map(|i| layer.insert(Rect::new(i as f32, 0.0, 1.0, 1.0), RED))
            .collect();
        layer.remove(ids[1]);
        layer.remove(ids[2]);

        let back = layer.insert(Rect::new(9.0, 0.0, 1.0, 1.0), RED);
        assert_eq!(layer.hit_test(9.5, 0.5), Some(back));
        assert_eq!(back.slot, 2);
    }

    #[test]
    fn a_free_slot_is_empty_and_cannot_be_hit() {
        let mut layer = Layer::default();
        let id = layer.insert(Rect::new(0.0, 0.0, 10.0, 10.0), RED);
        layer.remove(id);

        assert_eq!(layer.hit_test(5.0, 5.0), None);
        let mut rects = Vec::new();
        layer.flush_rects(|_, data| rects.extend_from_slice(data));
        assert_eq!(rects, [Rect::default()]);
    }

    #[test]
    fn a_quad_with_an_empty_rect_is_still_a_quad() {
        let mut layer = Layer::default();
        let id = layer.insert(Rect::default(), RED);
        assert!(layer.contains(id));
        assert!(layer.set_rect(id, Rect::new(0.0, 0.0, 4.0, 4.0)));
    }

    #[test]
    fn a_change_dirties_only_its_own_page_of_its_own_column() {
        let mut layer = Layer::default();
        let ids: Vec<_> = (0..1_000)
            .map(|i| layer.insert(Rect::new(i as f32, 0.0, 1.0, 1.0), RED))
            .collect();
        assert_eq!(flushed_rect_runs(&mut layer), [(0, 1_000)]);
        layer.flush_styles(|_, _| {});

        layer.set_position(ids[500], 0.0, 7.0);
        assert_eq!(flushed_rect_runs(&mut layer), [(448, PAGE_SLOTS)]);

        let mut style_runs = 0;
        layer.flush_styles(|_, _| style_runs += 1);
        assert_eq!(style_runs, 0, "moving a quad leaves the style column alone");

        layer.set_style(ids[999], RED.radius(3.0));
        assert_eq!(flushed_rect_runs(&mut layer), []);
        let mut runs = Vec::new();
        layer.flush_styles(|first, data| runs.push((first, data.len())));
        assert_eq!(runs, [(960, 40)]);
    }

    #[test]
    fn moving_the_layer_changes_no_quad_data() {
        let mut layer = Layer::default();
        layer.insert(Rect::new(0.0, 0.0, 1.0, 1.0), RED);
        flushed_rect_runs(&mut layer);
        layer.flush_styles(|_, _| {});
        assert!(!layer.take_offset_change());

        layer.set_offset([0.0, -300.0]);
        assert!(layer.is_dirty());
        assert_eq!(flushed_rect_runs(&mut layer), []);
        assert!(layer.take_offset_change());
        assert!(!layer.take_offset_change());

        layer.set_offset([0.0, -300.0]);
        assert!(!layer.is_dirty());
    }
}
