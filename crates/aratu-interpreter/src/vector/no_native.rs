//! Another processor has none of the instructions: there a program is only looked at.

use crate::cpu::Flags;

#[derive(Clone, Copy, Debug)]
pub(super) enum Table {
    Same,
    Alone,
    Across,
    Different,
    Extra,
    OneSame,
    OneAlone,
    Pair,
    OneDifferent,
    OneExtra,
    Permute,
    FloatAlone,
    Convert,
    FloatPair,
    FloatCompare,
    FloatThree,
    DigestOfThree,
    Digest,
    Cipher,
    Four,
}

pub(super) fn address(_: Table, _: u32) -> u64 {
    0
}

pub(super) fn apply(_: u64, _: [u128; 4]) -> u128 {
    unreachable!("a program begins only on its own processor")
}

pub(super) fn compare(_: u64, _: [u128; 2]) -> Flags {
    unreachable!("a program begins only on its own processor")
}

pub(super) fn from_whole(_: u64, _: u128, _: u64) -> u128 {
    unreachable!("a program begins only on its own processor")
}

pub(super) fn to_whole(_: u64, _: u128) -> u64 {
    unreachable!("a program begins only on its own processor")
}
