//! One instruction on the processor itself, with all registers given and taken.

use std::cell::Cell;
use std::ffi::{c_int, c_void};
use std::io::Write;
use std::{mem, process, ptr, slice};

use crate::cpu::{Cpu, Flags};

pub(super) const REGISTERS: u8 = 31;
pub(super) const OF_THE_SYSTEM: u8 = 18;

#[repr(C, align(16))]
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Registers {
    pub(super) x: [u64; 32],
    pub(super) v: [u128; 32],
    pub(super) flags: u64,
}

pub(super) struct Processor {
    code: *mut u32,
    hole: usize,
}

unsafe extern "C" {
    fn mmap(
        at: *mut c_void,
        length: usize,
        protection: c_int,
        flags: c_int,
        file: c_int,
        offset: i64,
    ) -> *mut c_void;
    #[cfg(target_vendor = "apple")]
    fn pthread_jit_write_protect_np(is_on: c_int);
    #[cfg(target_vendor = "apple")]
    fn sys_icache_invalidate(at: *mut c_void, length: usize);
    fn signal(number: c_int, action: extern "C" fn(c_int)) -> usize;
    static aratu_step: u32;
    static aratu_step_hole: u32;
    static aratu_step_end: u32;
}

thread_local! {
    static LAST: Cell<u32> = const { Cell::new(0) };
}

pub(super) const PLACE_IN_CODE: &str = "aratu_step";
const NO_INSTRUCTION: c_int = 4;
const PAGE: usize = 16384;
const ALL: c_int = 7;
#[cfg(target_vendor = "apple")]
const PRIVATE_FOR_CODE: c_int = 0x1802;
#[cfg(not(target_vendor = "apple"))]
const PRIVATE_FOR_CODE: c_int = 0x22;

impl Registers {
    pub(super) fn cpu(&self) -> Cpu {
        // SAFETY: it is only numbers and an address, which can be zeros.
        let mut cpu: Cpu = unsafe { mem::zeroed() };
        for name in 0..32 {
            cpu.set(name, self.x[usize::from(name)]);
            cpu.set_v(name, self.v[usize::from(name)]);
        }
        cpu.flags = Flags(self.flags);
        cpu
    }

    pub(super) fn of(cpu: &Cpu) -> Self {
        Self {
            x: std::array::from_fn(|name| cpu.x(name as u8)),
            v: std::array::from_fn(|name| cpu.v(name as u8)),
            flags: cpu.flags.0,
        }
    }
}

impl Processor {
    pub(super) fn new() -> Self {
        let all = [
            &raw const aratu_step,
            &raw const aratu_step_hole,
            &raw const aratu_step_end,
        ];
        let [start, hole, end] = all;
        // SAFETY: these three are places in the same piece of code, and the new page is larger than that.
        unsafe {
            signal(NO_INSTRUCTION, tell_of_the_last);
            let code = mmap(ptr::null_mut(), PAGE, ALL, PRIVATE_FOR_CODE, -1, 0).cast::<u32>();
            assert!(code as isize != -1, "a page for code");
            let count = end.offset_from(start) as usize;
            let own = slice::from_raw_parts(start, count);
            let this = Self {
                code,
                hole: hole.offset_from(start) as usize,
            };
            this.write(0, own);
            this
        }
    }

    pub(super) fn step(&self, word: u32, registers: &mut Registers) {
        trying(word);
        self.write(self.hole, &[word]);
        // SAFETY: the page has `aratu_step`, which takes this pointer, with an instruction that is right for them.
        unsafe {
            let step: unsafe extern "C" fn(*mut Registers) = mem::transmute(self.code);
            step(registers);
        }
    }

    fn write(&self, at: usize, words: &[u32]) {
        // SAFETY: the page is this processor's, and has room for them.
        unsafe {
            let to = self.code.add(at);
            #[cfg(target_vendor = "apple")]
            pthread_jit_write_protect_np(0);
            to.copy_from(words.as_ptr(), words.len());
            #[cfg(target_vendor = "apple")]
            {
                pthread_jit_write_protect_np(1);
                sys_icache_invalidate(to.cast(), size_of_val(words));
            }
            #[cfg(not(target_vendor = "apple"))]
            for word in 0..words.len() {
                std::arch::asm!("dc cvau, {0}", "dsb ish", "ic ivau, {0}", "dsb ish", "isb", in(reg) to.add(word));
            }
        }
    }
}

pub(super) fn place_in_code() -> u64 {
    (&raw const aratu_step) as u64
}

pub(super) fn trying(word: u32) {
    LAST.set(word);
}

extern "C" fn tell_of_the_last(_: c_int) {
    let told = format!("the processor does not know {:08x}\n", LAST.get());
    let _ = std::io::stderr().write_all(told.as_bytes());
    process::abort();
}

macro_rules! place {
    ($name:literal) => {
        concat!(
            ".globl _", $name, "\n_", $name, ":\n", ".globl ", $name, "\n", $name, ":"
        )
    };
}

std::arch::global_asm!(
    ".text",
    ".p2align 2",
    place!("aratu_step"),
    "stp x29, x30, [sp, #-192]!",
    "stp x19, x20, [sp, #16]",
    "stp x21, x22, [sp, #32]",
    "stp x23, x24, [sp, #48]",
    "stp x25, x26, [sp, #64]",
    "stp x27, x28, [sp, #80]",
    "stp d8, d9, [sp, #96]",
    "stp d10, d11, [sp, #112]",
    "stp d12, d13, [sp, #128]",
    "stp d14, d15, [sp, #144]",
    "str x0, [sp, #160]",
    "add x1, x0, #256",
    "ld1 {{v0.16b, v1.16b, v2.16b, v3.16b}}, [x1], #64",
    "ld1 {{v4.16b, v5.16b, v6.16b, v7.16b}}, [x1], #64",
    "ld1 {{v8.16b, v9.16b, v10.16b, v11.16b}}, [x1], #64",
    "ld1 {{v12.16b, v13.16b, v14.16b, v15.16b}}, [x1], #64",
    "ld1 {{v16.16b, v17.16b, v18.16b, v19.16b}}, [x1], #64",
    "ld1 {{v20.16b, v21.16b, v22.16b, v23.16b}}, [x1], #64",
    "ld1 {{v24.16b, v25.16b, v26.16b, v27.16b}}, [x1], #64",
    "ld1 {{v28.16b, v29.16b, v30.16b, v31.16b}}, [x1], #64",
    "ldr x1, [x1]",
    "msr nzcv, x1",
    "ldp x2, x3, [x0, #16]",
    "ldp x4, x5, [x0, #32]",
    "ldp x6, x7, [x0, #48]",
    "ldp x8, x9, [x0, #64]",
    "ldp x10, x11, [x0, #80]",
    "ldp x12, x13, [x0, #96]",
    "ldp x14, x15, [x0, #112]",
    "ldp x16, x17, [x0, #128]",
    "ldr x19, [x0, #152]",
    "ldp x20, x21, [x0, #160]",
    "ldp x22, x23, [x0, #176]",
    "ldp x24, x25, [x0, #192]",
    "ldp x26, x27, [x0, #208]",
    "ldp x28, x29, [x0, #224]",
    "ldr x30, [x0, #240]",
    "ldp x0, x1, [x0]",
    place!("aratu_step_hole"),
    "nop",
    "stp x0, x1, [sp, #168]",
    "ldr x0, [sp, #160]",
    "stp x2, x3, [x0, #16]",
    "stp x4, x5, [x0, #32]",
    "stp x6, x7, [x0, #48]",
    "stp x8, x9, [x0, #64]",
    "stp x10, x11, [x0, #80]",
    "stp x12, x13, [x0, #96]",
    "stp x14, x15, [x0, #112]",
    "stp x16, x17, [x0, #128]",
    "str x19, [x0, #152]",
    "stp x20, x21, [x0, #160]",
    "stp x22, x23, [x0, #176]",
    "stp x24, x25, [x0, #192]",
    "stp x26, x27, [x0, #208]",
    "stp x28, x29, [x0, #224]",
    "str x30, [x0, #240]",
    "ldp x2, x3, [sp, #168]",
    "stp x2, x3, [x0]",
    "mrs x2, nzcv",
    "add x1, x0, #256",
    "st1 {{v0.16b, v1.16b, v2.16b, v3.16b}}, [x1], #64",
    "st1 {{v4.16b, v5.16b, v6.16b, v7.16b}}, [x1], #64",
    "st1 {{v8.16b, v9.16b, v10.16b, v11.16b}}, [x1], #64",
    "st1 {{v12.16b, v13.16b, v14.16b, v15.16b}}, [x1], #64",
    "st1 {{v16.16b, v17.16b, v18.16b, v19.16b}}, [x1], #64",
    "st1 {{v20.16b, v21.16b, v22.16b, v23.16b}}, [x1], #64",
    "st1 {{v24.16b, v25.16b, v26.16b, v27.16b}}, [x1], #64",
    "st1 {{v28.16b, v29.16b, v30.16b, v31.16b}}, [x1], #64",
    "str x2, [x1]",
    "ldp d8, d9, [sp, #96]",
    "ldp d10, d11, [sp, #112]",
    "ldp d12, d13, [sp, #128]",
    "ldp d14, d15, [sp, #144]",
    "ldp x19, x20, [sp, #16]",
    "ldp x21, x22, [sp, #32]",
    "ldp x23, x24, [sp, #48]",
    "ldp x25, x26, [sp, #64]",
    "ldp x27, x28, [sp, #80]",
    "ldp x29, x30, [sp], #192",
    "ret",
    place!("aratu_step_end"),
);
