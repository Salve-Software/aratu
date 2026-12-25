use std::collections::VecDeque;
use std::ptr::NonNull;

use aratu_render::{
    Arcs, Blend, LayerConstants, SceneRenderer, Shader, SyncStats, TexelFormat, Viewport,
    quad_indices,
};
use aratu_scene::{Image, Rgba, Scene, TexelRegion};
use objc2::Message;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLBlitCommandEncoder, MTLBuffer, MTLClearColor, MTLCommandBuffer,
    MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLIndexType, MTLLibrary, MTLLoadAction,
    MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion, MTLRenderCommandEncoder,
    MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLScissorRect,
    MTLSize, MTLStorageMode, MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};

use crate::columns::Columns;
use crate::gpu::{Buffer, Commands, Error, Gpu, is_done, shared_buffer, write};
use crate::shared_image::surface_of;

type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;
type Encoder = ProtocolObject<dyn MTLRenderCommandEncoder>;

const RECTS: usize = 0;
const STYLES: usize = 1;
const LAYER: usize = 2;

#[cfg(aratu_metallib)]
fn compiled_library(gpu: &Gpu) -> Option<Retained<ProtocolObject<dyn MTLLibrary>>> {
    static COMPILED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shaders.metallib"));
    let data = dispatch2::DispatchData::from_static_bytes(COMPILED);
    gpu.device.newLibraryWithData_error(&data).ok()
}

fn shader_library(gpu: &Gpu) -> Result<Retained<ProtocolObject<dyn MTLLibrary>>, Error> {
    #[cfg(aratu_metallib)]
    if let Some(library) = compiled_library(gpu) {
        return Ok(library);
    }
    let source = include_str!(concat!(env!("OUT_DIR"), "/shaders.metal"));
    gpu.device
        .newLibraryWithSource_options_error(&NSString::from_str(source), None)
        .map_err(|error| Error::Shader(error.localizedDescription().to_string()))
}

pub(crate) struct Pipelines {
    made: [Pipeline; Shader::ALL.len()],
    format: MTLPixelFormat,
}

impl Pipelines {
    pub(crate) fn new(gpu: &Gpu, format: MTLPixelFormat) -> Result<Self, Error> {
        let library = shader_library(gpu)?;
        let pipeline = |shader: Shader| -> Result<Pipeline, Error> {
            let function = |name: &str| {
                library
                    .newFunctionWithName(&NSString::from_str(name))
                    .ok_or_else(|| Error::Shader(format!("missing function {name}")))
            };
            let [vertex, fragment] = shader.entry_points().map(function);
            let descriptor = MTLRenderPipelineDescriptor::new();
            descriptor.setVertexFunction(Some(&*vertex?));
            descriptor.setFragmentFunction(Some(&*fragment?));
            // SAFETY: index 0 is within the fixed-size attachment array of the descriptor.
            let attachment = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
            attachment.setPixelFormat(format);
            attachment.setBlendingEnabled(true);
            let (own, below) = match shader.blend() {
                Blend::Over => (MTLBlendFactor::One, MTLBlendFactor::OneMinusSourceAlpha),
                Blend::Erase => (MTLBlendFactor::Zero, MTLBlendFactor::OneMinusSourceAlpha),
                Blend::Keep => (MTLBlendFactor::Zero, MTLBlendFactor::SourceAlpha),
            };
            attachment.setSourceRGBBlendFactor(own);
            attachment.setSourceAlphaBlendFactor(own);
            attachment.setDestinationRGBBlendFactor(below);
            attachment.setDestinationAlphaBlendFactor(below);
            gpu.device
                .newRenderPipelineStateWithDescriptor_error(&descriptor)
                .map_err(|error| Error::Pipeline(error.localizedDescription().to_string()))
        };
        let mut made = Vec::with_capacity(Shader::ALL.len());
        for shader in Shader::ALL {
            made.push(pipeline(shader)?);
        }
        let made = made.try_into().ok();
        Ok(Self {
            made: made.expect("a pipeline for each shader"),
            format,
        })
    }

    // The first pass of a process takes the GPU over 10 ms.
    pub(crate) fn warm_up(&self, gpu: &Gpu) -> Result<(), Error> {
        autoreleasepool(|_| {
            let usage = MTLTextureUsage::RenderTarget;
            let target = texture(&gpu.device, self.format, [16, 16], usage)?;
            let commands = gpu.queue.commandBuffer();
            let commands = commands.ok_or(Error::Allocation("commands"))?;
            let pass = clearing_pass(&target, Rgba::TRANSPARENT);
            if let Some(encoder) = commands.renderCommandEncoderWithDescriptor(&pass) {
                let nothing = [0_u8; size_of::<LayerConstants>()];
                for index in [RECTS, STYLES, LAYER] {
                    let (bytes, length) = (NonNull::from(&nothing).cast(), nothing.len());
                    // SAFETY: the bytes are read before the call returns.
                    unsafe { encoder.setVertexBytes_length_atIndex(bytes, length, index) };
                }
                for pipeline in &self.made[..Shader::Picture as usize] {
                    encoder.setRenderPipelineState(pipeline);
                    // SAFETY: three vertices are of the first slot, which is empty.
                    unsafe {
                        encoder.drawPrimitives_vertexStart_vertexCount(
                            MTLPrimitiveType::Triangle,
                            0,
                            3,
                        );
                    }
                }
                encoder.endEncoding();
            }
            commands.commit();
            commands.waitUntilCompleted();
            Ok(())
        })
    }
}

fn texture_descriptor(format: MTLPixelFormat, size: [u32; 2]) -> Retained<MTLTextureDescriptor> {
    let [width, height] = size.map(|side| side as usize);
    // SAFETY: the formats are plain ones of 8 bits a channel and the size is a valid 2D extent.
    unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            format, width, height, false,
        )
    }
}

fn texture(
    device: &ProtocolObject<dyn MTLDevice>,
    format: MTLPixelFormat,
    size: [u32; 2],
    usage: MTLTextureUsage,
) -> Result<Retained<ProtocolObject<dyn MTLTexture>>, Error> {
    let descriptor = texture_descriptor(format, size);
    descriptor.setUsage(usage);
    descriptor.setStorageMode(MTLStorageMode::Shared);
    let texture = device.newTextureWithDescriptor(&descriptor);
    texture.ok_or(Error::Allocation("a texture"))
}

fn clearing_pass(
    target: &ProtocolObject<dyn MTLTexture>,
    color: Rgba,
) -> Retained<MTLRenderPassDescriptor> {
    let pass = MTLRenderPassDescriptor::new();
    // SAFETY: index 0 is within the fixed-size attachment array of a pass descriptor.
    let attachment = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
    attachment.setTexture(Some(target));
    attachment.setLoadAction(MTLLoadAction::Clear);
    attachment.setStoreAction(MTLStoreAction::Store);
    attachment.setClearColor(clear_color(color));
    pass
}

#[derive(Default)]
struct FramesInFlight {
    commands: VecDeque<Commands>,
    completed: u64,
}

impl FramesInFlight {
    fn next_frame(&self) -> u64 {
        self.completed + self.commands.len() as u64 + 1
    }

    fn update(&mut self) {
        while self.commands.pop_front_if(|frame| is_done(frame)).is_some() {
            self.completed += 1;
        }
    }

    fn wait(&mut self) {
        for commands in self.commands.drain(..) {
            commands.waitUntilCompleted();
            self.completed += 1;
        }
    }
}

pub(crate) struct Texture {
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    bytes_per_texel: usize,
    #[expect(
        dead_code,
        reason = "the surface of an image that lives is not written"
    )]
    image: Option<Image>,
}

struct TexelCopy {
    from: Buffer,
    into: Retained<ProtocolObject<dyn MTLTexture>>,
    region: MTLRegion,
    bytes_per_row: usize,
}

fn copy_texels(copies: &[TexelCopy], commands: &Commands) {
    let Some(encoder) = commands.blitCommandEncoder() else {
        return;
    };
    for copy in copies {
        let MTLRegion { origin, size } = copy.region;
        // SAFETY: the buffer has all the rows of the region, which is in the texture. The commands
        // keep both.
        unsafe {
            encoder.copyFromBuffer_sourceOffset_sourceBytesPerRow_sourceBytesPerImage_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                &copy.from,
                0,
                copy.bytes_per_row,
                copy.bytes_per_row * size.height,
                size,
                &copy.into,
                0,
                0,
                origin,
            );
        }
    }
    encoder.endEncoding();
}

fn metal_region(region: TexelRegion) -> MTLRegion {
    let [x, y, width, height] =
        [region.x, region.y, region.width, region.height].map(|side| side as usize);
    MTLRegion {
        origin: MTLOrigin { x, y, z: 0 },
        size: MTLSize {
            width,
            height,
            depth: 1,
        },
    }
}

pub(crate) struct MetalGpu {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    pipelines: Pipelines,
    index_buffer: Buffer,
    frames: FramesInFlight,
    copies: Vec<TexelCopy>,
}

impl MetalGpu {
    fn new(gpu: &Gpu, pipelines: Pipelines) -> Result<Self, Error> {
        let indices: Vec<u16> = quad_indices().collect();
        let indices: &[u8] = bytemuck::cast_slice(&indices);
        let index_buffer = gpu.shared_buffer(indices.len())?;
        write(&index_buffer, 0, indices);
        Ok(Self {
            device: gpu.device.clone(),
            pipelines,
            index_buffer,
            frames: FramesInFlight::default(),
            copies: Vec::new(),
        })
    }

    fn encode(
        &mut self,
        Target { commands, .. }: &Target,
        into: &ProtocolObject<dyn MTLTexture>,
        clear: Rgba,
        draw: impl FnOnce(&mut PassEncoder<'_>),
    ) {
        if !self.copies.is_empty() {
            copy_texels(&std::mem::take(&mut self.copies), commands);
        }
        let pass = clearing_pass(into, clear);
        let Some(encoder) = commands.renderCommandEncoderWithDescriptor(&pass) else {
            return;
        };
        draw(&mut PassEncoder {
            encoder: &encoder,
            pipelines: &self.pipelines,
            index_buffer: &self.index_buffer,
            frame: self.frames.next_frame(),
        });
        encoder.endEncoding();
    }
}

pub(crate) struct Target {
    commands: Commands,
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
}

impl aratu_render::Gpu for MetalGpu {
    type Error = Error;
    type Columns = Columns;
    type Texture = Texture;
    type Target = Target;
    type Pass<'a> = PassEncoder<'a>;

    fn next_frame(&self) -> u64 {
        self.frames.next_frame()
    }

    fn is_in_flight(&self, frame: u64) -> bool {
        frame > self.frames.completed
    }

    fn columns(&mut self, bytes: u64) -> Result<Columns, Error> {
        Ok(Columns::new(shared_buffer(&self.device, bytes as usize)?))
    }

    fn write(&mut self, columns: &Columns, at: u64, bytes: &[u8]) {
        columns.write(at as usize, bytes);
    }

    fn stage_write(&mut self, columns: &Columns, at: u64, bytes: &[u8]) -> Result<(), Error> {
        let make = |length: usize| shared_buffer(&self.device, length);
        columns.swap_for_a_free_copy(self.frames.completed, make)?;
        columns.write(at as usize, bytes);
        Ok(())
    }

    fn texture(&mut self, size: [u32; 2], texels: TexelFormat) -> Result<Texture, Error> {
        let (format, each) = match texels {
            TexelFormat::Mask => (MTLPixelFormat::R8Unorm, 1),
            TexelFormat::Color => (MTLPixelFormat::RGBA8Unorm, 4),
        };
        let texture = texture(&self.device, format, size, MTLTextureUsage::ShaderRead)?;
        Ok(Texture {
            texture,
            bytes_per_texel: each,
            image: None,
        })
    }

    fn texture_over(&self, image: &Image) -> Option<Texture> {
        let surface = surface_of(image)?;
        let size = [image.width(), image.height()];
        let descriptor = texture_descriptor(MTLPixelFormat::BGRA8Unorm, size);
        descriptor.setUsage(MTLTextureUsage::ShaderRead);
        let texture =
            (self.device).newTextureWithDescriptor_iosurface_plane(&descriptor, surface, 0);
        Some(Texture {
            texture: texture?,
            bytes_per_texel: 4,
            image: Some(image.clone()),
        })
    }

    fn upload_texels(
        &mut self,
        texture: &mut Texture,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), Error> {
        let part = metal_region(region);
        let row = part.size.width * texture.bytes_per_texel;
        let bytes = row * part.size.height;
        assert!(rows.len() >= bytes, "rows for all of the region");
        // SAFETY: `rows` holds as many rows as the region has, packed, which is what Metal reads.
        unsafe {
            let from = NonNull::from(rows).cast();
            let texture = &texture.texture;
            texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(part, 0, from, row);
        }
        Ok(())
    }

    fn stage_texels(
        &mut self,
        texture: &mut Texture,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), Error> {
        let from = shared_buffer(&self.device, rows.len())?;
        write(&from, 0, rows);
        self.copies.push(TexelCopy {
            from,
            into: texture.texture.clone(),
            region: metal_region(region),
            bytes_per_row: region.width as usize * texture.bytes_per_texel,
        });
        Ok(())
    }

    fn canvas(&mut self, size: [u32; 2]) -> Result<Texture, Error> {
        let descriptor = texture_descriptor(self.pipelines.format, size);
        descriptor.setUsage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
        descriptor.setStorageMode(MTLStorageMode::Private);
        let texture = self.device.newTextureWithDescriptor(&descriptor);
        Ok(Texture {
            texture: texture.ok_or(Error::Allocation("a canvas"))?,
            bytes_per_texel: 4,
            image: None,
        })
    }

    fn draw_apart(
        &mut self,
        target: &Target,
        canvas: &Texture,
        draw: impl FnOnce(&mut PassEncoder<'_>),
    ) -> Result<(), Error> {
        self.encode(target, &canvas.texture, Rgba::TRANSPARENT, draw);
        Ok(())
    }

    fn render_pass(
        &mut self,
        target: &Target,
        clear: Rgba,
        draw: impl FnOnce(&mut PassEncoder<'_>),
    ) -> Result<(), Error> {
        self.encode(target, &target.texture, clear, draw);
        self.frames.commands.push_back(target.commands.clone());
        Ok(())
    }
}

pub(crate) struct PassEncoder<'a> {
    encoder: &'a Encoder,
    pipelines: &'a Pipelines,
    index_buffer: &'a Buffer,
    frame: u64,
}

impl aratu_render::Pass<MetalGpu> for PassEncoder<'_> {
    fn clip(&mut self, area: [u32; 4]) {
        let [x, y, width, height] = area.map(|side| side as usize);
        self.encoder.setScissorRect(MTLScissorRect {
            x,
            y,
            width,
            height,
        });
    }

    fn layer(&mut self, layer: &LayerConstants) {
        let layer = layer.flip_y();
        let (bytes, length) = (NonNull::from(&layer).cast(), size_of::<LayerConstants>());
        // SAFETY: the bytes are read before the call returns, and are what the shaders take there.
        unsafe {
            (self.encoder).setVertexBytes_length_atIndex(bytes, length, LAYER);
            if layer.arcs != Arcs::NONE {
                (self.encoder).setFragmentBytes_length_atIndex(bytes, length, LAYER);
            }
        }
    }

    fn shader(&mut self, shader: Shader) {
        (self.encoder).setRenderPipelineState(&self.pipelines.made[shader as usize]);
    }

    fn columns(&mut self, columns: &Columns) {
        let columns = columns.drawn_by(self.frame);
        let styles = columns.length() / 2;
        // SAFETY: the encoder retains the buffer, and its halves are the two columns.
        unsafe {
            (self.encoder).setVertexBuffer_offset_atIndex(Some(&columns), 0, RECTS);
            (self.encoder).setVertexBuffer_offset_atIndex(Some(&columns), styles, STYLES);
        }
    }

    fn texture(&mut self, texture: &Texture) {
        let texture = Some(&*texture.texture);
        // SAFETY: the encoder retains the texture until the GPU is done with the commands.
        unsafe {
            (self.encoder).setVertexTexture_atIndex(texture, 0);
            (self.encoder).setFragmentTexture_atIndex(texture, 0);
        }
    }

    fn draw(&mut self, vertex: i32, corners: u32, ahead: u32) {
        // SAFETY: the corners are inside the index buffer, and their slots inside the bound
        // columns.
        unsafe {
            (self.encoder)
                .drawIndexedPrimitives_indexCount_indexType_indexBuffer_indexBufferOffset_instanceCount_baseVertex_baseInstance(
                    MTLPrimitiveType::Triangle,
                    corners as usize,
                    MTLIndexType::UInt16,
                    self.index_buffer,
                    0,
                    1,
                    vertex as isize,
                    ahead as usize,
                );
        }
    }
}

/// Draws a scene from persistent buffers.
pub struct QuadRenderer(SceneRenderer<MetalGpu>);

impl QuadRenderer {
    pub fn new(gpu: &Gpu, format: MTLPixelFormat) -> Result<Self, Error> {
        Self::with_pipelines(gpu, Pipelines::new(gpu, format)?)
    }

    pub(crate) fn with_pipelines(gpu: &Gpu, pipelines: Pipelines) -> Result<Self, Error> {
        Ok(Self(SceneRenderer::new(MetalGpu::new(gpu, pipelines)?)))
    }

    /// Frees the GPU memory of the scene; the next `sync` uploads everything again.
    pub fn release(&mut self) {
        self.0.gpu_mut().frames.wait();
        self.0.release();
    }

    /// Returns the bytes of buffers and textures held.
    pub fn held_bytes(&self) -> u64 {
        self.0.renderer().held_bytes()
    }

    /// Uploads what changed in the scene and marks it clean.
    pub fn sync(&mut self, scene: &mut Scene, viewport: Viewport) -> SyncStats {
        self.0.sync(scene, viewport)
    }

    /// Shows or hides the hole for a native view, from the next frame on.
    pub fn set_hole(&mut self, view: u32, open: bool) {
        self.0.set_hole(view, open);
    }

    /// Encodes the scene into `commands`, which must be committed before the next frame, and
    /// returns the number of draw calls.
    pub fn encode(
        &mut self,
        commands: &ProtocolObject<dyn MTLCommandBuffer>,
        target: &ProtocolObject<dyn MTLTexture>,
        clear: Rgba,
    ) -> u32 {
        self.0.gpu_mut().frames.update();
        let target = Target {
            commands: commands.retain(),
            texture: target.retain(),
        };
        let drawn = self.0.draw(&target, clear);
        drawn.expect("Metal ran out of memory for the scene")
    }
}

fn clear_color(color: Rgba) -> MTLClearColor {
    let [red, green, blue, alpha] = color.0.map(|channel| f64::from(channel) / 255.0);
    MTLClearColor {
        red: red * alpha,
        green: green * alpha,
        blue: blue * alpha,
        alpha,
    }
}

#[cfg(all(test, aratu_metallib))]
mod tests {
    use super::*;

    #[test]
    fn the_library_the_build_compiled_loads_and_has_every_function() {
        let Ok(gpu) = Gpu::new() else {
            return;
        };
        let library =
            compiled_library(&gpu).expect("the library loads on the machine that built it");
        for name in Shader::ALL.iter().flat_map(|shader| shader.entry_points()) {
            let found = library.newFunctionWithName(&NSString::from_str(name));
            assert!(found.is_some(), "{name} is missing");
        }
    }
}

#[cfg(test)]
mod frame_tests {
    use aratu_scene::{Atlas, GlyphStyle, Image, ImageStyle, QuadStyle, Rect};
    use objc2_metal::{MTLCommandQueue, MTLSharedEvent};

    use super::*;
    use crate::offscreen::Offscreen;

    const VIEWPORT: Viewport = Viewport {
        width: 32,
        height: 16,
        scale: 1.0,
    };
    const COLORS: [Rgba; 5] = [
        Rgba::rgb(255, 0, 0),
        Rgba::rgb(0, 0, 255),
        Rgba::rgb(0, 255, 0),
        Rgba::rgb(0, 255, 255),
        Rgba::BLACK,
    ];

    #[test]
    fn what_the_gpu_let_go_of_comes_back_with_the_next_sync() {
        let Ok(gpu) = Gpu::new() else {
            return;
        };
        let mut renderer = QuadRenderer::new(&gpu, Offscreen::FORMAT).expect("the pipelines");
        let mut scene = Scene::new();
        scene.atlas = Atlas::new(64, 64);
        let square = Rect::new(0.0, 0.0, 8.0, 8.0);
        let layer = scene.push_layer();
        scene[layer]
            .quads
            .insert(square, QuadStyle::fill(COLORS[0]));
        let image = Image::new(8, 8, COLORS[1].0.repeat(64)).expect("four bytes a texel");
        let picture = ImageStyle::new(scene.images.insert(image).slot(), [0, 0, 8, 8]);
        scene[layer].pictures.insert(square.at(16.0, 0.0), picture);
        let [x, y, w, h] = scene.atlas.allocate(8, 8).expect("room");
        scene.atlas.write([x, y, w, h], &[255; 64]);
        let glyph = GlyphStyle::new(x, y, w, h, COLORS[2]);
        scene[layer].glyphs.insert(square.at(32.0, 0.0), glyph);
        let viewport = Viewport {
            width: 48,
            height: 16,
            scale: 1.0,
        };
        let target = Offscreen::new(&gpu, 48, 16).expect("a texture");
        renderer.sync(&mut scene, viewport);
        let (before, _) = target.screenshot(&gpu, &mut renderer, Rgba::WHITE);
        let held = renderer.held_bytes();

        renderer.release();
        let released = renderer.held_bytes();
        renderer.sync(&mut scene, viewport);
        let (after, _) = target.screenshot(&gpu, &mut renderer, Rgba::WHITE);

        assert!(held > 0 && released == 0, "{held} bytes, then {released}");
        for (x, color) in [4, 20, 36].into_iter().zip(COLORS) {
            assert_eq!(before[(4 * 48 + x) * 4..][..4], color.0, "at {x}");
        }
        assert_eq!(after, before);
    }

    #[test]
    fn a_frame_on_the_gpu_keeps_the_scene_it_was_drawn_from() {
        let Ok(gpu) = Gpu::new() else {
            return;
        };
        let mut renderer = QuadRenderer::new(&gpu, Offscreen::FORMAT).expect("the pipelines");
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let rect = Rect::new(0.0, 0.0, 4.0, 4.0);
        let quad = scene[layer].quads.insert(rect, QuadStyle::default());
        let gate = gpu.device.newSharedEvent().expect("a shared event");
        let mut before: Option<(_, Offscreen)> = None;

        for (step, color) in (0..).zip(COLORS) {
            let across = 4.0 * step as f32;
            scene[layer].quads.set_position(quad, 0.0, across.min(12.0));
            scene[layer].quads.set_style(quad, QuadStyle::fill(color));
            scene[layer].set_offset([across, 0.0]);
            renderer.sync(&mut scene, VIEWPORT);

            if let Some((commands, target)) = before.take() {
                gate.setSignaledValue(step);
                let commands: Retained<ProtocolObject<dyn MTLCommandBuffer>> = commands;
                commands.waitUntilCompleted();
                let pixels = target.read_pixels();
                let (x, y) = (4 * (step as usize - 1) + 1, 4 * (step as usize - 1) + 1);
                let start = (y * 32 + x) * 4;
                let shown = Rgba([0, 1, 2, 3].map(|channel| pixels[start + channel]));
                assert_eq!(shown, COLORS[step as usize - 1], "frame {}", step - 1);
            }

            let target = Offscreen::new(&gpu, 32, 16).expect("a texture");
            let commands = gpu.queue.commandBuffer().expect("a command buffer");
            commands.encodeWaitForEvent_value(ProtocolObject::from_ref(&*gate), step + 1);
            renderer.encode(&commands, &target.texture, Rgba::WHITE);
            commands.commit();
            before = Some((commands, target));
        }
        gate.setSignaledValue(COLORS.len() as u64);
    }
}
