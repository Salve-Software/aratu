//! The registers of a call that runs as data.

use std::mem::offset_of;

use crate::bridge::room::Room;
use crate::memory::ordered::Watched;

pub(crate) const LINK: u8 = 30;
pub(crate) const STACK: u8 = 31;
pub(crate) const ZERO: u8 = 32;
pub(crate) const NOWHERE: u8 = 33;

const LOW_HALF: u64 = 0xffff_ffff;

// The registers have more names than in the processor: `ZERO` is never written, and `NOWHERE` never read.
#[repr(C, align(16))]
pub(crate) struct Cpu {
    x: [u64; 64],
    v: [u128; 32],
    pub(crate) flags: Flags,
    own_stack: u64,
    room: *const Room,
    pub(crate) end: [u64; 2],
    pub(crate) left: u64,
    pub(crate) watched: Watched,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(transparent)]
pub(crate) struct Flags(pub(crate) u64);

impl Cpu {
    #[inline]
    pub(crate) fn x(&self, name: u8) -> u64 {
        self.x[usize::from(name) % 64]
    }

    #[inline]
    pub(crate) fn set(&mut self, name: u8, value: u64) {
        self.x[usize::from(name) % 64] = value;
    }

    #[inline]
    pub(crate) fn put<const IS_WIDE: bool>(&mut self, name: u8, value: u64) {
        self.set(name, if IS_WIDE { value } else { value & LOW_HALF });
    }

    #[inline]
    pub(crate) fn v(&self, name: u8) -> u128 {
        self.v[usize::from(name) % 32]
    }

    #[inline]
    pub(crate) fn set_v(&mut self, name: u8, value: u128) {
        self.v[usize::from(name) % 32] = value;
    }
}

impl Cpu {
    pub(crate) const VECTORS: usize = offset_of!(Self, v);
    pub(crate) const OWN_STACK: usize = offset_of!(Self, own_stack);
    pub(crate) const ROOM: usize = offset_of!(Self, room);

    pub(crate) fn new(room: *const Room) -> Self {
        Self {
            x: [0; 64],
            v: [0; 32],
            flags: Flags::default(),
            own_stack: 0,
            room,
            end: [0; 2],
            left: 0,
            watched: Watched::default(),
        }
    }
}

impl Flags {
    const CARRY: u64 = 1 << 29;

    pub(crate) fn new([is_negative, is_zero, has_carry, overflows]: [bool; 4]) -> Self {
        let bits = u64::from(is_negative) << 3 | u64::from(is_zero) << 2;
        Self::from_bits(bits | u64::from(has_carry) << 1 | u64::from(overflows))
    }

    pub(crate) fn from_bits(bits: u64) -> Self {
        Self(bits << 28)
    }

    #[inline]
    pub(crate) fn hold(self, condition: u8) -> bool {
        HOLDS[usize::from(condition) % 16] >> (self.0 >> 28 & 15) & 1 == 1
    }

    pub(crate) fn has_carry(self) -> bool {
        self.0 & Self::CARRY != 0
    }
}

// A difference is the sum with all bits of `b` turned, and a carry.
#[inline]
pub(crate) fn sum<const IS_WIDE: bool>(a: u64, b: u64, carry: bool) -> (u64, Flags) {
    if IS_WIDE {
        let (sum, first) = a.overflowing_add(b);
        let (sum, second) = sum.overflowing_add(carry.into());
        let overflows = ((a ^ sum) & (b ^ sum)) >> 63 == 1;
        let flags = Flags::new([sum >> 63 == 1, sum == 0, first || second, overflows]);
        return (sum, flags);
    }
    let [a, b] = [a & LOW_HALF, b & LOW_HALF];
    let whole = a + b + u64::from(carry);
    let sum = whole & LOW_HALF;
    let overflows = ((a ^ sum) & (b ^ sum)) >> 31 == 1;
    let flags = Flags::new([sum >> 31 == 1, sum == 0, whole > LOW_HALF, overflows]);
    (sum, flags)
}

pub(crate) fn flags_of_logic<const IS_WIDE: bool>(value: u64) -> Flags {
    let sign = if IS_WIDE { 63 } else { 31 };
    Flags::new([value >> sign & 1 == 1, value == 0, false, false])
}

pub(crate) fn read_from(register: u8) -> u8 {
    if register == 31 { ZERO } else { register }
}

pub(crate) fn written_to(register: u8) -> u8 {
    if register == 31 { NOWHERE } else { register }
}

const HOLDS: [u16; 16] = conditions_by_flags();

const fn conditions_by_flags() -> [u16; 16] {
    let mut table = [0; 16];
    let mut condition = 0;
    while condition < 16 {
        let mut flags = 0_u16;
        while flags < 16 {
            let [n, z, c, v] = [flags & 8, flags & 4, flags & 2, flags & 1];
            let holds = holds(condition, [n != 0, z != 0, c != 0, v != 0]);
            table[condition] |= (holds as u16) << flags;
            flags += 1;
        }
        condition += 1;
    }
    table
}

const fn holds(condition: usize, [n, z, c, v]: [bool; 4]) -> bool {
    let holds = match condition / 2 {
        0 => z,
        1 => c,
        2 => n,
        3 => v,
        4 => c && !z,
        5 => n == v,
        6 => n == v && !z,
        _ => return true,
    };
    holds != (condition % 2 == 1)
}
