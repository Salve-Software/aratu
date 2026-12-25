use std::convert::Infallible;

use aratu_render::{
    Blend, LayerConstants, SceneRenderer, Shader, SyncStats, TexelFormat, Viewport, quad_indices,
};
use aratu_scene::{Rgba, Scene, TexelRegion};

use crate::Gpu;

const SHADERS: &str = concat!(
    include_str!("../../aratu-render/src/shaders/layer.wgsl"),
    include_str!("../../aratu-render/src/shaders/shapes.wgsl"),
    include_str!("../../aratu-render/src/shaders/quad.wgsl"),
    include_str!("../../aratu-render/src/shaders/picture.wgsl"),
    include_str!("../../aratu-render/src/shaders/glyph.wgsl"),
    include_str!("../../aratu-render/src/shaders/canvas.wgsl"),
);

struct Columns {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

struct Texture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    each: u32,
    group: wgpu::BindGroup,
}

struct WgpuApi {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: [wgpu::RenderPipeline; Shader::ALL.len()],
    format: wgpu::TextureFormat,
    index_buffer: wgpu::Buffer,
    sampler: wgpu::Sampler,
    image_layout: wgpu::BindGroupLayout,
    columns_layout: wgpu::BindGroupLayout,
}

impl WgpuApi {
    fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
        let image_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aratu image"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let column = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let columns_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aratu columns"),
            entries: &[column(0), column(1)],
        });
        let pipelines = pipelines(&device, &image_layout, &columns_layout, format);

        let indices: Vec<u16> = quad_indices().collect();
        let indices: &[u8] = bytemuck::cast_slice(&indices);
        let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aratu index_buffer"),
            size: indices.len() as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&index_buffer, 0, indices);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("aratu images"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            device,
            queue,
            pipelines,
            format,
            index_buffer,
            sampler,
            image_layout,
            columns_layout,
        }
    }

    fn make_texture(
        &self,
        [width, height]: [u32; 2],
        (format, each): (wgpu::TextureFormat, u32),
        usage: wgpu::TextureUsages,
    ) -> Texture {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aratu image"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aratu image"),
            layout: &self.image_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Texture {
            texture,
            view,
            each,
            group,
        }
    }

    fn encode(
        &self,
        into: &wgpu::TextureView,
        clear: Rgba,
        draw: impl FnOnce(&mut PassRecorder<'_>),
    ) {
        let label = Some("aratu frame");
        let mut encoder =
            (self.device).create_command_encoder(&wgpu::CommandEncoderDescriptor { label });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: into,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear_color(clear)),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
        let pipelines = &self.pipelines;
        draw(&mut PassRecorder { pass, pipelines });
        self.queue.submit([encoder.finish()]);
    }
}

const fn blend_state(blend: Blend) -> wgpu::BlendState {
    let (src_factor, dst_factor) = match blend {
        Blend::Over => (wgpu::BlendFactor::One, wgpu::BlendFactor::OneMinusSrcAlpha),
        Blend::Erase => (wgpu::BlendFactor::Zero, wgpu::BlendFactor::OneMinusSrcAlpha),
        Blend::Keep => (wgpu::BlendFactor::Zero, wgpu::BlendFactor::SrcAlpha),
    };
    let part = wgpu::BlendComponent {
        src_factor,
        dst_factor,
        operation: wgpu::BlendOperation::Add,
    };
    wgpu::BlendState {
        color: part,
        alpha: part,
    }
}

fn pipelines(
    device: &wgpu::Device,
    image: &wgpu::BindGroupLayout,
    columns: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> [wgpu::RenderPipeline; Shader::ALL.len()] {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("aratu shaders"),
        source: wgpu::ShaderSource::Wgsl(SHADERS.into()),
    });
    let layout = |shader: Shader| {
        let image = shader.uses_texture().then_some(image);
        let columns = shader.uses_columns().then_some(columns);
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aratu slots"),
            bind_group_layouts: &[image, columns],
            immediate_size: size_of::<LayerConstants>() as u32,
        })
    };
    Shader::ALL.map(|shader| {
        let [vertex, fragment] = shader.entry_points();
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(vertex),
            layout: Some(&layout(shader)),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vertex),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fragment),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend_state(shader.blend())),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    })
}

impl aratu_render::Gpu for WgpuApi {
    type Error = Infallible;
    type Columns = Columns;
    type Texture = Texture;
    type Target = wgpu::TextureView;
    type Pass<'a> = PassRecorder<'a>;

    fn next_frame(&self) -> u64 {
        1
    }

    fn is_in_flight(&self, _: u64) -> bool {
        false
    }

    fn columns(&mut self, bytes: u64) -> Result<Columns, Infallible> {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aratu columns"),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let half = std::num::NonZeroU64::new(bytes / 2);
        let entries = [0, 1].map(|binding: u32| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: u64::from(binding) * bytes / 2,
                size: half,
            }),
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aratu columns"),
            layout: &self.columns_layout,
            entries: &entries,
        });
        Ok(Columns { buffer, group })
    }

    fn write(&mut self, columns: &Columns, at: u64, bytes: &[u8]) {
        self.queue.write_buffer(&columns.buffer, at, bytes);
    }

    fn stage_write(&mut self, columns: &Columns, at: u64, bytes: &[u8]) -> Result<(), Infallible> {
        self.write(columns, at, bytes);
        Ok(())
    }

    fn texture(&mut self, size: [u32; 2], texels: TexelFormat) -> Result<Texture, Infallible> {
        let (format, each) = match texels {
            TexelFormat::Mask => (wgpu::TextureFormat::R8Unorm, 1),
            TexelFormat::Color => (wgpu::TextureFormat::Rgba8Unorm, 4),
        };
        Ok(self.make_texture(size, (format, each), wgpu::TextureUsages::COPY_DST))
    }

    fn canvas(&mut self, size: [u32; 2]) -> Result<Texture, Infallible> {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        Ok(self.make_texture(size, (self.format, 4), usage))
    }

    fn upload_texels(
        &mut self,
        texture: &mut Texture,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), Infallible> {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: region.x,
                    y: region.y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            rows,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(region.width * texture.each),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: region.width,
                height: region.height,
                depth_or_array_layers: 1,
            },
        );
        Ok(())
    }

    fn stage_texels(
        &mut self,
        texture: &mut Texture,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), Infallible> {
        self.upload_texels(texture, region, rows)
    }

    fn draw_apart(
        &mut self,
        _: &wgpu::TextureView,
        canvas: &Texture,
        draw: impl FnOnce(&mut PassRecorder<'_>),
    ) -> Result<(), Infallible> {
        self.encode(&canvas.view, Rgba::TRANSPARENT, draw);
        Ok(())
    }

    fn render_pass(
        &mut self,
        target: &wgpu::TextureView,
        clear: Rgba,
        draw: impl FnOnce(&mut PassRecorder<'_>),
    ) -> Result<(), Infallible> {
        self.encode(target, clear, draw);
        Ok(())
    }
}

struct PassRecorder<'a> {
    pass: wgpu::RenderPass<'a>,
    pipelines: &'a [wgpu::RenderPipeline; Shader::ALL.len()],
}

impl aratu_render::Pass<WgpuApi> for PassRecorder<'_> {
    fn clip(&mut self, [x, y, width, height]: [u32; 4]) {
        self.pass.set_scissor_rect(x, y, width, height);
    }

    fn layer(&mut self, layer: &LayerConstants) {
        self.pass
            .set_immediates(0, bytemuck::bytes_of(&layer.flip_y()));
    }

    fn shader(&mut self, shader: Shader) {
        self.pass.set_pipeline(&self.pipelines[shader as usize]);
    }

    fn columns(&mut self, columns: &Columns) {
        self.pass.set_bind_group(1, &columns.group, &[]);
    }

    fn texture(&mut self, texture: &Texture) {
        self.pass.set_bind_group(0, &texture.group, &[]);
    }

    fn draw(&mut self, vertex: i32, corners: u32, ahead: u32) {
        self.pass.draw_indexed(0..corners, vertex, ahead..ahead + 1);
    }
}

/// Draws a scene from persistent buffers.
pub struct QuadRenderer(SceneRenderer<WgpuApi>);

impl QuadRenderer {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        Self(SceneRenderer::new(WgpuApi::new(gpu, format)))
    }

    /// Uploads what changed in the scene and marks it clean.
    pub fn sync(&mut self, scene: &mut Scene, viewport: Viewport) -> SyncStats {
        self.0.sync(scene, viewport)
    }

    /// Shows or hides the hole for a native view, from the next frame on.
    pub fn set_hole(&mut self, view: u32, open: bool) {
        self.0.set_hole(view, open);
    }

    /// Draws the scene from the last `sync` and returns the number of draw calls.
    pub fn render(&mut self, target: &wgpu::TextureView, clear: Rgba) -> u32 {
        let Ok(draw_calls) = self.0.draw(target, clear);
        draw_calls
    }

    /// Frees the GPU memory of the scene; the next `sync` uploads everything again.
    pub fn release(&mut self) {
        self.0.release();
    }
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
