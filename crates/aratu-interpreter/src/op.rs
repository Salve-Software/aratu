//! An operation: a function that does what one instruction says, and what it does it with.

use crate::cpu::Cpu;

pub(crate) type Run = fn(&mut Cpu, At) -> At;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Op {
    pub(crate) run: Run,
    pub(crate) number: u64,
    pub(crate) d: u8,
    pub(crate) n: u8,
    pub(crate) m: u8,
    pub(crate) a: u8,
    pub(crate) shift: u8,
    pub(crate) kind: u8,
}

#[derive(Clone, Copy)]
pub(crate) struct At(*const Op);

impl At {
    pub(crate) const END: Self = Self(std::ptr::null());

    pub(crate) fn from_address(address: u64) -> Self {
        Self(address as *const Op)
    }

    pub(crate) fn address(self) -> u64 {
        self.0 as u64
    }

    pub(crate) fn op(self) -> &'static Op {
        // SAFETY: a program keeps its operations, and code that is right goes only from one of them to another.
        unsafe { &*self.0 }
    }

    pub(crate) fn is_end(self) -> bool {
        self.0.is_null()
    }

    pub(crate) fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }

    // Each operation goes to the next one itself. Only a jump back comes to `run` again, so that no loop can fill the
    // stack, whatever the compiler makes of an operation.
    #[inline]
    pub(crate) fn go_on(self, cpu: &mut Cpu) -> Self {
        if cfg!(last_calls_are_jumps) {
            (self.op().run)(cpu, self)
        } else {
            self
        }
    }

    pub(crate) fn away(self, by: u64) -> Self {
        Self(self.0.wrapping_offset(by as isize))
    }
}

impl Op {
    pub(crate) fn new<F: Fn(&mut Cpu, &Self) + Copy + 'static>(does: F) -> Self {
        Self::with(straight(does))
    }

    pub(crate) fn with(run: Run) -> Self {
        Self {
            run,
            number: 0,
            d: 0,
            n: 0,
            m: 0,
            a: 0,
            shift: 0,
            kind: 0,
        }
    }
}

pub(crate) fn straight<F: Fn(&mut Cpu, &Op) + Copy + 'static>(_: F) -> Run {
    fn run<F: Fn(&mut Cpu, &Op)>(cpu: &mut Cpu, at: At) -> At {
        does::<F>(cpu, at.op());
        at.next().go_on(cpu)
    }
    run::<F>
}

// For a function with something in memory of its own: the compiler keeps the stack for that until the call after it ends.
pub(crate) fn and_back<F: Fn(&mut Cpu, &Op) + Copy + 'static>(_: F) -> Run {
    fn run<F: Fn(&mut Cpu, &Op)>(cpu: &mut Cpu, at: At) -> At {
        does::<F>(cpu, at.op());
        at.next()
    }
    run::<F>
}

#[inline]
fn does<F: Fn(&mut Cpu, &Op)>(cpu: &mut Cpu, op: &Op) {
    const { assert!(size_of::<F>() == 0, "a function that keeps nothing") };
    // SAFETY: a function that keeps nothing has no bytes.
    let does: F = unsafe { std::mem::zeroed() };
    does(cpu, op);
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Word(pub(crate) u32);

impl Word {
    pub(crate) fn by_width<T>(self, wide: T, narrow: T) -> T {
        if self.has(31) { wide } else { narrow }
    }

    pub(crate) fn of_width<W, N>(self, wide: W, narrow: N) -> Run
    where
        W: Fn(&mut Cpu, &Op) + Copy + 'static,
        N: Fn(&mut Cpu, &Op) + Copy + 'static,
    {
        self.by_width(straight(wide), straight(narrow))
    }

    pub(crate) fn bits(self, high: u32, low: u32) -> u32 {
        self.0 >> low & (u32::MAX >> (31 - (high - low)))
    }

    pub(crate) fn has(self, bit: u32) -> bool {
        self.bits(bit, bit) == 1
    }

    pub(crate) fn signed(self, high: u32, low: u32) -> i64 {
        let above = 31 - high;
        i64::from((self.0 << above) as i32 >> (above + low))
    }

    pub(crate) fn d(self) -> u8 {
        self.bits(4, 0) as u8
    }

    pub(crate) fn n(self) -> u8 {
        self.bits(9, 5) as u8
    }

    pub(crate) fn a(self) -> u8 {
        self.bits(14, 10) as u8
    }

    pub(crate) fn m(self) -> u8 {
        self.bits(20, 16) as u8
    }
}
