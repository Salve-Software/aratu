use std::num::NonZeroU64;

use aratu_scene::{QuadStyle, Rect, Rgba, Scene};
use bytemuck::{Pod, Zeroable};

use crate::Gpu;

/// Área de desenho em pixels físicos; `scale` é quantos deles formam um pixel lógico.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncStats {
    pub bytes: u64,
    pub writes: u32,
}

impl SyncStats {
    fn add(&mut self, bytes: u64) {
        self.bytes += bytes;
        self.writes += 1;
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LayerUniform {
    scale: [f32; 2],
    offset: [f32; 2],
    pixel: f32,
    _pad: [f32; 3],
}

const UNIFORM_SIZE: u64 = size_of::<LayerUniform>() as u64;
const RECT_SIZE: u64 = size_of::<Rect>() as u64;
const STYLE_SIZE: u64 = size_of::<QuadStyle>() as u64;

const MIN_SLOTS: usize = 1024;
const MIN_LAYERS: usize = 8;

struct GpuLayer {
    rects: wgpu::Buffer,
    styles: wgpu::Buffer,
    capacity: usize,
    slots: u32,
}

impl GpuLayer {
    fn new(gpu: &Gpu, slots: usize) -> Self {
        let capacity = slots.next_power_of_two().max(MIN_SLOTS);
        let column = |label, stride: u64| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: capacity as u64 * stride,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            rects: column("aratu rects", RECT_SIZE),
            styles: column("aratu styles", STYLE_SIZE),
            capacity,
            slots: 0,
        }
    }
}

pub struct QuadRenderer {
    pipeline: wgpu::RenderPipeline,
    bind_layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    uniform_stride: u64,
    uniform_capacity: usize,
    layers: Vec<GpuLayer>,
    viewport: Option<Viewport>,
}

impl QuadRenderer {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("quad.wgsl"));

        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aratu layer"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(UNIFORM_SIZE),
                },
                count: None,
            }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aratu quads"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("aratu quads"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: RECT_SIZE,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x4],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: STYLE_SIZE,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            1 => Unorm8x4,
                            2 => Unorm8x4,
                            3 => Float32x2,
                        ],
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let uniform_stride = UNIFORM_SIZE.next_multiple_of(alignment);
        let (uniforms, bind_group) = create_uniforms(gpu, &bind_layout, uniform_stride, MIN_LAYERS);

        Self {
            pipeline,
            bind_layout,
            uniforms,
            bind_group,
            uniform_stride,
            uniform_capacity: MIN_LAYERS,
            layers: Vec::new(),
            viewport: None,
        }
    }

    /// Envia à GPU só as páginas que mudaram e deixa a cena limpa.
    pub fn sync(&mut self, gpu: &Gpu, scene: &mut Scene, viewport: Viewport) -> SyncStats {
        let mut stats = SyncStats::default();
        let queue = &gpu.queue;

        let mut rewrite_uniforms = self.viewport != Some(viewport);
        self.viewport = Some(viewport);

        let layer_count = scene.layers().len();
        if layer_count > self.uniform_capacity {
            self.uniform_capacity = layer_count.next_power_of_two();
            (self.uniforms, self.bind_group) = create_uniforms(
                gpu,
                &self.bind_layout,
                self.uniform_stride,
                self.uniform_capacity,
            );
            rewrite_uniforms = true;
        }

        let logical_width = viewport.width as f32 / viewport.scale;
        let logical_height = viewport.height as f32 / viewport.scale;

        for (index, layer) in scene.layers_mut().iter_mut().enumerate() {
            if index == self.layers.len() {
                self.layers.push(GpuLayer::new(gpu, layer.slots()));
                layer.invalidate();
            } else if layer.slots() > self.layers[index].capacity {
                self.layers[index] = GpuLayer::new(gpu, layer.slots());
                layer.invalidate();
            }
            let target = &mut self.layers[index];
            target.slots = layer.slots() as u32;

            layer.flush_rects(|first, rects| {
                let bytes: &[u8] = bytemuck::cast_slice(rects);
                queue.write_buffer(&target.rects, first as u64 * RECT_SIZE, bytes);
                stats.add(bytes.len() as u64);
            });
            layer.flush_styles(|first, styles| {
                let bytes: &[u8] = bytemuck::cast_slice(styles);
                queue.write_buffer(&target.styles, first as u64 * STYLE_SIZE, bytes);
                stats.add(bytes.len() as u64);
            });

            if layer.take_offset_change() || rewrite_uniforms {
                let uniform = LayerUniform {
                    scale: [2.0 / logical_width, -2.0 / logical_height],
                    offset: layer.offset(),
                    pixel: 1.0 / viewport.scale,
                    _pad: [0.0; 3],
                };
                let offset = index as u64 * self.uniform_stride;
                queue.write_buffer(&self.uniforms, offset, bytemuck::bytes_of(&uniform));
                stats.add(UNIFORM_SIZE);
            }
        }

        stats
    }

    pub fn render(&self, gpu: &Gpu, target: &wgpu::TextureView, clear: Rgba) -> u32 {
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aratu frame"),
            });
        let draw_calls = {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aratu quads"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_color(clear)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.draw(&mut pass)
        };
        gpu.queue.submit([encoder.finish()]);
        draw_calls
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        let mut draw_calls = 0;
        pass.set_pipeline(&self.pipeline);
        for (index, layer) in self.layers.iter().enumerate() {
            if layer.slots == 0 {
                continue;
            }
            let uniform_offset = (index as u64 * self.uniform_stride) as u32;
            pass.set_bind_group(0, &self.bind_group, &[uniform_offset]);
            pass.set_vertex_buffer(0, layer.rects.slice(..u64::from(layer.slots) * RECT_SIZE));
            pass.set_vertex_buffer(1, layer.styles.slice(..u64::from(layer.slots) * STYLE_SIZE));
            pass.draw(0..4, 0..layer.slots);
            draw_calls += 1;
        }
        draw_calls
    }
}

fn create_uniforms(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    stride: u64,
    layers: usize,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("aratu layers"),
        size: stride * layers as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("aratu layers"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: NonZeroU64::new(UNIFORM_SIZE),
            }),
        }],
    });
    (buffer, bind_group)
}

fn clear_color(color: Rgba) -> wgpu::Color {
    let [r, g, b, a] = color.0.map(|channel| f64::from(channel) / 255.0);
    wgpu::Color {
        r: r * a,
        g: g * a,
        b: b * a,
        a,
    }
}
