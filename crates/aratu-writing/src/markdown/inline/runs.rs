//! Stars, lines and other signs around words. Which of them belong together is what the specification of
//! Markdown says, and each is looked at once, however many there are.

use crate::mark::Mark;

pub(super) const SIGNS: [char; 4] = ['*', '_', '~', '='];
pub(super) const MARKS: [Mark; 4] = [Mark::Bold, Mark::Italic, Mark::Strike, Mark::Highlight];

pub(super) type OfEachMark = [usize; MARKS.len()];

const BOLD: usize = 0;
const ITALIC: usize = 1;
const STRIKE: usize = 2;
const HIGHLIGHT: usize = 3;

// So many of a sign in a row, as `**`, which may begin a style, end one, or be letters after all.
pub(super) struct Run {
    pub(super) node: usize,
    pub(super) left: usize,
    pub(super) ended: OfEachMark,
    pub(super) begun: OfEachMark,
    sign: usize,
    length: usize,
    begins: bool,
    ends: bool,
}

fn is_punctuation(letter: char) -> bool {
    !letter.is_alphanumeric() && !letter.is_whitespace()
}

impl Run {
    pub(super) fn new(
        [node, sign, length]: [usize; 3],
        [before, after]: [Option<char>; 2],
    ) -> Self {
        let is_blank = |side: Option<char>| side.is_none_or(char::is_whitespace);
        let is_sign = |side: Option<char>| side.is_some_and(is_punctuation);
        let is_free = |side| is_blank(side) || is_sign(side);
        let begins = !is_blank(after) && (!is_sign(after) || is_free(before));
        let ends = !is_blank(before) && (!is_sign(before) || is_free(after));
        let is_in_words = SIGNS[sign] == '_';
        Self {
            node,
            left: length,
            ended: OfEachMark::default(),
            begun: OfEachMark::default(),
            sign,
            length,
            begins: begins && (!is_in_words || !ends || is_sign(before)),
            ends: ends && (!is_in_words || !begins || is_sign(after)),
        }
    }

    // One in the middle of a word could be either, and there `**` does not go with `*`.
    fn is_ended_by(&self, end: &Self) -> bool {
        let is_unclear = self.ends || end.begins;
        let is_of_threes = |count: usize| count.is_multiple_of(3);
        let are_both = is_of_threes(self.length) && is_of_threes(end.length);
        !is_unclear || are_both || !is_of_threes(self.length + end.length)
    }

    fn kind_of_end(&self) -> usize {
        self.length % 3 + 3 * usize::from(self.begins)
    }

    fn mark(&self, most: usize) -> Option<(usize, usize)> {
        match (SIGNS[self.sign], self.left.min(most)) {
            ('*' | '_', 2..) => Some((BOLD, 2)),
            ('*' | '_', 1) => Some((ITALIC, 1)),
            ('~', 2..) => Some((STRIKE, 2)),
            ('=', 2..) => Some((HIGHLIGHT, 2)),
            _ => None,
        }
    }

    fn is_used_up(&self) -> bool {
        self.mark(usize::MAX).is_none()
    }
}

pub(super) fn pair(runs: &mut [Run]) {
    let mut begun: [Vec<usize>; SIGNS.len()] = Default::default();
    let mut tried = [[0; 6]; SIGNS.len()];
    for at in 0..runs.len() {
        let sign = runs[at].sign;
        let tried = &mut tried[sign][runs[at].kind_of_end()];
        while runs[at].ends && !runs[at].is_used_up() {
            let new = begun[sign].partition_point(|begin| *begin < *tried);
            let mut untried = begun[sign][new..].iter().rev();
            let nearest = untried.find(|begin| runs[**begin].is_ended_by(&runs[at]));
            let Some(&begin) = nearest else {
                *tried = at;
                break;
            };
            for others in &mut begun {
                let before = others.partition_point(|other| *other <= begin);
                others.truncate(before);
            }
            let Some((mark, taken)) = runs[at].mark(runs[begin].left) else {
                break;
            };
            runs[begin].left -= taken;
            runs[begin].begun[mark] += 1;
            runs[at].left -= taken;
            runs[at].ended[mark] += 1;
            if runs[begin].is_used_up() {
                begun[sign].pop();
            }
        }
        if runs[at].begins && !runs[at].is_used_up() {
            begun[sign].push(at);
        }
    }
}
