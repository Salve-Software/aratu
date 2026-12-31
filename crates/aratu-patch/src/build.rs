//! Which build a program is of, by the number that its linker gave it.

use std::slice;

struct Header(*const u8);

impl Header {
    unsafe fn read<T: Copy>(&self, at: usize) -> T {
        // SAFETY: whoever asks promises that the header is there, which has all that it tells of itself.
        unsafe { self.0.add(at).cast::<T>().read_unaligned() }
    }

    unsafe fn bytes(&self, at: usize, length: usize) -> &'static [u8] {
        // SAFETY: as in `read`, and a program stays where it is.
        unsafe { slice::from_raw_parts(self.0.add(at), length) }
    }
}

/// Returns the number of the build of a program that begins there in memory.
#[doc(hidden)]
pub unsafe fn build_of(program: *const u8) -> Option<&'static [u8]> {
    // SAFETY: the caller promises that a program is there.
    unsafe { find(&Header(program)) }
}

#[cfg(target_vendor = "apple")]
unsafe fn find(header: &Header) -> Option<&'static [u8]> {
    const COUNT_OF_COMMANDS: usize = 16;
    const FIRST_COMMAND: usize = 32;
    const UUID: u32 = 0x1b;
    // SAFETY: as in `build_of`.
    unsafe {
        let mut at = FIRST_COMMAND;
        for _ in 0..header.read::<u32>(COUNT_OF_COMMANDS) {
            if header.read::<u32>(at) == UUID {
                return Some(header.bytes(at + 8, 16));
            }
            at += header.read::<u32>(at + 4) as usize;
        }
    }
    None
}

#[cfg(not(target_vendor = "apple"))]
unsafe fn find(header: &Header) -> Option<&'static [u8]> {
    const NOTES: u32 = 4;
    const BUILD_ID: u32 = 3;
    // SAFETY: as in `build_of`.
    unsafe {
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
    }
    None
}
