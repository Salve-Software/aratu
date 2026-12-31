//! From an instruction to the operation that does the same.

use crate::op::{Op, Word};
use crate::{branch, memory, vector, whole};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Here {
    pub(crate) start: u64,
    pub(crate) index: usize,
    pub(crate) count: usize,
    pub(crate) at: Option<u64>,
    pub(crate) leads_away: bool,
}

impl Here {
    pub(crate) fn address(self) -> u64 {
        self.start + 4 * self.index as u64
    }

    pub(crate) fn has(self, instructions_away: i64) -> bool {
        let index = self.index as i64 + instructions_away;
        (0..self.count as i64).contains(&index)
    }
}

pub(crate) fn decode(word: Word, here: Here) -> Option<Op> {
    match word.bits(28, 25) {
        0b1000 | 0b1001 => whole::immediate::decode(word, here),
        0b1010 | 0b1011 => branch::decode(word, here),
        0b0100 | 0b0110 | 0b1100 | 0b1110 => memory::decode(word, here),
        0b0101 | 0b1101 => whole::register::decode(word),
        0b0111 | 0b1111 => vector::decode(word),
        _ => None,
    }
}
