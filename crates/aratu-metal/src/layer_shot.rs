use std::ptr::NonNull;

use aratu_scene::Rgba;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_core_foundation::{CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColorSpace, kCGColorSpaceSRGB};
use objc2_foundation::{NSDictionary, NSString};
use objc2_metal::{
    MTLCommandBuffer, MTLCommandQueue, MTLDevice, MTLOrigin, MTLPixelFormat, MTLRegion, MTLSize,
    MTLStorageMode, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::{
    CACurrentMediaTime, CALayer, CARenderer, CATransaction, CATransform3D, kCARendererColorSpace,
    kCARendererMetalCommandQueue,
};

use crate::gpu::{Error, Gpu};
use crate::layers::LayerTree;

/// Desenha uma `LayerTree` fora da tela com o compositor do sistema, para testes e capturas.
///
/// O palco tem a geometria invertida, como a view de uma janela, e a imagem sai de baixo
/// para cima; `shoot` a devolve de cima para baixo.
pub struct LayerOffscreen {
    gpu: Gpu,
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    renderer: Retained<CARenderer>,
    stage: Retained<CALayer>,
    width: u32,
    height: u32,
}

impl LayerOffscreen {
    pub fn new(tree: &LayerTree, width: u32, height: u32, scale: f32) -> Result<Self, Error> {
        let gpu = Gpu::new()?;
        // SAFETY: the format is a plain 8-bit color format and the size is a valid 2D extent.
        let descriptor = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                MTLPixelFormat::BGRA8Unorm,
                width as usize,
                height as usize,
                false,
            )
        };
        descriptor.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
        descriptor.setStorageMode(MTLStorageMode::Shared);
        let texture = gpu
            .device
            .newTextureWithDescriptor(&descriptor)
            .ok_or(Error::Allocation("an offscreen texture"))?;

        // SAFETY: CoreGraphics exports the name as an immutable string constant.
        let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
            .ok_or(Error::Allocation("a color space"))?;
        let space: &CFType = &space;
        let queue: &AnyObject = gpu.queue.as_ref();
        // SAFETY: QuartzCore exports both keys as immutable string constants.
        let keys: [&NSString; 2] = unsafe { [kCARendererColorSpace, kCARendererMetalCommandQueue] };
        let options = NSDictionary::from_slices(&keys, &[space.as_ref(), queue]);
        // SAFETY: the options hold a color space and a command queue under the keys that
        // take them, and `self.texture` keeps the texture alive for as long as the renderer.
        let renderer = unsafe {
            CARenderer::rendererWithMTLTexture_options(
                &texture,
                Some(Retained::cast_unchecked::<NSDictionary>(options).as_ref()),
            )
        };

        let bounds = CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize {
                width: f64::from(width),
                height: f64::from(height),
            },
        };
        let points = f64::from(scale);
        let stage = CALayer::new();
        stage.setAnchorPoint(bounds.origin);
        stage.setBounds(bounds);
        stage.setGeometryFlipped(true);
        stage.setSublayerTransform(CATransform3D::new_scale(points, points, 1.0));
        tree.root().setBounds(CGRect {
            origin: bounds.origin,
            size: CGSize {
                width: bounds.size.width / points,
                height: bounds.size.height / points,
            },
        });
        stage.addSublayer(tree.root());
        renderer.setLayer(Some(&stage));
        renderer.setBounds(bounds);

        Ok(Self {
            gpu,
            texture,
            renderer,
            stage,
            width,
            height,
        })
    }

    /// As linhas RGBA, de cima para baixo, da árvore como está agora.
    pub fn shoot(&self, tree: &mut LayerTree, clear: Rgba) -> Vec<u8> {
        autoreleasepool(|_| {
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            tree.set_background(clear);
            CATransaction::commit();
            CATransaction::flush();

            // SAFETY: a null timestamp is allowed; the frame is ended below.
            unsafe {
                self.renderer
                    .beginFrameAtTime_timeStamp(CACurrentMediaTime(), std::ptr::null_mut());
            }
            self.renderer.addUpdateRect(self.stage.bounds());
            self.renderer.render();
            self.renderer.endFrame();
            if let Some(fence) = self.gpu.queue.commandBuffer() {
                fence.commit();
                fence.waitUntilCompleted();
            }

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
            // SAFETY: `pixels` holds exactly `row_bytes * height` bytes, the region is the
            // whole texture, and the renderer's commands ran before the fence completed.
            unsafe {
                self.texture.getBytes_bytesPerRow_fromRegion_mipmapLevel(
                    destination.cast(),
                    row_bytes,
                    region,
                    0,
                );
            }
            let mut upright = Vec::with_capacity(pixels.len());
            for row in pixels.chunks_exact(row_bytes).rev() {
                for texel in row.chunks_exact(4) {
                    upright.extend_from_slice(&[texel[2], texel[1], texel[0], texel[3]]);
                }
            }
            upright
        })
    }
}
