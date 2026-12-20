use aratu_render::{SyncStats, Viewport};
use aratu_scene::{QuadStyle, Rect, Rgba, Scene};
use bytemuck::{Pod, Zeroable};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLDevice, MTLLibrary,
    MTLLoadAction, MTLPixelFormat, MTLPrimitiveType, MTLRenderCommandEncoder,
    MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLStoreAction,
    MTLTexture,
};

use crate::gpu::{Buffer, Error, Gpu, write};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LayerUniform {
    scale: [f32; 2],
    offset: [f32; 2],
    pixel: f32,
    _pad: [f32; 3],
}

const UNIFORM_SIZE: usize = size_of::<LayerUniform>();
const RECT_SIZE: usize = size_of::<Rect>();
const STYLE_SIZE: usize = size_of::<QuadStyle>();
const MIN_SLOTS: usize = 1024;
const MIN_LAYERS: usize = 8;

const RECTS_INDEX: usize = 0;
const STYLES_INDEX: usize = 1;
const LAYER_INDEX: usize = 2;

struct GpuLayer {
    rects: Buffer,
    styles: Buffer,
    capacity: usize,
    slots: usize,
}

impl GpuLayer {
    fn new(gpu: &Gpu, slots: usize) -> Result<Self, Error> {
        let capacity = slots.next_power_of_two().max(MIN_SLOTS);
        Ok(Self {
            rects: gpu.shared_buffer(capacity * RECT_SIZE)?,
            styles: gpu.shared_buffer(capacity * STYLE_SIZE)?,
            capacity,
            slots: 0,
        })
    }
}

/// Desenha uma cena: um draw call instanciado por camada, a partir de buffers persistentes.
pub struct QuadRenderer {
    pipeline: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    uniforms: Buffer,
    uniform_capacity: usize,
    layers: Vec<GpuLayer>,
    viewport: Option<Viewport>,
}

impl QuadRenderer {
    pub fn new(gpu: &Gpu, format: MTLPixelFormat) -> Result<Self, Error> {
        let source = NSString::from_str(include_str!("quad.metal"));
        let library = gpu
            .device
            .newLibraryWithSource_options_error(&source, None)
            .map_err(|error| Error::Shader(error.localizedDescription().to_string()))?;
        let function = |name: &str| {
            library
                .newFunctionWithName(&NSString::from_str(name))
                .ok_or_else(|| Error::Shader(format!("missing function {name}")))
        };

        let descriptor = MTLRenderPipelineDescriptor::new();
        let vertex = function("vs_main")?;
        let fragment = function("fs_main")?;
        descriptor.setVertexFunction(Some(&vertex));
        descriptor.setFragmentFunction(Some(&fragment));
        // SAFETY: index 0 is within the fixed-size attachment array of a pipeline descriptor.
        let attachment = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
        attachment.setPixelFormat(format);
        attachment.setBlendingEnabled(true);
        attachment.setSourceRGBBlendFactor(MTLBlendFactor::One);
        attachment.setSourceAlphaBlendFactor(MTLBlendFactor::One);
        attachment.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
        attachment.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);

        let pipeline = gpu
            .device
            .newRenderPipelineStateWithDescriptor_error(&descriptor)
            .map_err(|error| Error::Pipeline(error.localizedDescription().to_string()))?;

        Ok(Self {
            pipeline,
            uniforms: gpu.shared_buffer(MIN_LAYERS * UNIFORM_SIZE)?,
            uniform_capacity: MIN_LAYERS,
            layers: Vec::new(),
            viewport: None,
        })
    }

    /// Escreve nos buffers só as páginas que mudaram e deixa a cena limpa.
    pub fn sync(
        &mut self,
        gpu: &Gpu,
        scene: &mut Scene,
        viewport: Viewport,
    ) -> Result<SyncStats, Error> {
        let mut stats = SyncStats::default();

        let mut rewrite_uniforms = self.viewport != Some(viewport);
        self.viewport = Some(viewport);

        let layer_count = scene.layers().len();
        if layer_count > self.uniform_capacity {
            self.uniform_capacity = layer_count.next_power_of_two();
            self.uniforms = gpu.shared_buffer(self.uniform_capacity * UNIFORM_SIZE)?;
            rewrite_uniforms = true;
        }

        let logical_width = viewport.width as f32 / viewport.scale;
        let logical_height = viewport.height as f32 / viewport.scale;

        for (index, layer) in scene.layers_mut().iter_mut().enumerate() {
            if index == self.layers.len() {
                self.layers.push(GpuLayer::new(gpu, layer.quads.slots())?);
                layer.invalidate();
            } else if layer.quads.slots() > self.layers[index].capacity {
                self.layers[index] = GpuLayer::new(gpu, layer.quads.slots())?;
                layer.invalidate();
            }
            let target = &mut self.layers[index];
            target.slots = layer.quads.slots();

            layer.quads.flush_rects(|first, rects| {
                let bytes: &[u8] = bytemuck::cast_slice(rects);
                write(&target.rects, first * RECT_SIZE, bytes);
                stats.add(bytes.len() as u64);
            });
            layer.quads.flush_styles(|first, styles| {
                let bytes: &[u8] = bytemuck::cast_slice(styles);
                write(&target.styles, first * STYLE_SIZE, bytes);
                stats.add(bytes.len() as u64);
            });

            if layer.take_offset_change() || rewrite_uniforms {
                let uniform = LayerUniform {
                    scale: [2.0 / logical_width, -2.0 / logical_height],
                    offset: layer.offset(),
                    pixel: 1.0 / viewport.scale,
                    _pad: [0.0; 3],
                };
                write(
                    &self.uniforms,
                    index * UNIFORM_SIZE,
                    bytemuck::bytes_of(&uniform),
                );
                stats.add(UNIFORM_SIZE as u64);
            }
        }

        Ok(stats)
    }

    /// Limpa `target` e codifica a cena em `commands`; devolve o número de draw calls.
    pub fn encode(
        &self,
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
        encoder.setRenderPipelineState(&self.pipeline);

        let mut draw_calls = 0;
        for (index, layer) in self.layers.iter().enumerate() {
            if layer.slots == 0 {
                continue;
            }
            // SAFETY: the three buffers outlive the command buffer's execution because the
            // encoder retains them; the uniform offset is within `uniform_capacity` layers; and
            // `sync` sized both instance buffers for at least `slots` instances.
            unsafe {
                encoder.setVertexBuffer_offset_atIndex(Some(&layer.rects), 0, RECTS_INDEX);
                encoder.setVertexBuffer_offset_atIndex(Some(&layer.styles), 0, STYLES_INDEX);
                encoder.setVertexBuffer_offset_atIndex(
                    Some(&self.uniforms),
                    index * UNIFORM_SIZE,
                    LAYER_INDEX,
                );
                encoder.drawPrimitives_vertexStart_vertexCount_instanceCount(
                    MTLPrimitiveType::TriangleStrip,
                    0,
                    4,
                    layer.slots,
                );
            }
            draw_calls += 1;
        }
        encoder.endEncoding();
        draw_calls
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
