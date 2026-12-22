use std::convert::Infallible;

use aratu_render::{LayerConstants, SceneRenderer, Shader, SyncStats, Texels, Viewport, triangles};
use aratu_scene::{AtlasRegion, Rgba, Scene};

use crate::Gpu;

/// The shared shaders, which are one module.
const SHADERS: &str = concat!(
    include_str!("../../aratu-render/src/shaders/layer.wgsl"),
    include_str!("../../aratu-render/src/shaders/shapes.wgsl"),
    include_str!("../../aratu-render/src/shaders/quad.wgsl"),
    include_str!("../../aratu-render/src/shaders/picture.wgsl"),
    include_str!("../../aratu-render/src/shaders/glyph.wgsl"),
);

/// A buffer with both columns of some slots, and what binds them.
struct Columns {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

struct Texture {
    texture: wgpu::Texture,
    each: u32,
    group: wgpu::BindGroup,
}

/// The API the renderer draws with. The queue keeps writes in order with frames by itself.
struct Api {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: [wgpu::RenderPipeline; Shader::ALL.len()],
    triangles: wgpu::Buffer,
    sampler: wgpu::Sampler,
    image_layout: wgpu::BindGroupLayout,
    columns_layout: wgpu::BindGroupLayout,
}

impl Api {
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

        let indices: Vec<u16> = triangles().collect();
        let indices: &[u8] = bytemuck::cast_slice(&indices);
        let triangles = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aratu triangles"),
            size: indices.len() as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&triangles, 0, indices);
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
            triangles,
            sampler,
            image_layout,
            columns_layout,
        }
    }
}

/// Takes away what is below by as much as is covered.
const TAKING_AWAY: wgpu::BlendState = {
    let part = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    };
    wgpu::BlendState {
        color: part,
        alpha: part,
    }
};

/// A pipeline for each shader.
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
    let layouts = [None, Some(image)].map(|image| {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aratu slots"),
            bind_group_layouts: &[image, Some(columns)],
            immediate_size: size_of::<LayerConstants>() as u32,
        })
    });
    Shader::ALL.map(|shader| {
        let [vertex, fragment] = shader.functions();
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(vertex),
            layout: Some(&layouts[usize::from(shader.samples())]),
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
                    blend: Some(match shader.takes_away() {
                        true => TAKING_AWAY,
                        false => wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    })
}

impl aratu_render::Gpu for Api {
    type Error = Infallible;
    type Columns = Columns;
    type Texture = Texture;
    type Target = wgpu::TextureView;
    type Pass<'a> = Pen<'a>;

    fn next(&self) -> u64 {
        1
    }

    fn uses(&self, _: u64) -> bool {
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

    fn write_next(&mut self, columns: &Columns, at: u64, bytes: &[u8]) -> Result<(), Infallible> {
        self.write(columns, at, bytes);
        Ok(())
    }

    fn texture(
        &mut self,
        [width, height]: [u32; 2],
        texels: Texels,
    ) -> Result<Texture, Infallible> {
        let (format, each) = match texels {
            Texels::Mask => (wgpu::TextureFormat::R8Unorm, 1),
            Texels::Color => (wgpu::TextureFormat::Rgba8Unorm, 4),
        };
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
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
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
        Ok(Texture {
            texture,
            each,
            group,
        })
    }

    fn fill(
        &mut self,
        texture: &mut Texture,
        region: AtlasRegion,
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

    fn pass(
        &mut self,
        target: &wgpu::TextureView,
        clear: Rgba,
        draw: impl FnOnce(&mut Pen<'_>),
    ) -> Result<(), Infallible> {
        let label = Some("aratu frame");
        let mut encoder =
            (self.device).create_command_encoder(&wgpu::CommandEncoderDescriptor { label });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label,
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
        pass.set_index_buffer(self.triangles.slice(..), wgpu::IndexFormat::Uint16);
        let pipelines = &self.pipelines;
        draw(&mut Pen { pass, pipelines });
        self.queue.submit([encoder.finish()]);
        Ok(())
    }
}

/// Records the draws of a frame.
struct Pen<'a> {
    pass: wgpu::RenderPass<'a>,
    pipelines: &'a [wgpu::RenderPipeline; Shader::ALL.len()],
}

impl aratu_render::Pass<Api> for Pen<'_> {
    fn clip(&mut self, [x, y, width, height]: [u32; 4]) {
        self.pass.set_scissor_rect(x, y, width, height);
    }

    fn layer(&mut self, layer: &LayerConstants) {
        self.pass
            .set_immediates(0, bytemuck::bytes_of(&layer.upwards()));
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

/// Draws a scene from persistent buffers, with a texture per image the pictures show.
pub struct QuadRenderer(SceneRenderer<Api>);

impl QuadRenderer {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        Self(SceneRenderer::new(Api::new(gpu, format)))
    }

    /// Takes in only what changed and leaves the scene clean.
    pub fn sync(&mut self, scene: &mut Scene, viewport: Viewport) -> SyncStats {
        self.0.sync(scene, viewport)
    }

    /// Has the box of a guest be a hole from the next frame on, or be nothing again.
    pub fn open(&mut self, guest: u32, open: bool) {
        self.0.open(guest, open);
    }

    /// Clears `target` and draws the scene from the last `sync`; returns the number of draw calls.
    pub fn render(&mut self, target: &wgpu::TextureView, clear: Rgba) -> u32 {
        let Ok(draw_calls) = self.0.draw(target, clear);
        draw_calls
    }

    /// Lets go of what the GPU holds for the scene; the next `sync` brings all of it back.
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
