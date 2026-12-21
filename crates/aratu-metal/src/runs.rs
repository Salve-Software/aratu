//! Text a run at a time: the glyphs side by side on a line are one picture, and take one node.

use aratu_render::SyncStats;
use aratu_scene::{Atlas, GlyphStyle, PAGE_SLOTS, Rect, Store};
use objc2_quartz_core::CALayer;

use crate::layers::Nodes;
use crate::pages::{Letter, Pages, Spelling, WIDEST, texels};

/// How far apart two glyphs of a run may be, in heights of the tallest before them: a space.
const GAP: f32 = 1.0;

/// Consecutive slots whose glyphs are drawn together, the frame they fill and the node they have.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    first: usize,
    count: usize,
    rect: Rect,
    node: Option<usize>,
    stale: bool,
}

/// Whether a glyph is drawn texel by pixel, so that it can be put in a picture with others.
fn is_exact(rect: Rect, style: &GlyphStyle, scale: f32) -> bool {
    let [_, _, width, height] = style.atlas.map(f32::from);
    let close = |side: f32, texels: f32| (side * scale - texels).abs() < 0.01;
    close(rect.w, width) && close(rect.h, height)
}

/// The texels a frame takes on the display.
fn size_of(rect: Rect, scale: f32) -> [u32; 2] {
    [rect.w, rect.h].map(|side| (side * scale).round() as u32)
}

fn is_beside(run: Rect, next: Rect) -> bool {
    let gap = next.x - (run.x + run.w);
    let reach = run.h.max(next.h);
    let level = next.y < run.y + run.h + reach && run.y < next.y + next.h + reach;
    level && gap <= GAP * reach && gap > -reach && next.x >= run.x
}

fn union(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    let (right, bottom) = ((a.x + a.w).max(b.x + b.w), (a.y + a.h).max(b.y + b.h));
    Rect::new(x, y, right - x, bottom - y)
}

/// Splits the glyphs of a store into runs, in slot order, leaving out free slots.
fn split(store: &Store<GlyphStyle>, scale: f32, runs: &mut Vec<Run>) {
    runs.clear();
    let (rects, styles) = (store.rects(), store.styles());
    let mut open: Option<Run> = None;
    for (slot, (rect, style)) in rects.iter().zip(styles).enumerate() {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            runs.extend(open.take());
            continue;
        }
        let exact = is_exact(*rect, style, scale);
        if let Some(run) = &mut open
            && exact
            && styles[run.first].color == style.color
            && is_beside(run.rect, *rect)
            && (rect.x + rect.w - run.rect.x) * scale <= WIDEST as f32
        {
            run.count += 1;
            run.rect = union(run.rect, *rect);
            continue;
        }
        runs.extend(open.take());
        let run = Run {
            first: slot,
            count: 1,
            rect: *rect,
            node: None,
            stale: true,
        };
        match exact {
            true => open = Some(run),
            false => runs.push(run),
        }
    }
    runs.extend(open);
}

/// The nodes of a glyph store's runs; a run keeps its own while it starts at the same slot.
pub(crate) struct Runs {
    nodes: Nodes<u32>,
    pages: Vec<Option<usize>>,
    free: Vec<Vec<usize>>,
    blank: Vec<usize>,
    runs: Vec<Run>,
    before: Vec<Run>,
    touched: Vec<bool>,
    letters: Vec<Letter>,
    slots: usize,
    planned: bool,
}

impl Runs {
    /// How far the clip of the runs goes up, for the ones that appear on the way.
    pub(crate) fn risen(&mut self) -> &mut f32 {
        &mut self.nodes.risen
    }

    pub(crate) fn new(container: &CALayer) -> Self {
        Self {
            nodes: Nodes::loose(container),
            pages: Vec::new(),
            free: Vec::new(),
            blank: Vec::new(),
            runs: Vec::new(),
            before: Vec::new(),
            touched: Vec::new(),
            letters: Vec::new(),
            slots: 0,
            planned: false,
        }
    }

    /// Splits a store that changed into runs again, and returns the texels of the ones to show.
    pub(crate) fn plan(
        &mut self,
        store: &mut Store<GlyphStyle>,
        pages: &mut Pages,
        scale: f32,
    ) -> u64 {
        if !store.is_dirty() && store.slots() == self.slots {
            return 0;
        }
        self.planned = true;
        self.slots = store.slots();
        self.touched.clear();
        self.touched.resize(self.slots.div_ceil(PAGE_SLOTS), false);
        let touched = &mut self.touched;
        let mut touch = |first: usize, count: usize| {
            touched[first / PAGE_SLOTS..(first + count).div_ceil(PAGE_SLOTS)].fill(true);
        };
        store.flush_rects(|first, rects| touch(first, rects.len()));
        store.flush_styles(|first, styles| touch(first, styles.len()));

        std::mem::swap(&mut self.runs, &mut self.before);
        split(store, scale, &mut self.runs);
        let mut ahead = 0;
        let mut old = 0;
        for at in 0..self.runs.len() {
            let run = self.runs[at];
            while self
                .before
                .get(old)
                .is_some_and(|old| old.first < run.first)
            {
                self.retire(self.before[old].node, pages);
                old += 1;
            }
            let same = self.before.get(old).filter(|old| old.first == run.first);
            if let Some(same) = same {
                let [first, last] = [run.first, run.first + run.count - 1];
                let touched = self.touched[first / PAGE_SLOTS] || self.touched[last / PAGE_SLOTS];
                self.runs[at].node = same.node;
                self.runs[at].stale = touched || same.rect != run.rect || same.stale;
                old += 1;
            }
            if self.runs[at].stale {
                ahead += texels(size_of(run.rect, scale));
            }
        }
        for gone in old..self.before.len() {
            self.retire(self.before[gone].node, pages);
        }
        ahead
    }

    /// Puts the runs that changed on nodes, and takes the ones left over out of sight.
    pub(crate) fn show(
        &mut self,
        store: &Store<GlyphStyle>,
        atlas: &Atlas,
        pages: &mut Pages,
        scale: f32,
        ahead: &mut u64,
        stats: &mut SyncStats,
    ) {
        if !std::mem::take(&mut self.planned) {
            return;
        }
        for at in 0..self.runs.len() {
            let run = self.runs[at];
            if !run.stale {
                continue;
            }
            let size = self.spell(store, run, scale);
            let spelling = Spelling {
                color: store.styles()[run.first].color,
                letters: &self.letters,
                size,
            };
            let near = run.node.and_then(|node| self.pages[node]);
            let near = near.or_else(|| self.most_free());
            let picture = pages.take(atlas, spelling, near, *ahead);
            *ahead = ahead.saturating_sub(texels(size));
            let Some(picture) = picture else { continue };
            let page = pages.page_of(picture);
            let node = self.node_for(run.node, page, pages);
            if run.node != Some(node) {
                self.nodes.node(node).setZPosition(run.first as f64);
            }
            self.runs[at].node = Some(node);
            self.runs[at].stale = false;
            self.nodes.place(node, run.rect, stats);
            let before = self.nodes.shown(node);
            if before != Some(picture) {
                let replace = self.pages[node] != Some(page);
                pages.show(self.nodes.node(node), picture, replace);
                self.pages[node] = Some(page);
                self.nodes.set_shown(node, Some(picture));
                stats.add(0);
            }
            if let Some(before) = before {
                pages.leave(before);
            }
        }
        for free in self.free.iter().chain([&self.blank]) {
            for &node in free.iter().rev() {
                if self.nodes.is_hidden(node) {
                    break;
                }
                self.nodes.place(node, Rect::default(), stats);
            }
        }
    }

    /// Takes the nodes off a page that was given up, to where their runs went.
    pub(crate) fn leave_page(&mut self, page: usize, pages: &Pages) {
        for node in 0..self.nodes.len() {
            if self.pages[node] != Some(page) {
                continue;
            }
            self.pages[node] = match self.nodes.shown(node) {
                Some(picture) => {
                    pages.show(self.nodes.node(node), picture, true);
                    Some(pages.page_of(picture))
                }
                None => {
                    self.nodes.clear(node);
                    None
                }
            };
        }
        if let Some(free) = self.free.get_mut(page) {
            self.blank.append(free);
        }
    }

    /// Leaves a node free, at the page it shows part of.
    fn retire(&mut self, node: Option<usize>, pages: &mut Pages) {
        let Some(node) = node else { return };
        if let Some(picture) = self.nodes.shown(node) {
            self.nodes.set_shown(node, None);
            pages.leave(picture);
        }
        match self.pages[node] {
            Some(page) => {
                if self.free.len() <= page {
                    self.free.resize_with(page + 1, Vec::new);
                }
                self.free[page].push(node);
            }
            None => self.blank.push(node),
        }
    }

    /// The page most free nodes are at: what is shown there takes none to another.
    fn most_free(&self) -> Option<usize> {
        let free = self.free.iter().enumerate();
        let some = free.filter(|(_, nodes)| !nodes.is_empty());
        some.max_by_key(|(_, nodes)| nodes.len())
            .map(|(page, _)| page)
    }

    /// The node for a run at a page: one there if it can be, as going to another page costs more.
    fn node_for(&mut self, current: Option<usize>, page: usize, pages: &mut Pages) -> usize {
        if let Some(node) = current
            && self.pages[node] == Some(page)
        {
            return node;
        }
        if let Some(node) = self.free.get_mut(page).and_then(Vec::pop) {
            self.retire(current, pages);
            return node;
        }
        if let Some(node) = current.or_else(|| self.blank.pop()) {
            return node;
        }
        if let Some(from) = self.most_free()
            && let Some(node) = self.free[from].pop()
        {
            return node;
        }
        self.nodes.grow(self.nodes.len() + 1);
        self.pages.push(None);
        self.nodes.len() - 1
    }

    /// Puts a run's glyphs in `letters`, and returns its size in texels.
    fn spell(&mut self, store: &Store<GlyphStyle>, run: Run, scale: f32) -> [u32; 2] {
        self.letters.clear();
        let slots = run.first..run.first + run.count;
        let (rects, styles) = (&store.rects()[slots.clone()], &store.styles()[slots]);
        if run.count == 1 {
            let [_, _, width, height] = styles[0].atlas;
            self.letters.push(Letter {
                region: styles[0].atlas,
                at: [0, 0],
            });
            return [width, height].map(u32::from);
        }
        let texels = |points: f32| (points * scale).round() as u16;
        for (rect, style) in rects.iter().zip(styles) {
            self.letters.push(Letter {
                region: style.atlas,
                at: [texels(rect.x - run.rect.x), texels(rect.y - run.rect.y)],
            });
        }
        size_of(run.rect, scale)
    }

    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.runs.iter().filter_map(|run| run.node).count()
    }

    #[cfg(test)]
    pub(crate) fn made(&self) -> usize {
        self.nodes.len()
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::Rgba;

    use super::*;

    fn letter(store: &mut Store<GlyphStyle>, x: f32, color: Rgba) {
        let style = GlyphStyle::new(0, 0, 8, 10, color);
        store.insert(Rect::new(x, 0.0, 8.0, 10.0), style);
    }

    fn spans(store: &Store<GlyphStyle>) -> Vec<(usize, usize)> {
        let mut runs = Vec::new();
        split(store, 1.0, &mut runs);
        runs.iter().map(|run| (run.first, run.count)).collect()
    }

    #[test]
    fn a_gap_a_color_and_a_free_slot_end_a_run() {
        let mut store = Store::default();
        for x in [0.0, 9.0, 21.0, 40.0, 49.0] {
            letter(&mut store, x, Rgba::BLACK);
        }
        assert_eq!(
            spans(&store),
            [(0, 3), (3, 2)],
            "eleven points, not a space"
        );

        letter(&mut store, 58.0, Rgba::WHITE);
        assert_eq!(spans(&store), [(0, 3), (3, 2), (5, 1)]);

        let mut store = Store::default();
        letter(&mut store, 0.0, Rgba::BLACK);
        let gone = store.insert(
            Rect::new(9.0, 0.0, 8.0, 10.0),
            GlyphStyle::new(0, 0, 8, 10, Rgba::BLACK),
        );
        letter(&mut store, 9.0, Rgba::BLACK);
        store.remove(gone);
        assert_eq!(spans(&store), [(0, 1), (2, 1)]);
    }

    #[test]
    fn a_run_is_never_wider_than_a_page() {
        let mut store = Store::default();
        for at in 0..200_u8 {
            letter(&mut store, f32::from(at) * 9.0, Rgba::BLACK);
        }
        assert_eq!(spans(&store), [(0, 142), (142, 58)]);
    }

    #[test]
    fn glyphs_of_another_line_or_drawn_at_another_size_are_runs_apart() {
        let mut store = Store::default();
        let style = GlyphStyle::new(0, 0, 8, 10, Rgba::BLACK);
        store.insert(Rect::new(0.0, 0.0, 8.0, 10.0), style);
        store.insert(Rect::new(0.0, 40.0, 8.0, 10.0), style);
        store.insert(Rect::new(9.0, 40.0, 16.0, 20.0), style);
        store.insert(Rect::new(26.0, 40.0, 8.0, 10.0), style);

        assert_eq!(spans(&store), [(0, 1), (1, 1), (2, 1), (3, 1)]);
    }
}
