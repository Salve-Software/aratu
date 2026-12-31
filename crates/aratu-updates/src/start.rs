//! Which version of itself an app begins with.

use std::error::Error;
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use aratu_patch::{Loaded, Patch, build_of};

use crate::about::About;
use crate::disk::Disk;
use crate::proof::Proof;

// The app of the store begins and its update goes on, which can have another version of this crate. So all that the
// one tells the other are these numbers, by a name that stays: how it began, and where the program is.
#[unsafe(no_mangle)]
static ARATU_BEGAN: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

const HAS_BEGUN: u64 = 1 << 63;

pub(crate) struct Started {
    pub(crate) about: About,
    pub(crate) build: &'static [u8],
    pub(crate) disk: Disk,
    pub(crate) proof: Option<Proof>,
}

pub(crate) fn started() -> Option<&'static Started> {
    static STARTED: OnceLock<Option<Started>> = OnceLock::new();
    STARTED.get_or_init(Started::of_this_process).as_ref()
}

impl Started {
    pub(crate) fn running(&self) -> Option<u32> {
        self.proof.as_ref().map(Proof::number)
    }

    fn of_this_process() -> Option<Self> {
        let [began, program] = &ARATU_BEGAN;
        if began.load(Ordering::Acquire) & HAS_BEGUN == 0 {
            return None;
        }
        let program = ptr::with_exposed_provenance(program.load(Ordering::Relaxed) as usize);
        let about = About::of_this_app()?;
        // SAFETY: `begin` was told that the program is there.
        let build = unsafe { build_of(program) }?;
        let disk = Disk::of(about.app, build)?;
        Some(Self {
            proof: Proof::of_this_start(&disk, began),
            about,
            build,
            disk,
        })
    }
}

/// Takes in the update that is there for the program that begins at `program`, and that has done nothing yet.
#[doc(hidden)]
pub unsafe fn begin(program: *const u8) -> Option<Loaded> {
    let about = About::of_this_app()?;
    // SAFETY: the caller promises that the program begins there.
    let build = unsafe { build_of(program) }?;
    let disk = Disk::of(about.app, build)?;
    let [began, place] = &ARATU_BEGAN;
    place.store(program.expose_provenance() as u64, Ordering::Relaxed);
    began.fetch_or(HAS_BEGUN, Ordering::Release);
    let proof = Proof::begin(&disk, began)?;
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
    // SAFETY: as above, nothing has run, and only who makes the app can sign a patch.
    match unsafe { patch.load(program) } {
        Ok(loaded) => {
            #[cfg(all(target_os = "android", feature = "entry"))]
            proof.follow_a_process_without_an_app();
            Some(loaded)
        }
        Err(error) => {
            tell(&format!("update {number} is not used: {error}"));
            proof.broke();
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

fn read(about: &About, disk: &Disk, number: u32) -> Result<Patch, Box<dyn Error>> {
    let signed = disk.read_patch(number)?;
    let patch = Patch::from_bytes(about.key.open(&signed)?)?;
    if patch.number != number {
        return Err("it has another number".into());
    }
    Ok(patch)
}
