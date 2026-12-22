use std::collections::VecDeque;
use std::ptr::NonNull;

use aratu_render::{
    LayerConstants, SceneRenderer, Shader, Staging, SyncStats, TexelFormat, Viewport, quad_indices,
};
use aratu_scene::{AtlasRegion, Rgba, Scene};
use objc2::Message;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLBlitCommandEncoder, MTLClearColor, MTLCommandBuffer, MTLCommandBufferStatus,
    MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLIndexType, MTLLibrary, MTLLoadAction,
    MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion, MTLRenderCommandEncoder,
    MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLScissorRect,
    MTLSize, MTLStorageMode, MTLStoreAction, MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};

use crate::gpu::{Buffer, Error, Gpu, shared_buffer, write};

type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;
type Commands = Retained<ProtocolObject<dyn MTLCommandBuffer>>;
type Encoder = ProtocolObject<dyn MTLRenderCommandEncoder>;

/// Where the shaders find both columns and what they take of a layer.
const RECTS: usize = 0;
const STYLES: usize = 1;
const LAYER: usize = 2;

/// The shaders the build compiled; `None` when this system does not take the library.
#[cfg(aratu_metallib)]
fn built_library(gpu: &Gpu) -> Option<Retained<ProtocolObject<dyn MTLLibrary>>> {
    static COMPILED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shaders.metallib"));
    let data = dispatch2::DispatchData::from_static_bytes(COMPILED);
    gpu.device.newLibraryWithData_error(&data).ok()
}

/// The shaders the build compiled, or else compiled now from their source.
fn library(gpu: &Gpu) -> Result<Retained<ProtocolObject<dyn MTLLibrary>>, Error> {
    #[cfg(aratu_metallib)]
    if let Some(library) = built_library(gpu) {
        return Ok(library);
    }
    let source = include_str!(concat!(env!("OUT_DIR"), "/shaders.metal"));
    gpu.device
        .newLibraryWithSource_options_error(&NSString::from_str(source), None)
        .map_err(|error| Error::Shader(error.localizedDescription().to_string()))
}

/// The compiled pipelines, by shader: what takes long to make, and what any thread may make.
pub(crate) struct Pipelines([Pipeline; Shader::ALL.len()]);

impl Pipelines {
    pub(crate) fn new(gpu: &Gpu, format: MTLPixelFormat) -> Result<Self, Error> {
        let library = library(gpu)?;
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
            let own = match shader.erases() {
                true => MTLBlendFactor::Zero,
                false => MTLBlendFactor::One,
            };
            attachment.setSourceRGBBlendFactor(own);
            attachment.setSourceAlphaBlendFactor(own);
            attachment.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            attachment.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            gpu.device
                .newRenderPipelineStateWithDescriptor_error(&descriptor)
                .map_err(|error| Error::Pipeline(error.localizedDescription().to_string()))
        };
        let mut made = Vec::with_capacity(Shader::ALL.len());
        for shader in Shader::ALL {
            made.push(pipeline(shader)?);
        }
        let made = made.try_into().ok();
        Ok(Self(made.expect("a pipeline for each shader")))
    }

    /// Draws nothing with each of them and waits for it. The first pass of a process takes the GPU
    /// over 10 ms, and another that began meanwhile would have its driver hold 45 MB more for good.
    pub(crate) fn warm_up(&self, gpu: &Gpu, format: MTLPixelFormat) -> Result<(), Error> {
        autoreleasepool(|_| {
            let target = texture(&gpu.device, format, [16, 16], MTLTextureUsage::RenderTarget)?;
            let commands = gpu.queue.commandBuffer();
            let commands = commands.ok_or(Error::Allocation("commands"))?;
            let pass = clearing(&target, Rgba::TRANSPARENT);
            if let Some(encoder) = commands.renderCommandEncoderWithDescriptor(&pass) {
                let nothing = [0_u8; size_of::<LayerConstants>()];
                for index in [RECTS, STYLES, LAYER] {
                    let (bytes, length) = (NonNull::from(&nothing).cast(), nothing.len());
                    // SAFETY: the bytes are read before the call returns.
                    unsafe { encoder.setVertexBytes_length_atIndex(bytes, length, index) };
                }
                for pipeline in &self.0[..Shader::Picture as usize] {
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

fn texture(
    device: &ProtocolObject<dyn MTLDevice>,
    format: MTLPixelFormat,
    size: [u32; 2],
    usage: MTLTextureUsage,
) -> Result<Retained<ProtocolObject<dyn MTLTexture>>, Error> {
    let [width, height] = size.map(|side| side as usize);
    // SAFETY: the formats are plain ones of 8 bits and the size is a valid 2D extent.
    let descriptor = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            format, width, height, false,
        )
    };
    descriptor.setUsage(usage);
    descriptor.setStorageMode(MTLStorageMode::Shared);
    let texture = device.newTextureWithDescriptor(&descriptor);
    texture.ok_or(Error::Allocation("a texture"))
}

/// A pass that clears a texture and keeps what is drawn in it.
fn clearing(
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

/// The frames given to the GPU, counted from one on, and the last one it is done with.
#[derive(Default)]
struct Frames {
    flying: VecDeque<Commands>,
    done: u64,
}

impl Frames {
    fn next(&self) -> u64 {
        self.done + self.flying.len() as u64 + 1
    }

    fn follow(&mut self) {
        let is_done = |commands: &mut Commands| {
            let status = commands.status();
            status == MTLCommandBufferStatus::Completed || status == MTLCommandBufferStatus::Error
        };
        while self.flying.pop_front_if(is_done).is_some() {
            self.done += 1;
        }
    }

    fn finish(&mut self) {
        for commands in self.flying.drain(..) {
            commands.waitUntilCompleted();
            self.done += 1;
        }
    }
}

/// Bytes that the next frame copies to the columns.
struct Copy {
    from: (Buffer, usize),
    into: (Buffer, usize),
    bytes: usize,
}

pub(crate) struct Texture {
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    each: usize,
}

/// The API the renderer draws with, and what is on its way to the GPU.
pub(crate) struct Api {
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    pipelines: Pipelines,
    index_buffer: Buffer,
    frames: Frames,
    staging: Staging<Buffer>,
    copies: Vec<Copy>,
}

impl Api {
    fn new(gpu: &Gpu, pipelines: Pipelines) -> Result<Self, Error> {
        let indices: Vec<u16> = quad_indices().collect();
        let indices: &[u8] = bytemuck::cast_slice(&indices);
        let index_buffer = gpu.shared_buffer(indices.len())?;
        write(&index_buffer, 0, indices);
        Ok(Self {
            device: gpu.device.clone(),
            pipelines,
            index_buffer,
            frames: Frames::default(),
            staging: Staging::default(),
            copies: Vec::new(),
        })
    }

    /// Asks how far the GPU is, and takes back what only frames that are done were using.
    fn follow(&mut self) {
        self.frames.follow();
        let done = self.frames.done;
        self.staging.reclaim(|frame| frame > done);
    }
}

/// The commands of a frame and the texture it is drawn in.
pub(crate) struct Target {
    commands: Commands,
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
}

impl aratu_render::Gpu for Api {
    type Error = Error;
    type Columns = Buffer;
    type Texture = Texture;
    type Target = Target;
    type Pass<'a> = Pen<'a>;

    fn next_frame(&self) -> u64 {
        self.frames.next()
    }

    fn is_in_flight(&self, frame: u64) -> bool {
        frame > self.frames.done
    }

    fn columns(&mut self, bytes: u64) -> Result<Buffer, Error> {
        shared_buffer(&self.device, bytes as usize)
    }

    fn write(&mut self, columns: &Buffer, at: u64, bytes: &[u8]) {
        write(columns, at as usize, bytes);
    }

    fn stage_write(&mut self, columns: &Buffer, at: u64, bytes: &[u8]) -> Result<(), Error> {
        let make = |size: u64| shared_buffer(&self.device, size as usize);
        let (buffer, start) = self.staging.reserve(bytes.len() as u64, make)?;
        write(buffer, start as usize, bytes);
        self.copies.push(Copy {
            from: (buffer.clone(), start as usize),
            into: (columns.clone(), at as usize),
            bytes: bytes.len(),
        });
        Ok(())
    }

    fn texture(&mut self, size: [u32; 2], texels: TexelFormat) -> Result<Texture, Error> {
        let (format, each) = match texels {
            TexelFormat::Mask => (MTLPixelFormat::R8Unorm, 1),
            TexelFormat::Color => (MTLPixelFormat::RGBA8Unorm, 4),
        };
        let texture = texture(&self.device, format, size, MTLTextureUsage::ShaderRead)?;
        Ok(Texture { texture, each })
    }

    fn upload_texels(
        &mut self,
        texture: &mut Texture,
        region: AtlasRegion,
        rows: &[u8],
    ) -> Result<(), Error> {
        let [x, y, width, height] =
            [region.x, region.y, region.width, region.height].map(|side| side as usize);
        let row = width * texture.each;
        assert!(rows.len() >= row * height, "rows for all of the region");
        let part = MTLRegion {
            origin: MTLOrigin { x, y, z: 0 },
            size: MTLSize {
                width,
                height,
                depth: 1,
            },
        };
        // SAFETY: `rows` holds as many rows as the region has, packed, which is what Metal reads.
        unsafe {
            let from = NonNull::from(rows).cast();
            let texture = &texture.texture;
            texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(part, 0, from, row);
        }
        Ok(())
    }

    fn render_pass(
        &mut self,
        target: &Target,
        clear: Rgba,
        draw: impl FnOnce(&mut Pen<'_>),
    ) -> Result<(), Error> {
        self.staging.seal(self.frames.next());
        self.frames.flying.push_back(target.commands.clone());
        let copying = (!self.copies.is_empty())
            .then(|| target.commands.blitCommandEncoder())
            .flatten();
        if let Some(encoder) = copying {
            for Copy { from, into, bytes } in self.copies.drain(..) {
                // SAFETY: both ranges are inside their buffers, which the encoder retains.
                unsafe {
                    encoder.copyFromBuffer_sourceOffset_toBuffer_destinationOffset_size(
                        &from.0, from.1, &into.0, into.1, bytes,
                    );
                }
            }
            encoder.endEncoding();
        }

        let pass = clearing(&target.texture, clear);
        let Some(encoder) = target.commands.renderCommandEncoderWithDescriptor(&pass) else {
            return Ok(());
        };
        draw(&mut Pen {
            encoder: &encoder,
            pipelines: &self.pipelines,
            index_buffer: &self.index_buffer,
        });
        encoder.endEncoding();
        Ok(())
    }
}

/// Encodes the draws of a frame.
pub(crate) struct Pen<'a> {
    encoder: &'a Encoder,
    pipelines: &'a Pipelines,
    index_buffer: &'a Buffer,
}

impl aratu_render::Pass<Api> for Pen<'_> {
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
        unsafe { (self.encoder).setVertexBytes_length_atIndex(bytes, length, LAYER) };
    }

    fn shader(&mut self, shader: Shader) {
        (self.encoder).setRenderPipelineState(&self.pipelines.0[shader as usize]);
    }

    fn columns(&mut self, columns: &Buffer) {
        let styles = objc2_metal::MTLBuffer::length(&**columns) / 2;
        // SAFETY: the encoder retains the buffer, and its halves are the two columns.
        unsafe {
            (self.encoder).setVertexBuffer_offset_atIndex(Some(columns), 0, RECTS);
            (self.encoder).setVertexBuffer_offset_atIndex(Some(columns), styles, STYLES);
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
        // SAFETY: the corners are inside the buffer of triangles, and the slots they are of inside
        // the columns bound.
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

/// Draws a scene from persistent buffers, with a texture per image the pictures show.
pub struct QuadRenderer(SceneRenderer<Api>);

impl QuadRenderer {
    pub fn new(gpu: &Gpu, format: MTLPixelFormat) -> Result<Self, Error> {
        Self::with_pipelines(gpu, Pipelines::new(gpu, format)?)
    }

    pub(crate) fn with_pipelines(gpu: &Gpu, pipelines: Pipelines) -> Result<Self, Error> {
        Ok(Self(SceneRenderer::new(Api::new(gpu, pipelines)?)))
    }

    /// Lets go of what the GPU holds for the scene; the next `sync` brings all of it back.
    pub fn release(&mut self) {
        let api = self.0.gpu_mut();
        api.frames.finish();
        api.copies.clear();
        api.staging.free();
        self.0.release();
    }

    /// Bytes of the buffers and textures held for the scene's slots, images and glyphs.
    pub fn held_bytes(&self) -> u64 {
        self.0.renderer().held_bytes()
    }

    /// Takes in only what changed and leaves the scene clean.
    pub fn sync(&mut self, scene: &mut Scene, viewport: Viewport) -> SyncStats {
        self.0.sync(scene, viewport)
    }

    /// Has the box of a guest be a hole from the next frame on, or be nothing again.
    pub fn open(&mut self, guest: u32, open: bool) {
        self.0.open(guest, open);
    }

    /// Clears `target` and encodes the scene into `commands`, which are committed before the next
    /// frame; returns the number of draw calls.
    pub fn encode(
        &mut self,
        commands: &ProtocolObject<dyn MTLCommandBuffer>,
        target: &ProtocolObject<dyn MTLTexture>,
        clear: Rgba,
    ) -> u32 {
        self.0.gpu_mut().follow();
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
        let library = built_library(&gpu).expect("the library loads on the machine that built it");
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
        let (before, _) = target.shoot(&gpu, &mut renderer, Rgba::WHITE);
        let held = renderer.held_bytes();

        renderer.release();
        let released = renderer.held_bytes();
        renderer.sync(&mut scene, viewport);
        let (after, _) = target.shoot(&gpu, &mut renderer, Rgba::WHITE);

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
                let pixels = target.read();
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
