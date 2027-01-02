//! Which version of itself an app begins with.

use std::error::Error;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;

use aratu_patch::{Loaded, Patch, build_of};

use crate::about::About;
use crate::began::{NEEDED_A_START, how, note_program, note_update, number_in, program};
use crate::disk::Disk;
use crate::proof::Proof;

pub(crate) struct Started {
    pub(crate) about: About,
    pub(crate) build: &'static [u8],
    pub(crate) disk: Disk,
}

pub(crate) fn started() -> Option<&'static Started> {
    static STARTED: OnceLock<Option<Started>> = OnceLock::new();
    STARTED.get_or_init(Started::of_this_process).as_ref()
}

pub(crate) fn running() -> Option<u32> {
    number_in(how().load(Ordering::Relaxed))
}

impl Started {
    fn of_this_process() -> Option<Self> {
        let program = program()?;
        let about = About::of_this_app()?;
        // SAFETY: `begin` was told that the program is there.
        let build = unsafe { build_of(program) }?;
        let disk = Disk::of(about.app, build)?;
        Some(Self { about, build, disk })
    }
}

/// Takes in the update that is there for the program that begins at `program`, and that has done nothing yet.
#[doc(hidden)]
pub unsafe fn begin(program: *const u8) -> Option<&'static Loaded> {
    let about = About::of_this_app()?;
    // SAFETY: the caller promises that the program begins there.
    let build = unsafe { build_of(program) }?;
    let disk = Disk::of(about.app, build)?;
    note_program(program);
    let proof = Proof::begin(&disk, how())?;
    let number = proof.number();
    let patch = match read(&about, &disk, number) {
        Ok(patch) => patch,
        Err(error) => {
            tell(&format!(
                "update {number} is not here, and is fetched again: {error}"
            ));
            proof.is_not_here();
            return None;
        }
    };
    if patch.needs_a_start {
        how().fetch_or(NEEDED_A_START, Ordering::Relaxed);
    }
    // SAFETY: as above, nothing has run, and only who makes the app can sign a patch.
    match unsafe { patch.load(program) } {
        Ok(loaded) => {
            #[cfg(all(target_os = "android", feature = "entry"))]
            proof.follow_a_process_without_an_app();
            Some(note_update(loaded))
        }
        Err(error) => {
            tell(&format!("update {number} is not used: {error}"));
            proof.is_refused();
            None
        }
    }
}

// So early nothing of what an app prints gets to the log of Android yet.
#[cfg(target_os = "android")]
fn tell(text: &str) {
    use std::ffi::{CString, c_char, c_int};
    const WARNING: c_int = 5;
    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(kind: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    let text = CString::new(text.replace('\0', " ")).unwrap_or_default();
    // SAFETY: both are C strings, which the system copies.
    unsafe { __android_log_write(WARNING, c"RustStdoutStderr".as_ptr(), text.as_ptr()) };
}

#[cfg(not(target_os = "android"))]
fn tell(text: &str) {
    eprintln!("aratu: {text}");
}

pub(crate) fn read(about: &About, disk: &Disk, number: u32) -> Result<Patch, Box<dyn Error>> {
    let signed = disk.read_patch(number)?;
    let patch = Patch::from_bytes(about.key.open(&signed)?)?;
    if patch.number != number {
        return Err("it has another number".into());
    }
    Ok(patch)
}
