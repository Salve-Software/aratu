use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLBuffer, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandQueue,
    MTLCreateSystemDefaultDevice, MTLDevice, MTLResourceOptions,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("this machine has no Metal device")]
    NoDevice,
    #[error("Metal refused to allocate {0}")]
    Allocation(&'static str),
    #[error("the quad shader does not compile: {0}")]
    Shader(String),
    #[error("the quad pipeline cannot be built: {0}")]
    Pipeline(String),
    #[error("the window has no AppKit or UIKit view")]
    UnsupportedWindow,
    #[error("a window can only be opened from the main thread")]
    NotTheMainThread,
}

pub(crate) type Device = Retained<ProtocolObject<dyn MTLDevice>>;
pub(crate) type CommandQueue = Retained<ProtocolObject<dyn MTLCommandQueue>>;
pub(crate) type Buffer = Retained<ProtocolObject<dyn MTLBuffer>>;
pub(crate) type Commands = Retained<ProtocolObject<dyn MTLCommandBuffer>>;

/// A connection to the GPU; one per process.
pub struct Gpu {
    pub(crate) device: Device,
    pub(crate) queue: CommandQueue,
}

impl Gpu {
    pub fn new() -> Result<Self, Error> {
        let device = MTLCreateSystemDefaultDevice().ok_or(Error::NoDevice)?;
        let queue = device
            .newCommandQueue()
            .ok_or(Error::Allocation("a command queue"))?;
        Ok(Self { device, queue })
    }

    pub(crate) fn shared_buffer(&self, bytes: usize) -> Result<Buffer, Error> {
        shared_buffer(&self.device, bytes)
    }
}

pub(crate) fn is_done(commands: &Commands) -> bool {
    let status = commands.status();
    status == MTLCommandBufferStatus::Completed || status == MTLCommandBufferStatus::Error
}

pub(crate) fn shared_buffer(
    device: &ProtocolObject<dyn MTLDevice>,
    bytes: usize,
) -> Result<Buffer, Error> {
    let options =
        MTLResourceOptions::StorageModeShared | MTLResourceOptions::CPUCacheModeWriteCombined;
    device
        .newBufferWithLength_options(bytes, options)
        .ok_or(Error::Allocation("a buffer"))
}

pub(crate) fn write(buffer: &Buffer, offset: usize, bytes: &[u8]) {
    assert!(
        offset + bytes.len() <= buffer.length(),
        "write past the end of a GPU buffer"
    );
    let contents: NonNull<u8> = buffer.contents().cast();
    // SAFETY: shared storage is `length()` writable bytes, and the range was checked above.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), contents.as_ptr().add(offset), bytes.len());
    }
}
