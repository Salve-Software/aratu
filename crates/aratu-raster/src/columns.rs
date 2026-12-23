//! The rectangles and styles of a layer's boxes, pictures or glyphs, as the last message left them.

use aratu_render::StoreChange;
use aratu_scene::Rect;
use bytemuck::Pod;

pub(crate) struct Columns<S> {
    pub(crate) rects: Vec<Rect>,
    pub(crate) styles: Vec<S>,
}

impl<S> Default for Columns<S> {
    fn default() -> Self {
        Self {
            rects: Vec::new(),
            styles: Vec::new(),
        }
    }
}

impl<S: Pod + Default + PartialEq> Columns<S> {
    pub(crate) fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    // Visits what a slot painted before a change, and what it paints now.
    pub(crate) fn apply(
        &mut self,
        change: &StoreChange<'_, S>,
        painted: impl Fn(Rect, &S) -> Option<Rect>,
        mut changed: impl FnMut(Rect),
    ) {
        let slots = change.slots as usize;
        for (rect, style) in self.rects.iter().zip(&self.styles).skip(slots) {
            painted(*rect, style).into_iter().for_each(&mut changed);
        }
        self.rects.resize(slots, Rect::default());
        self.styles.resize(slots, S::default());
        for update in change.runs() {
            let slots = update.run.slots.clone();
            let kept = (self.rects[slots.clone()].iter_mut()).zip(&mut self.styles[slots]);
            for (at, (rect, style)) in kept.enumerate() {
                let new_rect = update.rects.get(at).copied().unwrap_or(*rect);
                let new_style = update.styles.get(at).copied().unwrap_or(*style);
                if (new_rect, new_style) != (*rect, *style) {
                    painted(*rect, style).into_iter().for_each(&mut changed);
                    (*rect, *style) = (new_rect, new_style);
                    painted(*rect, style).into_iter().for_each(&mut changed);
                }
            }
        }
    }
}
