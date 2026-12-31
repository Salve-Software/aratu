//! How a process began, as the app of the store tells its update. The two can have another version of this crate each,
//! and share nothing else of it: this has a name that stays, and numbers in an order that does.

use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering};
use std::{mem, ptr, slice};

use aratu_patch::{Called, Loaded};

pub(crate) const RUNS_AN_UPDATE: u64 = 1 << 63;
pub(crate) const NEEDED_A_START: u64 = 1 << 59;
const OF_THE_UPDATE: u64 = 1 << 63;

#[unsafe(no_mangle)]
static ARATU_BEGAN: Began = Began {
    how: AtomicU64::new(0),
    program: AtomicU64::new(0),
    calls: AtomicU64::new(0),
    new_build: [const { AtomicU64::new(0) }; 2],
    _for_later_versions: [const { AtomicU64::new(0) }; 3],
};
static UPDATE: AtomicPtr<Loaded> = AtomicPtr::new(ptr::null_mut());

type Tell = unsafe extern "C" fn(calls: *mut u64, most: usize) -> usize;

#[repr(C)]
struct Began {
    how: AtomicU64,
    program: AtomicU64,
    calls: AtomicU64,
    new_build: [AtomicU64; 2],
    _for_later_versions: [AtomicU64; 3],
}

/// The update that this process runs with, for who tells how it ended.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct Running {
    pub number: u32,
    /// What the linker calls the build that the functions of the update are from.
    pub build: &'static [u8],
    calls: Tell,
}

pub(crate) fn how() -> &'static AtomicU64 {
    &ARATU_BEGAN.how
}

pub(crate) fn number_in(how: u64) -> Option<u32> {
    (how & RUNS_AN_UPDATE != 0).then_some(how as u32)
}

pub(crate) fn program() -> Option<*const u8> {
    let place = ARATU_BEGAN.program.load(Ordering::Acquire) as usize;
    (place != 0).then(|| ptr::with_exposed_provenance(place))
}

pub(crate) fn note_program(program: *const u8) {
    let place = program.expose_provenance() as u64;
    ARATU_BEGAN.program.store(place, Ordering::Release);
}

pub(crate) fn update() -> Option<&'static Loaded> {
    // SAFETY: it is null, or `note_update` put it there for good.
    unsafe { UPDATE.load(Ordering::Acquire).as_ref() }
}

// The one before it stays, as threads can still be in its functions.
pub(crate) fn note_update(update: Loaded) -> &'static Loaded {
    let update = Box::leak(Box::new(update));
    UPDATE.store(update, Ordering::Release);
    let (build, tell) = (update.new_build(), tell_calls as Tell as *const ());
    let [place, size] = &ARATU_BEGAN.new_build;
    place.store(build.as_ptr().expose_provenance() as u64, Ordering::Relaxed);
    size.store(build.len() as u64, Ordering::Relaxed);
    let tell = tell.expose_provenance() as u64;
    ARATU_BEGAN.calls.store(tell, Ordering::Release);
    update
}

unsafe extern "C" fn tell_calls(calls: *mut u64, most: usize) -> usize {
    let told = update().map(|update| update.calls(most));
    let told = told.unwrap_or_default();
    for (at, call) in told.iter().enumerate() {
        let number = match call {
            Called::Address(address) => *address,
            Called::New(place) => place | OF_THE_UPDATE,
        };
        // SAFETY: the caller has room for `most` numbers, and there are no more.
        unsafe { calls.add(at).write(number) };
    }
    told.len()
}

impl Running {
    /// Returns `None` for an app as the store gave it out.
    pub fn of_this_process() -> Option<Self> {
        let number = number_in(how().load(Ordering::Relaxed))?;
        let tell = ARATU_BEGAN.calls.load(Ordering::Acquire) as usize;
        let build = ARATU_BEGAN.new_build.each_ref();
        let [place, size] = build.map(|number| number.load(Ordering::Relaxed) as usize);
        // SAFETY: `note_update` wrote them before the address of the function: bytes that stay, and what tells the calls.
        (tell != 0).then(|| unsafe {
            Self {
                number,
                build: slice::from_raw_parts(ptr::with_exposed_provenance(place), size),
                calls: mem::transmute::<*const (), Tell>(ptr::with_exposed_provenance(tell)),
            }
        })
    }

    /// Returns the calls that this thread is in, the last one first, and no more than `most`.
    pub fn calls(&self, most: usize) -> Vec<Called> {
        let mut calls = vec![0; most];
        // SAFETY: there is room for as many.
        let count = unsafe { (self.calls)(calls.as_mut_ptr(), most) };
        calls.truncate(count);
        let called = |call| match call & OF_THE_UPDATE {
            0 => Called::Address(call),
            _ => Called::New(call & !OF_THE_UPDATE),
        };
        calls.into_iter().map(called).collect()
    }
}
