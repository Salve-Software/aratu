use std::ptr::NonNull;

use aratu_scene::Rgba;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLCommandBuffer, MTLCommandQueue, MTLDevice, MTLOrigin, MTLPixelFormat, MTLRegion, MTLSize,
    MTLStorageMode, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};

use crate::gpu::{Error, Gpu};
use crate::quads::QuadRenderer;

/// Textura para desenhar fora da tela e ler de volta, em testes e capturas.
pub struct Offscreen {
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    width: u32,
    height: u32,
}

impl Offscreen {
    pub const FORMAT: MTLPixelFormat = MTLPixelFormat::RGBA8Unorm;

    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Result<Self, Error> {
        // SAFETY: the format is a plain 8-bit color format and the size is a valid 2D extent.
        let descriptor = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                Self::FORMAT,
                width as usize,
                height as usize,
                false,
            )
        };
        descriptor.setUsage(MTLTextureUsage::RenderTarget);
        descriptor.setStorageMode(MTLStorageMode::Shared);
        let texture = gpu
            .device
            .newTextureWithDescriptor(&descriptor)
            .ok_or(Error::Allocation("an offscreen texture"))?;
        Ok(Self {
            texture,
            width,
            height,
        })
    }

    /// Desenha a cena já sincronizada e devolve as linhas RGBA, de cima para baixo, e os draw calls.
    pub fn shoot(&self, gpu: &Gpu, quads: &QuadRenderer, clear: Rgba) -> (Vec<u8>, u32) {
        autoreleasepool(|_| {
            let Some(commands) = gpu.queue.commandBuffer() else {
                return (Vec::new(), 0);
            };
            let draw_calls = quads.encode(&commands, &self.texture, clear);
            commands.commit();
            commands.waitUntilCompleted();

            let row_bytes = self.width as usize * 4;
            let mut pixels = vec![0u8; row_bytes * self.height as usize];
            let region = MTLRegion {
                origin: MTLOrigin { x: 0, y: 0, z: 0 },
                size: MTLSize {
                    width: self.width as usize,
                    height: self.height as usize,
                    depth: 1,
                },
            };
            let destination: NonNull<u8> = NonNull::from(pixels.as_mut_slice()).cast();
            // SAFETY: `pixels` holds exactly `row_bytes * height` bytes, the region is the whole
            // texture, and the GPU finished writing it before `waitUntilCompleted` returned.
            unsafe {
                self.texture.getBytes_bytesPerRow_fromRegion_mipmapLevel(
                    destination.cast(),
                    row_bytes,
                    region,
                    0,
                );
            }
            (pixels, draw_calls)
        })
    }
}
