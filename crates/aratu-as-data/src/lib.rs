//! A library that the system loads before a program, as `DYLD_INSERT_LIBRARIES` or `LD_PRELOAD` say. It enters that
//! program itself, with the functions of a patch instead of its own. `scripts/as_data.py` runs tests this way.
#![expect(
    unsafe_code,
    reason = "it does what a system does as it starts a program"
)]

#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(not(target_vendor = "apple"))]
mod linux;

use std::ffi::{c_char, c_int};
use std::{env, fs};

use aratu_patch::Patch;

#[cfg(target_vendor = "apple")]
use apple::{prepare, program};
#[cfg(not(target_vendor = "apple"))]
use linux::{prepare, program};

const PATCH: &str = "AS_DATA";
const OF_THE_SYSTEM: [&str; 2] = ["DYLD_INSERT_LIBRARIES", "LD_PRELOAD"];

type Texts = *const *const c_char;
type Main = unsafe extern "C" fn(c_int, Texts, Texts) -> c_int;

#[used]
#[cfg_attr(
    target_vendor = "apple",
    unsafe(link_section = "__DATA,__mod_init_func")
)]
#[cfg_attr(not(target_vendor = "apple"), unsafe(link_section = ".init_array"))]
static BEFORE_ALL: extern "C" fn(c_int, Texts, Texts) = begin;

unsafe extern "C" {
    fn exit(code: c_int) -> !;
}

// What the program starts itself is not to run as data.
extern "C" fn begin(count: c_int, arguments: Texts, environment: Texts) {
    let Some(file) = env::var_os(PATCH) else {
        return;
    };
    for name in [PATCH].iter().chain(&OF_THE_SYSTEM) {
        // SAFETY: the program has no threads yet.
        unsafe { env::remove_var(name) };
    }
    let content = fs::read(file).expect("the file of a patch");
    let patch = Patch::from_bytes(&content).expect("a patch");
    let program = program();
    let given = (count, arguments, environment);
    // SAFETY: the patch is of this program, which has not begun, and gets what the system gives it.
    unsafe {
        prepare(program, given);
        let loaded = patch.load(program).expect("a patch of this program");
        let (_, main) = loaded
            .entries()
            .next()
            .expect("where the program is entered");
        let main = std::mem::transmute::<u64, Main>(main);
        exit(main(count, arguments, environment));
    }
}

unsafe fn read<T: Copy>(program: *const u8, at: usize) -> T {
    // SAFETY: whoever asks knows what a program has there.
    unsafe { program.add(at).cast::<T>().read_unaligned() }
}
