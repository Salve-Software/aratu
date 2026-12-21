//! Text a word at a time: glyphs side by side are one picture, and take one node.

use aratu_render::SyncStats;
use aratu_scene::{Atlas, GlyphStyle, Rect, Store};
use objc2_quartz_core::CALayer;

use crate::layers::Nodes;
use crate::tints::{Letter, Tints};

/// Glyphs in one word at most, whatever they spell.
const LONGEST: usize = 32;
/// How far apart two glyphs of a word may be, in heights of the tallest before them.
const GAP: f32 = 0.35;

/// Consecutive slots whose glyphs are drawn together, and the frame they fill.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Word {
    first: usize,
    count: usize,
    rect: Rect,
}

/// Whether a glyph is drawn texel by pixel, so that it can be put in a picture with others.
fn is_exact(rect: Rect, style: &GlyphStyle, scale: f32) -> bool {
    let [_, _, width, height] = style.atlas.map(f32::from);
    let close = |side: f32, texels: f32| (side * scale - texels).abs() < 0.01;
    close(rect.w, width) && close(rect.h, height)
}

fn is_beside(word: Rect, next: Rect) -> bool {
    let gap = next.x - (word.x + word.w);
    let reach = word.h.max(next.h);
    let level = next.y < word.y + word.h + reach && word.y < next.y + next.h + reach;
    level && gap <= GAP * reach && gap > -reach && next.x >= word.x
}

fn union(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    let (right, bottom) = ((a.x + a.w).max(b.x + b.w), (a.y + a.h).max(b.y + b.h));
    Rect::new(x, y, right - x, bottom - y)
}

/// Splits the glyphs of a store into words, in slot order, leaving out free slots.
fn split(store: &Store<GlyphStyle>, scale: f32, words: &mut Vec<Word>) {
    words.clear();
    let (rects, styles) = (store.rects(), store.styles());
    let mut open: Option<Word> = None;
    for (slot, (rect, style)) in rects.iter().zip(styles).enumerate() {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            words.extend(open.take());
            continue;
        }
        let exact = is_exact(*rect, style, scale);
        if let Some(word) = &mut open
            && exact
            && word.count < LONGEST
            && styles[word.first].color == style.color
            && is_beside(word.rect, *rect)
        {
            word.count += 1;
            word.rect = union(word.rect, *rect);
            continue;
        }
        words.extend(open.take());
        let word = Word {
            first: slot,
            count: 1,
            rect: *rect,
        };
        match exact {
            true => open = Some(word),
            false => words.push(word),
        }
    }
    words.extend(open);
}

/// The nodes of a glyph store's words; a word keeps its own while it starts at the same slot.
pub(crate) struct Words {
    nodes: Nodes<([u16; 4], u32)>,
    node_at: Vec<Option<usize>>,
    free: Vec<usize>,
    words: Vec<Word>,
    letters: Vec<Letter>,
}

impl Words {
    pub(crate) fn new(container: &CALayer) -> Self {
        Self {
            nodes: Nodes::new(container),
            node_at: Vec::new(),
            free: Vec::new(),
            words: Vec::new(),
            letters: Vec::new(),
        }
    }

    /// Splits the store again if it changed or its layer left, or if `all` of it is to show anew.
    pub(crate) fn sync(
        &mut self,
        store: &mut Store<GlyphStyle>,
        atlas: &Atlas,
        tints: &mut Tints,
        scale: f32,
        all: bool,
        stats: &mut SyncStats,
    ) {
        let removed = store.slots() < self.node_at.len();
        if !all && !removed && !store.is_dirty() {
            return;
        }
        store.flush_rects(|_, _| {});
        store.flush_styles(|_, _| {});
        split(store, scale, &mut self.words);

        let mut starts = self.words.iter().map(|word| word.first).peekable();
        for (slot, node) in self.node_at.iter_mut().enumerate() {
            while starts.next_if(|start| *start < slot).is_some() {}
            if starts.peek() != Some(&slot)
                && let Some(node) = node.take()
            {
                self.nodes.place(node, Rect::default(), stats);
                self.free.push(node);
            }
        }
        self.node_at.resize(store.slots(), None);
        if all {
            for node in &self.free {
                self.nodes.clear(*node);
            }
        }

        for at in 0..self.words.len() {
            let word = self.words[at];
            let node = match self.node_at[word.first].or_else(|| self.free.pop()) {
                Some(node) => node,
                None => {
                    self.nodes.grow(self.nodes.len() + 1);
                    self.nodes.len() - 1
                }
            };
            self.node_at[word.first] = Some(node);
            self.nodes.place(node, word.rect, stats);

            let size = self.spell(store, word, scale);
            let color = store.styles()[word.first].color;
            let Some(region) = tints.find(atlas, color, &self.letters, size) else {
                continue;
            };
            let now = (region, tints.generation());
            let before = self.nodes.shown(node);
            if before != Some(now) {
                let replace = before.is_none_or(|(_, sheet)| sheet != now.1);
                tints.show(self.nodes.node(node), region, replace);
                self.nodes.set_shown(node, Some(now));
                stats.add(0);
            }
        }
    }

    /// Puts a word's glyphs in `letters`, and returns its size in texels.
    fn spell(&mut self, store: &Store<GlyphStyle>, word: Word, scale: f32) -> [u32; 2] {
        self.letters.clear();
        let slots = word.first..word.first + word.count;
        let (rects, styles) = (&store.rects()[slots.clone()], &store.styles()[slots]);
        if word.count == 1 {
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
                at: [texels(rect.x - word.rect.x), texels(rect.y - word.rect.y)],
            });
        }
        [texels(word.rect.w), texels(word.rect.h)].map(u32::from)
    }

    /// The area of every word there is, in texels, each told apart by a hash of its letters.
    pub(crate) fn areas(
        &mut self,
        store: &Store<GlyphStyle>,
        scale: f32,
        mut each: impl FnMut(u64, [u32; 2]),
    ) {
        split(store, scale, &mut self.words);
        for at in 0..self.words.len() {
            let word = self.words[at];
            let size = self.spell(store, word, scale);
            let color = store.styles()[word.first].color;
            each(crate::tints::hash_of(color, &self.letters), size);
        }
    }

    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.node_at.iter().flatten().count()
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
        let mut words = Vec::new();
        split(store, 1.0, &mut words);
        words.iter().map(|word| (word.first, word.count)).collect()
    }

    #[test]
    fn a_space_a_color_and_a_free_slot_end_a_word() {
        let mut store = Store::default();
        for x in [0.0, 9.0, 18.0, 32.0, 41.0] {
            letter(&mut store, x, Rgba::BLACK);
        }
        assert_eq!(spans(&store), [(0, 3), (3, 2)], "a gap of six points");

        letter(&mut store, 50.0, Rgba::WHITE);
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
    fn glyphs_of_another_line_or_drawn_at_another_size_are_words_apart() {
        let mut store = Store::default();
        let style = GlyphStyle::new(0, 0, 8, 10, Rgba::BLACK);
        store.insert(Rect::new(0.0, 0.0, 8.0, 10.0), style);
        store.insert(Rect::new(0.0, 40.0, 8.0, 10.0), style);
        store.insert(Rect::new(9.0, 40.0, 16.0, 20.0), style);
        store.insert(Rect::new(26.0, 40.0, 8.0, 10.0), style);

        assert_eq!(spans(&store), [(0, 1), (1, 1), (2, 1), (3, 1)]);
    }
}
