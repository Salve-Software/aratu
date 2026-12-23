//! Groups the glyphs of a line into runs, each shown by one layer.

use aratu_render::SyncStats;
use aratu_scene::{Atlas, GlyphStyle, PAGE_SLOTS, Rect, Store};
use objc2::rc::Retained;
use objc2_quartz_core::CALayer;

use crate::layers::nodes::Nodes;
use crate::pages::{MAX_RUN_WIDTH, Pages, RunContent, RunGlyph, padded_texels};

// In heights of the tallest glyph so far: about a space.
const MAX_GAP: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    first: usize,
    count: usize,
    rect: Rect,
    node: Option<usize>,
    stale: bool,
}

fn is_unscaled(rect: Rect, style: &GlyphStyle, scale: f32) -> bool {
    let [_, _, width, height] = style.atlas.map(f32::from);
    let close = |side: f32, texels: f32| (side * scale - texels).abs() < 0.01;
    close(rect.w, width) && close(rect.h, height)
}

fn texel_size(rect: Rect, scale: f32) -> [u32; 2] {
    [rect.w, rect.h].map(|side| (side * scale).round() as u32)
}

fn is_next_to(run: Rect, next: Rect) -> bool {
    let gap = next.x - (run.x + run.w);
    let reach = run.h.max(next.h);
    let level = next.y < run.y + run.h + reach && run.y < next.y + next.h + reach;
    level && gap <= MAX_GAP * reach && gap > -reach && next.x >= run.x
}

fn split_runs(store: &Store<GlyphStyle>, scale: f32, runs: &mut Vec<Run>) {
    runs.clear();
    let (rects, styles) = (store.rects(), store.styles());
    let mut open: Option<Run> = None;
    for (slot, (rect, style)) in rects.iter().zip(styles).enumerate() {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            runs.extend(open.take());
            continue;
        }
        let exact = is_unscaled(*rect, style, scale);
        if let Some(run) = &mut open
            && exact
            && styles[run.first].color == style.color
            && is_next_to(run.rect, *rect)
            && (rect.x + rect.w - run.rect.x) * scale <= MAX_RUN_WIDTH as f32
        {
            run.count += 1;
            run.rect = run.rect.union(*rect);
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
        if exact {
            open = Some(run);
        } else {
            runs.push(run);
        }
    }
    runs.extend(open);
}

pub(crate) struct Runs {
    nodes: Nodes<u32>,
    pages: Vec<Option<usize>>,
    free_nodes: Vec<Vec<usize>>,
    blank_nodes: Vec<usize>,
    runs: Vec<Run>,
    previous: Vec<Run>,
    dirty_pages: Vec<bool>,
    glyphs: Vec<RunGlyph>,
    slots: usize,
    planned: bool,
}

impl Runs {
    pub(crate) fn lift_mut(&mut self) -> &mut f32 {
        &mut self.nodes.lift
    }

    pub(crate) fn new(container: &Retained<CALayer>, lowest: f64) -> Self {
        Self {
            nodes: Nodes::ungrouped(container, lowest),
            pages: Vec::new(),
            free_nodes: Vec::new(),
            blank_nodes: Vec::new(),
            runs: Vec::new(),
            previous: Vec::new(),
            dirty_pages: Vec::new(),
            glyphs: Vec::new(),
            slots: 0,
            planned: false,
        }
    }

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
        self.dirty_pages.clear();
        self.dirty_pages
            .resize(self.slots.div_ceil(PAGE_SLOTS), false);
        let touched = &mut self.dirty_pages;
        let mut touch = |first: usize, count: usize| {
            touched[first / PAGE_SLOTS..(first + count).div_ceil(PAGE_SLOTS)].fill(true);
        };
        store.flush_rects(|first, rects| touch(first, rects.len()));
        store.flush_styles(|first, styles| touch(first, styles.len()));

        std::mem::swap(&mut self.runs, &mut self.previous);
        split_runs(store, scale, &mut self.runs);
        let mut ahead = 0;
        let mut old = 0;
        for at in 0..self.runs.len() {
            let run = self.runs[at];
            while self
                .previous
                .get(old)
                .is_some_and(|old| old.first < run.first)
            {
                self.free_node(self.previous[old].node, pages);
                old += 1;
            }
            let same = self.previous.get(old).filter(|old| old.first == run.first);
            if let Some(same) = same {
                let [first, last] = [run.first, run.first + run.count - 1];
                let touched =
                    self.dirty_pages[first / PAGE_SLOTS] || self.dirty_pages[last / PAGE_SLOTS];
                self.runs[at].node = same.node;
                self.runs[at].stale = touched || same.rect != run.rect || same.stale;
                old += 1;
            }
            if self.runs[at].stale {
                ahead += padded_texels(texel_size(run.rect, scale));
            }
        }
        for gone in old..self.previous.len() {
            self.free_node(self.previous[gone].node, pages);
        }
        ahead
    }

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
            let size = self.collect_glyphs(store, run, scale);
            let spelling = RunContent {
                color: store.styles()[run.first].color,
                glyphs: &self.glyphs,
                size,
            };
            let near = run.node.and_then(|node| self.pages[node]);
            let near = near.or_else(|| self.page_with_most_free());
            let picture = pages.acquire(atlas, spelling, near, *ahead);
            *ahead = ahead.saturating_sub(padded_texels(size));
            let Some(picture) = picture else { continue };
            let page = pages.page_of(picture);
            let node = self.pick_node(run.node, page, pages);
            if run.node != Some(node) {
                self.nodes.node(node).setZPosition(run.first as f64);
            }
            self.runs[at].node = Some(node);
            self.runs[at].stale = false;
            self.nodes.set_rect(node, run.rect, stats);
            let before = self.nodes.content(node);
            if before != Some(picture) {
                let replace = self.pages[node] != Some(page);
                pages.show(self.nodes.node(node), picture, replace);
                self.pages[node] = Some(page);
                self.nodes.set_content(node, Some(picture));
                stats.add(0);
            }
            if let Some(before) = before {
                pages.release(before);
            }
        }
        for free in self.free_nodes.iter().chain([&self.blank_nodes]) {
            for &node in free.iter().rev() {
                if self.nodes.is_hidden(node) {
                    break;
                }
                self.nodes.set_rect(node, Rect::default(), stats);
            }
        }
        self.nodes.attach_new();
    }

    pub(crate) fn release_all(&mut self, pages: &mut Pages) {
        for node in 0..self.nodes.len() {
            if let Some(picture) = self.nodes.content(node) {
                pages.release(picture);
            }
        }
    }

    pub(crate) fn move_off_page(&mut self, page: usize, pages: &mut Pages) {
        for node in 0..self.nodes.len() {
            if self.pages[node] != Some(page) {
                continue;
            }
            self.pages[node] = if let Some(picture) = self.nodes.content(node) {
                pages.show(self.nodes.node(node), picture, true);
                Some(pages.page_of(picture))
            } else {
                self.nodes.clear(node);
                None
            };
        }
        if let Some(free) = self.free_nodes.get_mut(page) {
            self.blank_nodes.append(free);
        }
    }

    fn free_node(&mut self, node: Option<usize>, pages: &mut Pages) {
        let Some(node) = node else { return };
        if let Some(picture) = self.nodes.content(node) {
            self.nodes.set_content(node, None);
            pages.release(picture);
        }
        match self.pages[node] {
            Some(page) => {
                if self.free_nodes.len() <= page {
                    self.free_nodes.resize_with(page + 1, Vec::new);
                }
                self.free_nodes[page].push(node);
            }
            None => self.blank_nodes.push(node),
        }
    }

    fn page_with_most_free(&self) -> Option<usize> {
        let free = self.free_nodes.iter().enumerate();
        let some = free.filter(|(_, nodes)| !nodes.is_empty());
        some.max_by_key(|(_, nodes)| nodes.len())
            .map(|(page, _)| page)
    }

    fn pick_node(&mut self, current: Option<usize>, page: usize, pages: &mut Pages) -> usize {
        if let Some(node) = current
            && self.pages[node] == Some(page)
        {
            return node;
        }
        if let Some(node) = self.free_nodes.get_mut(page).and_then(Vec::pop) {
            self.free_node(current, pages);
            return node;
        }
        if let Some(node) = current.or_else(|| self.blank_nodes.pop()) {
            return node;
        }
        if let Some(from) = self.page_with_most_free()
            && let Some(node) = self.free_nodes[from].pop()
        {
            return node;
        }
        self.nodes.resize(self.nodes.len() + 1);
        self.pages.push(None);
        self.nodes.len() - 1
    }

    fn collect_glyphs(&mut self, store: &Store<GlyphStyle>, run: Run, scale: f32) -> [u32; 2] {
        self.glyphs.clear();
        let slots = run.first..run.first + run.count;
        let (rects, styles) = (&store.rects()[slots.clone()], &store.styles()[slots]);
        if run.count == 1 {
            let [_, _, width, height] = styles[0].atlas;
            self.glyphs.push(RunGlyph {
                region: styles[0].atlas,
                at: [0, 0],
            });
            return [width, height].map(u32::from);
        }
        let texels = |points: f32| (points * scale).round() as u16;
        for (rect, style) in rects.iter().zip(styles) {
            self.glyphs.push(RunGlyph {
                region: style.atlas,
                at: [texels(rect.x - run.rect.x), texels(rect.y - run.rect.y)],
            });
        }
        texel_size(run.rect, scale)
    }

    #[cfg(test)]
    pub(crate) fn run_count(&self) -> usize {
        self.runs.iter().filter_map(|run| run.node).count()
    }

    #[cfg(test)]
    pub(crate) fn node_count(&self) -> usize {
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
        split_runs(store, 1.0, &mut runs);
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
