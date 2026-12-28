//! Paddings and gaps that are fractions. They take no room until it is known what they are of, and
//! only the boxes with any of them in come here.

use super::arranged::answers::Answers;
use super::{AvailableWidth, Flow};
use crate::tree::{MeasureCache, NONE, Node};

struct Padded {
    node: usize,
    padding: [f32; 4],
    answers: MeasureCache,
    arranged: Option<Answers>,
}

impl Flow<'_> {
    pub(crate) fn resolve_padding(&mut self, node: usize, width: f32) {
        if self.styles.has_said_spaces() {
            self.pad(node, width);
        }
    }

    // With another padding, what was measured and placed says nothing anymore, and the box around may
    // be done.
    #[cold]
    fn pad(&mut self, node: usize, width: f32) {
        let padding = self.styles.padding_in(node, self.styles.grid.points(width));
        let before = &self.styles.common(node).padding;
        let Some(padding) = padding.filter(|padding| *padding != before.get()) else {
            return;
        };
        before.set(padding);
        self.forget_measures(node);
        let Node { parent, .. } = self.nodes[node];
        if parent != NONE && self.nodes[parent as usize].is_laid_out() {
            self.forget_what_is_inside(parent);
            self.found.to_check.push(parent);
        }
    }

    pub(super) fn forget_measures(&mut self, node: usize) {
        self.forget_answers(node);
        self.nodes[node].laid_in = Node::NO_SIZE;
        if !self.nodes[node].fresh {
            self.note_rearranged(node);
        }
    }

    fn forget_answers(&mut self, node: usize) -> (MeasureCache, Option<Answers>) {
        self.found.least_heights.clear();
        let it = &mut self.nodes[node];
        let answers = std::mem::replace(&mut it.answers, MeasureCache::LOST);
        let place = it.has_rules().then(|| self.rules.place(node));
        (answers, place.map(|place| self.arranged.lose(place)))
    }

    pub(crate) fn resolve_gaps(&self, node: usize, inside: [f32; 2]) {
        let inside = inside.map(|side| self.styles.grid.points(side));
        self.styles.resolve_gaps(node, inside);
    }

    fn padded_by_fractions(&self, node: usize) -> Vec<usize> {
        let (mut padded, mut next) = (Vec::new(), self.nodes[node].first);
        while next != NONE {
            let child = next as usize;
            next = self.nodes[child].next;
            let is_padded = self.styles.padding_in(child, 0.0).is_some();
            if is_padded && self.styles.common(child).in_flow() {
                padded.push(child);
            }
        }
        padded
    }

    fn resolve_inside(&mut self, node: usize, inside: [f32; 2]) {
        for child in self.padded_by_fractions(node) {
            self.pad(child, inside[0]);
        }
        self.resolve_gaps(node, inside);
    }

    pub(super) fn resolve_for_height(&mut self, node: usize, width: f32) {
        let style = self.style(node);
        let inside = (width - style.padding_size()[0]).max(0.0);
        self.resolve_inside(node, [inside, f32::NAN]);
        let all = self.width_inside(node, style, inside);
        if all != inside {
            self.resolve_inside(node, [all, f32::NAN]);
        }
    }

    fn resolve_for_place(&mut self, node: usize, size: [f32; 2], definite: bool) {
        let known = |[width, height]: [f32; 2]| [width, if definite { height } else { f32::NAN }];
        let style = self.style(node);
        let inside = style.inside_of(size);
        self.resolve_inside(node, known(inside));
        let all = self.room_inside(node, style, size);
        if all != inside {
            self.resolve_inside(node, known(all));
        }
    }

    #[inline(never)]
    pub(super) fn width_with_fractions(
        &mut self,
        node: usize,
        room: AvailableWidth,
        height: f32,
    ) -> f32 {
        if let Some(width) = self.cached_width(node, room, height) {
            return width;
        }
        self.beside_fractions(node, |it| it.content_width(node, room, height))
    }

    #[inline(never)]
    pub(super) fn height_with_fractions(&mut self, node: usize, width: f32, is_final: bool) -> f32 {
        let mut heights = self.nodes[node].answers.heights.iter();
        if let Some([_, height]) = heights.find(|[asked, _]| *asked == width) {
            return *height;
        }
        self.resolve_for_height(node, width);
        self.as_any_other(node, |it| it.height_of_content(node, width, is_final))
    }

    #[inline(never)]
    pub(super) fn place_with_fractions(
        &mut self,
        node: usize,
        at: [f32; 2],
        size: [f32; 2],
        definite: bool,
    ) {
        let it = &self.nodes[node];
        if it.first != NONE && !it.is_laid_in(size, definite) {
            self.resolve_for_place(node, size, definite);
        }
        self.as_any_other(node, |it| it.place_node(node, at, size, definite));
    }

    fn as_any_other<Told>(&mut self, node: usize, ask: impl FnOnce(&mut Self) -> Told) -> Told {
        let ways = std::mem::take(&mut self.nodes[node].ways);
        let told = ask(self);
        self.nodes[node].ways = ways;
        told
    }

    #[cold]
    pub(super) fn widest_inside(&mut self, node: usize) -> f32 {
        let room = AvailableWidth::MaxContent;
        if !self.styles.has_said_spaces() {
            return self.widest_child(node, room, f32::NAN);
        }
        self.beside_fractions(node, |it| it.widest_child(node, room, f32::NAN))
    }

    // Where the width around is what is being looked for.
    fn beside_fractions(&mut self, node: usize, ask: impl FnOnce(&mut Self) -> f32) -> f32 {
        let mut padded = Vec::new();
        for child in self.padded_by_fractions(node) {
            padded.extend(self.unpad(child));
        }
        let gaps = self.styles.common(node).gaps.get();
        self.resolve_gaps(node, [f32::NAN; 2]);
        let told = self.as_any_other(node, ask);
        self.styles.common(node).gaps.set(gaps);
        for child in padded {
            self.pad_again(child);
        }
        told
    }

    fn unpad(&mut self, node: usize) -> Option<Padded> {
        let given = self.styles.padding_in(node, 0.0)?;
        let padding = self.styles.common(node).padding.replace(given);
        (padding != given).then(|| {
            let (answers, arranged) = self.forget_answers(node);
            Padded {
                node,
                padding,
                answers,
                arranged,
            }
        })
    }

    fn pad_again(&mut self, padded: Padded) {
        let Padded {
            node,
            padding,
            answers,
            arranged,
        } = padded;
        self.styles.common(node).padding.set(padding);
        self.nodes[node].answers = MeasureCache {
            lost: true,
            ..answers
        };
        if let Some(arranged) = arranged {
            self.arranged
                .give_back_without_notes(self.rules.place(node), arranged);
        }
    }
}
