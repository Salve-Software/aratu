use std::ptr::NonNull;
use std::time::Instant;

use aratu_render::{SyncStats, Viewport};
use aratu_scene::{
    Atlas, GlyphStyle, ImageStyle, Images, PictureRun, QuadStyle, Rect, Rgba, Scene, Store,
};
use bytemuck::{Pod, Zeroable};
use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLClearColor, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandEncoder,
    MTLDevice, MTLLibrary, MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion,
    MTLRenderCommandEncoder, MTLRenderPassDescriptor, MTLRenderPipelineDescriptor,
    MTLRenderPipelineState, MTLResource, MTLScissorRect, MTLSize, MTLStorageMode, MTLStoreAction,
    MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};

use crate::gpu::{Buffer, Error, Gpu, write};

type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;
type Texture = Retained<ProtocolObject<dyn MTLTexture>>;
type Commands = Retained<ProtocolObject<dyn MTLCommandBuffer>>;
type Encoder = ProtocolObject<dyn MTLRenderCommandEncoder>;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LayerUniform {
    scale: [f32; 2],
    offset: [f32; 2],
    pixel: f32,
    opacity: f32,
    translate: [f32; 2],
    matrix: [f32; 4],
}

const UNIFORM_SIZE: usize = size_of::<LayerUniform>();
const RECT_SIZE: usize = size_of::<Rect>();
const MIN_SLOTS: usize = 16;
const MIN_LAYERS: usize = 8;

const RECTS_INDEX: usize = 0;
const STYLES_INDEX: usize = 1;
const LAYER_INDEX: usize = 2;

/// What the encoder holds from the draws before, so each draw sets only what changed.
#[derive(Default)]
struct Bound {
    pipeline: Option<usize>,
    texture: Option<usize>,
    uniforms: bool,
}

impl Bound {
    fn pipeline(&mut self, encoder: &Encoder, pipeline: &Pipeline) {
        let key = std::ptr::from_ref::<ProtocolObject<_>>(pipeline).addr();
        if self.pipeline != Some(key) {
            encoder.setRenderPipelineState(pipeline);
            self.pipeline = Some(key);
        }
    }

    fn texture(&mut self, encoder: &Encoder, texture: &ProtocolObject<dyn MTLTexture>) {
        let key = std::ptr::from_ref(texture).addr();
        if self.texture != Some(key) {
            // SAFETY: the encoder retains the texture until the command buffer completes.
            unsafe { encoder.setFragmentTexture_atIndex(Some(texture), 0) };
            self.texture = Some(key);
        }
    }
}

/// The two columns of a `Store` on the GPU, in shared memory.
struct GpuStore {
    rects: Buffer,
    styles: Buffer,
    capacity: usize,
    slots: usize,
}

impl GpuStore {
    fn sync<S: Pod + Default + PartialEq>(
        slot: &mut Option<Self>,
        gpu: &Gpu,
        store: &mut Store<S>,
        stats: &mut SyncStats,
    ) -> Result<(), Error> {
        if store.slots() == 0 {
            *slot = None;
            return Ok(());
        }
        if slot
            .as_ref()
            .is_none_or(|target| store.slots() > target.capacity)
        {
            let capacity = store.slots().next_power_of_two().max(MIN_SLOTS);
            *slot = Some(Self {
                rects: gpu.shared_buffer(capacity * RECT_SIZE)?,
                styles: gpu.shared_buffer(capacity * size_of::<S>())?,
                capacity,
                slots: 0,
            });
            store.invalidate();
        }
        let Some(target) = slot else {
            return Ok(());
        };
        target.slots = store.slots();
        store.flush_rects(|first, rects| {
            let bytes: &[u8] = bytemuck::cast_slice(rects);
            write(&target.rects, first * RECT_SIZE, bytes);
            stats.add(bytes.len() as u64);
        });
        store.flush_styles(|first, styles| {
            let bytes: &[u8] = bytemuck::cast_slice(styles);
            write(&target.styles, first * size_of::<S>(), bytes);
            stats.add(bytes.len() as u64);
        });
        Ok(())
    }
}

#[derive(Default)]
struct GpuLayer {
    quads: Option<GpuStore>,
    pictures: Option<GpuStore>,
    runs: Vec<PictureRun>,
    glyphs: Option<GpuStore>,
    clip: Option<Rect>,
    faded_out: bool,
}

/// The buffers a frame is drawn from, and the commands that read them.
struct Frame {
    layers: Vec<GpuLayer>,
    uniforms: Buffer,
    uniform_capacity: usize,
    viewport: Option<Viewport>,
    commands: Option<Commands>,
}

impl Frame {
    fn new(gpu: &Gpu) -> Result<Self, Error> {
        Ok(Self {
            layers: Vec::new(),
            uniforms: gpu.shared_buffer(MIN_LAYERS * UNIFORM_SIZE)?,
            uniform_capacity: MIN_LAYERS,
            viewport: None,
            commands: None,
        })
    }

    /// Whether the GPU still reads the buffers, or will.
    fn is_busy(&self) -> bool {
        self.commands.as_ref().is_some_and(|commands| {
            let status = commands.status();
            status == MTLCommandBufferStatus::Committed
                || status == MTLCommandBufferStatus::Scheduled
        })
    }

    fn wait(&self) {
        if let Some(commands) = self.commands.as_ref().filter(|_| self.is_busy()) {
            commands.waitUntilCompleted();
        }
    }
}

struct GpuAtlas {
    texture: Texture,
    size: (u32, u32),
    generation: u32,
}

/// Draws a scene from persistent buffers, with a texture per image the pictures show.
pub struct QuadRenderer {
    quad_pipeline: Pipeline,
    picture_pipeline: Pipeline,
    glyph_pipeline: Pipeline,
    textures: Vec<Option<(u32, Texture)>>,
    removals: u64,
    frame: Frame,
    spare: Option<Frame>,
    order: Vec<usize>,
    atlas: Option<GpuAtlas>,
}

/// The shaders the build compiled; `None` when this system does not take the library.
#[cfg(aratu_metallib)]
fn built_library(gpu: &Gpu) -> Option<Retained<ProtocolObject<dyn MTLLibrary>>> {
    static COMPILED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/quad.metallib"));
    let data = dispatch2::DispatchData::from_static_bytes(COMPILED);
    gpu.device.newLibraryWithData_error(&data).ok()
}

/// The shaders the build compiled, or else compiled now from their source.
fn library(gpu: &Gpu) -> Result<Retained<ProtocolObject<dyn MTLLibrary>>, Error> {
    #[cfg(aratu_metallib)]
    if let Some(library) = built_library(gpu) {
        return Ok(library);
    }
    let source = NSString::from_str(include_str!("quad.metal"));
    gpu.device
        .newLibraryWithSource_options_error(&source, None)
        .map_err(|error| Error::Shader(error.localizedDescription().to_string()))
}

/// The compiled pipelines: what takes long to make, and what any thread may make.
pub(crate) struct Pipelines {
    quad: Pipeline,
    picture: Pipeline,
    glyph: Pipeline,
}

impl Pipelines {
    pub(crate) fn new(gpu: &Gpu, format: MTLPixelFormat) -> Result<Self, Error> {
        let library = library(gpu)?;
        let pipeline = |vertex: &str, fragment: &str| -> Result<Pipeline, Error> {
            let function = |name: &str| {
                library
                    .newFunctionWithName(&NSString::from_str(name))
                    .ok_or_else(|| Error::Shader(format!("missing function {name}")))
            };
            let vertex = function(vertex)?;
            let fragment = function(fragment)?;
            let descriptor = MTLRenderPipelineDescriptor::new();
            descriptor.setVertexFunction(Some(&vertex));
            descriptor.setFragmentFunction(Some(&fragment));
            // SAFETY: index 0 is within the fixed-size attachment array of the descriptor.
            let attachment = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
            attachment.setPixelFormat(format);
            attachment.setBlendingEnabled(true);
            attachment.setSourceRGBBlendFactor(MTLBlendFactor::One);
            attachment.setSourceAlphaBlendFactor(MTLBlendFactor::One);
            attachment.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            attachment.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
            gpu.device
                .newRenderPipelineStateWithDescriptor_error(&descriptor)
                .map_err(|error| Error::Pipeline(error.localizedDescription().to_string()))
        };

        Ok(Self {
            quad: pipeline("vs_main", "fs_main")?,
            picture: pipeline("picture_vs", "picture_fs")?,
            glyph: pipeline("glyph_vs", "glyph_fs")?,
        })
    }
}

impl QuadRenderer {
    pub fn new(gpu: &Gpu, format: MTLPixelFormat) -> Result<Self, Error> {
        Self::with_pipelines(gpu, Pipelines::new(gpu, format)?)
    }

    pub(crate) fn with_pipelines(gpu: &Gpu, pipelines: Pipelines) -> Result<Self, Error> {
        Ok(Self {
            quad_pipeline: pipelines.quad,
            picture_pipeline: pipelines.picture,
            glyph_pipeline: pipelines.glyph,
            textures: Vec::new(),
            removals: 0,
            frame: Frame::new(gpu)?,
            spare: None,
            order: Vec::new(),
            atlas: None,
        })
    }

    /// Leaves the buffers the GPU still reads for another set, which gets the whole scene.
    /// Lets go of what the GPU holds for the scene; the next `sync` brings all of it back.
    pub fn release(&mut self) {
        self.frame.wait();
        if let Some(spare) = self.spare.take() {
            spare.wait();
        }
        self.frame.layers.clear();
        self.textures.clear();
        self.atlas = None;
    }

    /// Bytes of the buffers and textures held for the scene's instances, images and glyphs.
    pub fn held_bytes(&self) -> usize {
        let frames = std::iter::once(&self.frame).chain(&self.spare);
        let layers = frames.flat_map(|frame| &frame.layers);
        let stores = layers.flat_map(|layer| [&layer.quads, &layer.pictures, &layer.glyphs]);
        let buffers = stores
            .flatten()
            .map(|store| store.rects.allocatedSize() + store.styles.allocatedSize());
        let images = self.textures.iter().flatten().map(|(_, texture)| texture);
        let atlas = self.atlas.iter().map(|atlas| &atlas.texture);
        let textures = images.chain(atlas).map(|texture| texture.allocatedSize());
        buffers.sum::<usize>() + textures.sum::<usize>()
    }

    fn leave_busy_frame(&mut self, gpu: &Gpu, scene: &mut Scene) -> Result<(), Error> {
        if !self.frame.is_busy() {
            return Ok(());
        }
        let spare = match self.spare.take() {
            Some(spare) => {
                spare.wait();
                spare
            }
            None => Frame::new(gpu)?,
        };
        self.spare = Some(std::mem::replace(&mut self.frame, spare));
        for layer in scene.layers_mut() {
            layer.invalidate();
        }
        Ok(())
    }

    /// Writes to the buffers only the pages that changed and leaves the scene clean.
    pub fn sync(
        &mut self,
        gpu: &Gpu,
        scene: &mut Scene,
        viewport: Viewport,
    ) -> Result<SyncStats, Error> {
        let now = Instant::now();
        let mut stats = SyncStats::default();
        if scene.is_dirty() || scene.is_playing() || self.frame.viewport != Some(viewport) {
            self.leave_busy_frame(gpu, scene)?;
        }
        let frame = &mut self.frame;

        let mut rewrite_uniforms = frame.viewport != Some(viewport);
        frame.viewport = Some(viewport);

        let layer_count = scene.layers().len();
        if layer_count > frame.uniform_capacity {
            frame.uniform_capacity = layer_count.next_power_of_two();
            frame.uniforms = gpu.shared_buffer(frame.uniform_capacity * UNIFORM_SIZE)?;
            rewrite_uniforms = true;
        }

        let logical_width = viewport.width as f32 / viewport.scale;
        let logical_height = viewport.height as f32 / viewport.scale;

        scene.take_reorder();
        self.order.clear();
        self.order.extend(scene.order().iter().map(|id| id.index()));
        let mut pictures_changed = scene.images.removals() != self.removals;
        for (index, layer) in scene.layers_mut().iter_mut().enumerate() {
            if index == frame.layers.len() {
                frame.layers.push(GpuLayer::default());
                layer.invalidate();
            }
            let target = &mut frame.layers[index];
            GpuStore::sync::<QuadStyle>(&mut target.quads, gpu, &mut layer.quads, &mut stats)?;
            if layer.pictures.is_dirty() {
                layer.pictures.runs(&mut target.runs);
                pictures_changed = true;
            }
            GpuStore::sync::<ImageStyle>(
                &mut target.pictures,
                gpu,
                &mut layer.pictures,
                &mut stats,
            )?;
            GpuStore::sync::<GlyphStyle>(&mut target.glyphs, gpu, &mut layer.glyphs, &mut stats)?;
            let on_track = layer.advance(now);
            let place = on_track.unwrap_or(layer.placement());
            if layer.take_clip_change() || on_track.is_some() {
                target.clip = place.clip;
            }

            if layer.take_offset_change() || rewrite_uniforms || on_track.is_some() {
                target.faded_out = place.opacity <= 0.0;
                let transform = place.transform;
                let uniform = LayerUniform {
                    scale: [2.0 / logical_width, -2.0 / logical_height],
                    offset: place.offset,
                    pixel: 1.0 / (viewport.scale * transform.scale()).max(f32::MIN_POSITIVE),
                    opacity: place.opacity,
                    translate: transform.translate,
                    matrix: transform.matrix,
                };
                write(
                    &frame.uniforms,
                    index * UNIFORM_SIZE,
                    bytemuck::bytes_of(&uniform),
                );
                stats.add(UNIFORM_SIZE as u64);
            }
        }

        if pictures_changed {
            self.sync_textures(gpu, &scene.images, &mut stats)?;
        }
        self.sync_atlas(gpu, &mut scene.atlas, &mut stats)?;
        Ok(stats)
    }

    /// Drops the textures of removed images and makes one for each image a picture shows.
    fn sync_textures(
        &mut self,
        gpu: &Gpu,
        images: &Images,
        stats: &mut SyncStats,
    ) -> Result<(), Error> {
        if images.removals() != self.removals {
            self.removals = images.removals();
            for (slot, texture) in self.textures.iter_mut().enumerate() {
                let current = images.slot(slot as u32).map(|(generation, _)| generation);
                if texture.as_ref().map(|(generation, _)| *generation) != current {
                    *texture = None;
                }
            }
        }
        for layer in &self.frame.layers {
            for run in &layer.runs {
                let slot = run.image as usize;
                let Some((generation, image)) = images.slot(run.image) else {
                    continue;
                };
                if slot >= self.textures.len() {
                    self.textures.resize_with(slot + 1, || None);
                }
                if self.textures[slot]
                    .as_ref()
                    .is_some_and(|(made, _)| *made == generation)
                {
                    continue;
                }
                self.textures[slot] = Some((generation, upload(gpu, image)?));
                stats.add(image.pixels().len() as u64);
            }
        }
        Ok(())
    }

    fn sync_atlas(
        &mut self,
        gpu: &Gpu,
        atlas: &mut Atlas,
        stats: &mut SyncStats,
    ) -> Result<(), Error> {
        if atlas.is_empty() {
            return Ok(());
        }
        let (size, generation) = (atlas.size(), atlas.generation());
        let (width, height) = size;
        if self
            .atlas
            .as_ref()
            .is_none_or(|current| (current.size, current.generation) != (size, generation))
        {
            // SAFETY: the format is a plain 8-bit format and the size is a valid 2D extent.
            let descriptor = unsafe {
                MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                    MTLPixelFormat::R8Unorm,
                    width as usize,
                    height as usize,
                    false,
                )
            };
            descriptor.setUsage(MTLTextureUsage::ShaderRead);
            descriptor.setStorageMode(MTLStorageMode::Shared);
            let texture = gpu
                .device
                .newTextureWithDescriptor(&descriptor)
                .ok_or(Error::Allocation("the glyph atlas"))?;
            self.atlas = Some(GpuAtlas {
                texture,
                size,
                generation,
            });
            atlas.invalidate();
        }
        let (Some(region), Some(target)) = (atlas.take_dirty(), &self.atlas) else {
            return Ok(());
        };
        let first = (region.y * width + region.x) as usize;
        let last = ((region.y + region.height - 1) * width + region.x + region.width) as usize;
        let texels = &atlas.pixels()[first..last];
        let destination = MTLRegion {
            origin: MTLOrigin {
                x: region.x as usize,
                y: region.y as usize,
                z: 0,
            },
            size: MTLSize {
                width: region.width as usize,
                height: region.height as usize,
                depth: 1,
            },
        };
        // SAFETY: `texels` starts at the region's first texel and runs to its last, with rows
        // `width` bytes apart, which is exactly what Metal reads for this region and stride.
        unsafe {
            target
                .texture
                .replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                    destination,
                    0,
                    NonNull::from(texels).cast(),
                    width as usize,
                );
        }
        stats.add(u64::from(region.width * region.height));
        Ok(())
    }

    /// Clears `target` and encodes the scene into `commands`; returns the number of draw calls.
    pub fn encode(
        &mut self,
        commands: &ProtocolObject<dyn MTLCommandBuffer>,
        target: &ProtocolObject<dyn MTLTexture>,
        clear: Rgba,
    ) -> u32 {
        let pass = MTLRenderPassDescriptor::new();
        // SAFETY: index 0 is within the fixed-size attachment array of a pass descriptor.
        let attachment = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setTexture(Some(target));
        attachment.setLoadAction(MTLLoadAction::Clear);
        attachment.setStoreAction(MTLStoreAction::Store);
        attachment.setClearColor(clear_color(clear));

        let Some(encoder) = commands.renderCommandEncoderWithDescriptor(&pass) else {
            return 0;
        };
        let bounds = Viewport {
            width: target.width() as u32,
            height: target.height() as u32,
            scale: self.frame.viewport.map_or(1.0, |viewport| viewport.scale),
        };
        let whole = [0, 0, bounds.width, bounds.height];
        let mut scissor = whole;
        let mut bound = Bound::default();
        let mut draw_calls = 0;
        for &index in &self.order {
            let layer = &self.frame.layers[index];
            if layer.faded_out {
                continue;
            }
            let Some(wanted) = layer.clip.map_or(Some(whole), |clip| bounds.scissor(clip)) else {
                continue;
            };
            if wanted != scissor {
                scissor = wanted;
                let [x, y, width, height] = wanted.map(|side| side as usize);
                encoder.setScissorRect(MTLScissorRect {
                    x,
                    y,
                    width,
                    height,
                });
            }
            if let Some(quads) = &layer.quads {
                bound.pipeline(&encoder, &self.quad_pipeline);
                self.draw(&encoder, &mut bound, quads, index);
                draw_calls += 1;
            }
            if let Some(pictures) = &layer.pictures {
                for run in &layer.runs {
                    let Some(Some((_, texture))) = self.textures.get(run.image as usize) else {
                        continue;
                    };
                    bound.pipeline(&encoder, &self.picture_pipeline);
                    bound.texture(&encoder, texture);
                    self.draw_run(&encoder, &mut bound, pictures, index, *run);
                    draw_calls += 1;
                }
            }
            if let (Some(glyphs), Some(atlas)) = (&layer.glyphs, &self.atlas) {
                bound.pipeline(&encoder, &self.glyph_pipeline);
                bound.texture(&encoder, &atlas.texture);
                self.draw(&encoder, &mut bound, glyphs, index);
                draw_calls += 1;
            }
        }
        encoder.endEncoding();
        self.frame.commands = Some(commands.retain());
        draw_calls
    }

    /// Binds the instance columns of `store` and the uniform of `layer`.
    fn bind(&self, encoder: &Encoder, bound: &mut Bound, store: &GpuStore, layer: usize) {
        // SAFETY: the encoder retains the three buffers until the command buffer completes, and
        // the uniform offset is within `uniform_capacity` layers.
        unsafe {
            encoder.setVertexBuffer_offset_atIndex(Some(&store.rects), 0, RECTS_INDEX);
            encoder.setVertexBuffer_offset_atIndex(Some(&store.styles), 0, STYLES_INDEX);
            if bound.uniforms {
                encoder.setVertexBufferOffset_atIndex(layer * UNIFORM_SIZE, LAYER_INDEX);
            } else {
                encoder.setVertexBuffer_offset_atIndex(
                    Some(&self.frame.uniforms),
                    layer * UNIFORM_SIZE,
                    LAYER_INDEX,
                );
                bound.uniforms = true;
            }
        }
    }

    fn draw(&self, encoder: &Encoder, bound: &mut Bound, store: &GpuStore, layer: usize) {
        self.bind(encoder, bound, store, layer);
        // SAFETY: `sync` sized both instance buffers for at least `slots` instances.
        unsafe {
            encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
                store.slots,
            );
        }
    }
}

impl QuadRenderer {
    fn draw_run(
        &self,
        encoder: &Encoder,
        bound: &mut Bound,
        store: &GpuStore,
        layer: usize,
        run: PictureRun,
    ) {
        self.bind(encoder, bound, store, layer);
        // SAFETY: the run lies within the `slots` instances `sync` sized the buffers for, since
        // it was taken from the same store.
        unsafe {
            encoder.drawPrimitives_vertexStart_vertexCount_instanceCount_baseInstance(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
                run.count,
                run.first,
            );
        }
    }
}

/// A texture holding `image`, which is premultiplied RGBA.
fn upload(gpu: &Gpu, image: &aratu_scene::Image) -> Result<Texture, Error> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    // SAFETY: the format is a plain 8-bit RGBA format and the size is a valid 2D extent.
    let descriptor = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::RGBA8Unorm,
            width,
            height,
            false,
        )
    };
    descriptor.setUsage(MTLTextureUsage::ShaderRead);
    descriptor.setStorageMode(MTLStorageMode::Shared);
    let texture = gpu
        .device
        .newTextureWithDescriptor(&descriptor)
        .ok_or(Error::Allocation("an image"))?;
    let region = MTLRegion {
        origin: MTLOrigin { x: 0, y: 0, z: 0 },
        size: MTLSize {
            width,
            height,
            depth: 1,
        },
    };
    // SAFETY: `Image` holds exactly `width * height` texels of four bytes, rows packed.
    unsafe {
        texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
            region,
            0,
            NonNull::from(image.pixels()).cast(),
            width * 4,
        );
    }
    Ok(texture)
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
        for name in [
            "vs_main",
            "fs_main",
            "picture_vs",
            "picture_fs",
            "glyph_vs",
            "glyph_fs",
        ] {
            let found = library.newFunctionWithName(&NSString::from_str(name));
            assert!(found.is_some(), "{name} is missing");
        }
    }
}

#[cfg(test)]
mod frame_tests {
    use aratu_scene::{Atlas, GlyphStyle, Image, ImageStyle};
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
        let picture = ImageStyle {
            source: [0, 0, 8, 8],
            image: scene.images.insert(image).slot(),
            radius: 0.0,
        };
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
        renderer.sync(&gpu, &mut scene, viewport).expect("buffers");
        let (before, _) = target.shoot(&gpu, &mut renderer, Rgba::WHITE);
        let held = renderer.held_bytes();

        renderer.release();
        let released = renderer.held_bytes();
        renderer.sync(&gpu, &mut scene, viewport).expect("buffers");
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
            renderer.sync(&gpu, &mut scene, VIEWPORT).expect("buffers");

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
