//! The instructions that the program runs for others: each once, with 0 for the result and 1 to 3 for what goes in.
//! Those between a whole number and a float read register 9 and write register 0, of the kind that each of them is.

use std::arch::aarch64::uint8x16_t;
use std::arch::{asm, naked_asm};
use std::mem::transmute;

use crate::cpu::Flags;

#[derive(Clone, Copy, Debug)]
#[repr(u32)]
pub(super) enum Table {
    Same = 0,
    Alone = 512,
    Across = 1024,
    Different = 1536,
    Extra = 1792,
    OneSame = 2048,
    OneAlone = 2304,
    Pair = 2560,
    OneDifferent = 2816,
    OneExtra = 2944,
    Permute = 3072,
    FloatAlone = 3136,
    Convert = 3392,
    FloatPair = 3648,
    FloatCompare = 3712,
    FloatThree = 3728,
    DigestOfThree = 3744,
    Digest = 3752,
    Cipher = 3756,
    Four = 3760,
}

pub(crate) const COUNT: usize = 3762;
const BYTES: usize = 8;

pub(super) fn address(table: Table, index: u32) -> u64 {
    all().start + u64::from(table as u32 + index) * BYTES as u64
}

// There are some that no processor has among them, which nothing asks for.
pub(crate) fn all() -> std::ops::Range<u64> {
    let first = instructions as *const () as u64;
    first..first + (COUNT * BYTES) as u64
}

#[inline]
pub(super) fn apply(at: u64, given: [u128; 4]) -> u128 {
    // SAFETY: a vector has the bits of a number, and `at` is one of `instructions`, which change no more than this.
    unsafe {
        let [mut d, n, m, a] = transmute::<[u128; 4], [uint8x16_t; 4]>(given);
        asm!("blr {at}", at = in(reg) at, inout("v0") d, in("v1") n, in("v2") m, in("v3") a,
            lateout("x30") _, options(nomem, nostack));
        transmute::<uint8x16_t, u128>(d)
    }
}

#[inline]
pub(super) fn compare(at: u64, [n, m]: [u128; 2]) -> Flags {
    let flags: u64;
    // SAFETY: as in `apply`, and a comparison changes only the flags.
    unsafe {
        let [n, m] = transmute::<[u128; 2], [uint8x16_t; 2]>([n, m]);
        asm!("blr {at}", "mrs {flags}, nzcv", at = in(reg) at, flags = lateout(reg) flags,
            in("v1") n, in("v2") m, lateout("x30") _, options(nomem, nostack));
    }
    Flags(flags)
}

#[inline]
pub(super) fn from_whole(at: u64, d: u128, whole: u64) -> u128 {
    // SAFETY: as in `apply`.
    unsafe {
        let mut d = transmute::<u128, uint8x16_t>(d);
        asm!("blr {at}", at = in(reg) at, inout("v0") d, in("x9") whole,
            lateout("x30") _, options(nomem, nostack));
        transmute::<uint8x16_t, u128>(d)
    }
}

#[inline]
pub(super) fn to_whole(at: u64, n: u128) -> u64 {
    let whole: u64;
    // SAFETY: as in `apply`.
    unsafe {
        let n = transmute::<u128, uint8x16_t>(n);
        asm!("blr {at}", at = in(reg) at, in("v9") n, lateout("x0") whole,
            lateout("x30") _, options(nomem, nostack));
    }
    whole
}

#[unsafe(naked)]
unsafe extern "C" fn instructions() {
    naked_asm!(
        ".macro class count, word, bits:vararg",
        ".set i, 0",
        ".rept \\count",
        ".inst \\word | \\bits",
        "ret",
        ".set i, i + 1",
        ".endr",
        ".endm",
        "class 512, 0x0e220420, ((i >> 8) << 30) | (((i >> 7) & 1) << 29) | (((i >> 5) & 3) << 22) | ((i & 31) << 11)",
        "class 512, 0x0e200820, ((i >> 8) << 30) | (((i >> 7) & 1) << 29) | (((i >> 5) & 3) << 22) | ((i & 31) << 12)",
        "class 512, 0x0e300820, ((i >> 8) << 30) | (((i >> 7) & 1) << 29) | (((i >> 5) & 3) << 22) | ((i & 31) << 12)",
        "class 256, 0x0e220020, ((i >> 7) << 30) | (((i >> 6) & 1) << 29) | (((i >> 4) & 3) << 22) | ((i & 15) << 12)",
        "class 256, 0x0e028420, ((i >> 7) << 30) | (((i >> 6) & 1) << 29) | (((i >> 4) & 3) << 22) | ((i & 15) << 11)",
        "class 256, 0x5e220420, ((i >> 7) << 29) | (((i >> 5) & 3) << 22) | ((i & 31) << 11)",
        "class 256, 0x5e200820, ((i >> 7) << 29) | (((i >> 5) & 3) << 22) | ((i & 31) << 12)",
        "class 256, 0x5e300820, ((i >> 7) << 29) | (((i >> 5) & 3) << 22) | ((i & 31) << 12)",
        "class 128, 0x5e220020, ((i >> 6) << 29) | (((i >> 4) & 3) << 22) | ((i & 15) << 12)",
        "class 128, 0x5e028420, ((i >> 6) << 29) | (((i >> 4) & 3) << 22) | ((i & 15) << 11)",
        "class 64, 0x0e020820, ((i >> 5) << 30) | (((i >> 3) & 3) << 22) | ((i & 7) << 12)",
        "class 256, 0x1e204020, ((i >> 6) << 22) | ((i & 63) << 15)",
        "class 128, 0x1e200120, ((i >> 5) << 22) | ((i & 31) << 16)",
        "class 128, 0x9e200120, ((i >> 5) << 22) | ((i & 31) << 16)",
        "class 64, 0x1e220820, ((i >> 4) << 22) | ((i & 15) << 12)",
        "class 16, 0x1e222020, ((i >> 2) << 22) | ((i & 3) << 3)",
        "class 16, 0x1f020c20, ((i >> 2) << 22) | (((i >> 1) & 1) << 21) | ((i & 1) << 15)",
        "class 8, 0x5e020020, (i << 12)",
        "class 4, 0x5e280820, (i << 12)",
        "class 4, 0x4e284820, (i << 12)",
        "class 2, 0xce020c20, (i << 21)",
        ".purgem class",
    )
}
