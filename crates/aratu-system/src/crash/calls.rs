//! The calls that led to a panic, as Android writes them and `aratu symbolicate` reads them. An app that ships has the
//! addresses of its functions, and not their names.
#![expect(
    unsafe_code,
    reason = "the unwinder and the loader of the system are in C"
)]

use std::ffi::{CStr, c_char, c_int, c_void};
use std::fmt::Write;
use std::{ptr, slice};

#[cfg(feature = "updates")]
use aratu_updates::{Called, Running};

const MOST: usize = 64;
const GO_ON: c_int = 0;
const STOP: c_int = 4;

#[repr(C)]
struct Frame([u8; 0]);

#[repr(C)]
struct Found {
    path: *const c_char,
    start: *const u8,
    name: *const c_char,
    address: *const c_void,
}

unsafe extern "C" {
    fn _Unwind_Backtrace(
        step: extern "C" fn(*mut Frame, *mut c_void) -> c_int,
        addresses: *mut c_void,
    ) -> c_int;
    fn _Unwind_GetIP(frame: *mut Frame) -> usize;
    fn dladdr(address: *const c_void, found: *mut Found) -> c_int;
}

struct Image {
    start: *const u8,
    name: String,
}

struct Own {
    image: Image,
    build: Option<&'static [u8]>,
}

struct Place {
    offset: usize,
    image: String,
    build: Option<&'static [u8]>,
}

pub(super) fn calls() -> String {
    let mut calls = String::new();
    let Some(own) = Own::of_this_code() else {
        return calls;
    };
    let places = with_an_update(&own).unwrap_or_else(|| told_by_the_unwinder(&own));
    for (number, place) in places.into_iter().enumerate() {
        let Some(Place {
            offset,
            image,
            build,
        }) = place
        else {
            continue;
        };
        let _ = write!(calls, "#{number:02} pc {offset:016x}  {image}");
        if let Some(build) = build {
            calls.push_str(" (BuildId: ");
            for byte in build {
                let _ = write!(calls, "{byte:02x}");
            }
            calls.push(')');
        }
        calls.push('\n');
    }
    calls
}

impl Own {
    fn of_this_code() -> Option<Self> {
        let image = image_with(calls as *const () as usize)?;
        let build = build_of(image.start);
        Some(Self { image, build })
    }

    fn place_of(&self, address: usize) -> Option<Place> {
        let image = image_with(address)?;
        Some(Place {
            offset: address - image.start.addr(),
            build: self.build.filter(|_| image.start == self.image.start),
            image: image.name,
        })
    }
}

fn told_by_the_unwinder(own: &Own) -> Vec<Option<Place>> {
    let mut addresses: Vec<usize> = Vec::with_capacity(MOST);
    // SAFETY: `note` gets the vector, which nothing else uses meanwhile.
    unsafe { _Unwind_Backtrace(note, (&raw mut addresses).cast()) };
    let calls = addresses.into_iter().map(place_of_call);
    calls.map(|address| own.place_of(address)).collect()
}

// The unwinder knows nothing of functions that came as data. Theirs are told as in the build that they are from.
#[cfg(feature = "updates")]
fn with_an_update(own: &Own) -> Option<Vec<Option<Place>>> {
    let update = Running::of_this_process()?;
    let place = |call| match call {
        Called::Address(returns_to) => own.place_of(place_of_call(returns_to as usize)),
        Called::New(place) => Some(Place {
            offset: place as usize,
            image: own.image.name.clone(),
            build: Some(update.build),
        }),
    };
    Some(update.calls(MOST).into_iter().map(place).collect())
}

#[cfg(not(feature = "updates"))]
fn with_an_update(_: &Own) -> Option<Vec<Option<Place>>> {
    None
}

// It returns to the instruction after it, which can be of another line.
fn place_of_call(returns_to: usize) -> usize {
    returns_to - 1
}

extern "C" fn note(frame: *mut Frame, addresses: *mut c_void) -> c_int {
    // SAFETY: the unwinder calls this with a frame of now, and with the vector of `calls`.
    let (addresses, address) =
        unsafe { (&mut *addresses.cast::<Vec<usize>>(), _Unwind_GetIP(frame)) };
    if addresses.len() == MOST || address == 0 {
        return STOP;
    }
    addresses.push(address);
    GO_ON
}

fn image_with(address: usize) -> Option<Image> {
    let mut found = Found {
        path: ptr::null(),
        start: ptr::null(),
        name: ptr::null(),
        address: ptr::null(),
    };
    let address = ptr::without_provenance(address);
    // SAFETY: any address may be asked for, and the answer has a place.
    let is_found = unsafe { dladdr(address, &raw mut found) } != 0;
    if !is_found || found.path.is_null() {
        return None;
    }
    // SAFETY: the path is a C string of the loader, which keeps it while the image is loaded.
    let path = unsafe { CStr::from_ptr(found.path) }.to_string_lossy();
    let name = path.rsplit(['/', '!']).next().unwrap_or_default();
    Some(Image {
        start: found.start,
        name: name.to_owned(),
    })
}

struct Header(*const u8);

impl Header {
    fn read<T: Copy>(&self, at: usize) -> T {
        // SAFETY: the loader has read the same parts of the header of an image, which stays as it is.
        unsafe { self.0.add(at).cast::<T>().read_unaligned() }
    }

    fn bytes(&self, at: usize, length: usize) -> &'static [u8] {
        // SAFETY: as in `read`, and the image of this code is never unloaded.
        unsafe { slice::from_raw_parts(self.0.add(at), length) }
    }
}

#[cfg(target_vendor = "apple")]
fn build_of(image: *const u8) -> Option<&'static [u8]> {
    const COUNT_OF_COMMANDS: usize = 16;
    const FIRST_COMMAND: usize = 32;
    const UUID: u32 = 0x1b;
    let header = Header(image);
    let mut at = FIRST_COMMAND;
    for _ in 0..header.read::<u32>(COUNT_OF_COMMANDS) {
        if header.read::<u32>(at) == UUID {
            return Some(header.bytes(at + 8, 16));
        }
        at += header.read::<u32>(at + 4) as usize;
    }
    None
}

#[cfg(target_os = "android")]
fn build_of(image: *const u8) -> Option<&'static [u8]> {
    const NOTES: u32 = 4;
    const BUILD_ID: u32 = 3;
    let header = Header(image);
    let first = header.read::<u64>(0x20) as usize;
    let size = usize::from(header.read::<u16>(0x36));
    let count = usize::from(header.read::<u16>(0x38));
    let parts = (0..count).map(|number| first + number * size);
    for part in parts.filter(|part| header.read::<u32>(*part) == NOTES) {
        let mut at = header.read::<u64>(part + 0x10) as usize;
        let end = at + header.read::<u64>(part + 0x28) as usize;
        while at + 12 <= end {
            let name = header.read::<u32>(at) as usize;
            let length = header.read::<u32>(at + 4) as usize;
            let content = at + 12 + name.next_multiple_of(4);
            if header.read::<u32>(at + 8) == BUILD_ID {
                return Some(header.bytes(content, length));
            }
            at = content + length.next_multiple_of(4);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[inline(never)]
    fn harbor() -> String {
        let told = calls();
        std::hint::black_box(told)
    }

    #[test]
    fn the_calls_are_told_by_the_build_that_they_are_in() {
        let told = harbor();
        let test = std::env::current_exe().expect("this test");
        let test = test.file_name().expect("its name").to_string_lossy();
        let own: Vec<&str> = told.lines().filter(|line| line.contains(&*test)).collect();
        assert!(own.len() > 3, "{told}");
        for (number, line) in told.lines().enumerate() {
            assert!(
                line.starts_with(&format!("#{number:02} pc 00000000")),
                "{line}"
            );
        }
        let (_, build) = own[0].split_once(" (BuildId: ").expect("a build");
        assert_eq!(build.len(), 33, "16 bytes and a bracket: {build}");
        assert!(own.iter().all(|line| line.ends_with(build)), "{told}");
    }
}
