//! Memory that the processor writes and the compositor shows without a copy.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ndk_sys::{
    AHardwareBuffer, AHardwareBuffer_Desc, AHardwareBuffer_Format as Format,
    AHardwareBuffer_UsageFlags as Usage,
};

// Without the reading, memory may come that is very slow to blend into.
const READ_BY_PROCESSOR: u64 = Usage::AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN.0;
const WRITTEN_BY_PROCESSOR: u64 = Usage::AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN.0;
const BY_COMPOSITOR: u64 = Usage::AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE.0
    | Usage::AHARDWAREBUFFER_USAGE_COMPOSER_OVERLAY.0;
const NO_FENCE: i32 = -1;

/// RGBA pixels with premultiplied alpha, red in the lowest byte, that surfaces can show.
pub struct SharedBuffer(pub(crate) Arc<Memory>);

pub(crate) struct Memory {
    raw: NonNull<AHardwareBuffer>,
    size: [u32; 2],
    stride: u32,
    surfaces: AtomicU32,
    written: Mutex<Option<OwnedFd>>,
    released: Mutex<Option<OwnedFd>>,
}

// SAFETY: the functions of `AHardwareBuffer` may be called from any thread. Its pixels are only
// reached through `SharedBuffer::lock`, which borrows the only owner of them.
unsafe impl Send for Memory {}
// SAFETY: as above.
unsafe impl Sync for Memory {}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: `allocate` gave this reference to `Memory`.
        unsafe { ndk_sys::AHardwareBuffer_release(self.raw.as_ptr()) };
    }
}

fn checked(status: i32) -> io::Result<()> {
    match status {
        0 => Ok(()),
        status => Err(io::Error::from_raw_os_error(-status)),
    }
}

fn held(fence: &Mutex<Option<OwnedFd>>) -> MutexGuard<'_, Option<OwnedFd>> {
    fence.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Memory {
    pub(crate) fn raw(&self) -> NonNull<AHardwareBuffer> {
        self.raw
    }

    pub(crate) fn take_written(&self) -> i32 {
        held(&self.written)
            .take()
            .map_or(NO_FENCE, IntoRawFd::into_raw_fd)
    }

    pub(crate) fn shown(&self) {
        self.surfaces.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn released(&self, fence: Option<OwnedFd>) {
        if fence.is_some() {
            *held(&self.released) = fence;
        }
        self.surfaces.fetch_sub(1, Ordering::AcqRel);
    }
}

impl SharedBuffer {
    pub fn allocate([width, height]: [u32; 2]) -> io::Result<Self> {
        let wanted = AHardwareBuffer_Desc {
            width,
            height,
            layers: 1,
            format: Format::AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM.0,
            usage: READ_BY_PROCESSOR | WRITTEN_BY_PROCESSOR | BY_COMPOSITOR,
            stride: 0,
            rfu0: 0,
            rfu1: 0,
        };
        let (mut raw, mut made) = (std::ptr::null_mut(), wanted);
        // SAFETY: both pointers are valid for the call.
        checked(unsafe { ndk_sys::AHardwareBuffer_allocate(&raw const wanted, &raw mut raw) })?;
        let raw = NonNull::new(raw).ok_or(io::ErrorKind::OutOfMemory)?;
        // SAFETY: the buffer was just allocated, and `made` is valid for writes.
        unsafe { ndk_sys::AHardwareBuffer_describe(raw.as_ptr(), &raw mut made) };
        Ok(Self(Arc::new(Memory {
            raw,
            size: [width, height],
            stride: made.stride,
            surfaces: AtomicU32::new(0),
            written: Mutex::new(None),
            released: Mutex::new(None),
        })))
    }

    pub fn size(&self) -> [u32; 2] {
        self.0.size
    }

    /// Returns whether no surface shows it anymore. The compositor may still read its last frame,
    /// which `lock` waits for.
    pub fn is_free(&self) -> bool {
        self.0.surfaces.load(Ordering::Acquire) == 0
    }

    /// Returns its pixels once the compositor read them for the last time. They are as they were
    /// left, for nobody else writes them.
    pub fn lock(&mut self) -> io::Result<LockedPixels<'_>> {
        let memory = &self.0;
        let fence = held(&memory.released).take();
        let mut first = std::ptr::null_mut();
        // SAFETY: the buffer is alive, `first` is valid for writes, and the call takes the fence.
        checked(unsafe {
            ndk_sys::AHardwareBuffer_lock(
                memory.raw.as_ptr(),
                WRITTEN_BY_PROCESSOR,
                fence.map_or(NO_FENCE, IntoRawFd::into_raw_fd),
                std::ptr::null(),
                &raw mut first,
            )
        })?;
        let first = NonNull::new(first.cast()).ok_or(io::ErrorKind::InvalidData)?;
        Ok(LockedPixels {
            buffer: self,
            first,
        })
    }
}

/// The pixels of a buffer while the processor has them.
pub struct LockedPixels<'a> {
    buffer: &'a mut SharedBuffer,
    first: NonNull<u32>,
}

// SAFETY: it holds the only access to the pixels, which any thread may write.
unsafe impl Send for LockedPixels<'_> {}

impl LockedPixels<'_> {
    pub fn size(&self) -> [u32; 2] {
        self.buffer.0.size
    }

    /// Returns the pixels from the start of a row to the start of the next.
    pub fn stride(&self) -> usize {
        self.buffer.0.stride as usize
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        let [_, height] = self.size();
        let length = self.stride() * height as usize;
        // SAFETY: `lock` mapped this many pixels for writing, until `drop` unlocks them.
        unsafe { std::slice::from_raw_parts_mut(self.first.as_ptr(), length) }
    }
}

impl Drop for LockedPixels<'_> {
    fn drop(&mut self) {
        let memory = &self.buffer.0;
        let mut fence = NO_FENCE;
        // SAFETY: `lock` locked the buffer, and `fence` is valid for writes.
        unsafe { ndk_sys::AHardwareBuffer_unlock(memory.raw.as_ptr(), &raw mut fence) };
        // SAFETY: the call gave this descriptor to its caller, unless it is -1.
        let fence = (fence != NO_FENCE).then(|| unsafe { OwnedFd::from_raw_fd(fence) });
        *held(&memory.written) = fence.filter(|fence| fence.as_raw_fd() >= 0);
    }
}
