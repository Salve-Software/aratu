use std::num::NonZeroU64;
use std::ops::Range;
use std::time::Instant;

use aratu_render::{Look, Looks, Start, SyncStats, Viewport, draws, triangles};
use aratu_scene::{Atlas, Image, Images, PictureRun, Placement, Rect, Rgba, Scene, Store, Track};
use bytemuck::{Pod, Zeroable};

use crate::Gpu;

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

const UNIFORM_SIZE: u64 = size_of::<LayerUniform>() as u64;
/// Bytes of a slot in either column.
const SLOT: u64 = size_of::<Rect>() as u64;
const MIN_SLOTS: usize = 16;
const MIN_LAYERS: usize = 8;

/// A shader, after the shapes it shares with others.
macro_rules! shader {
    ($file:literal) => {
        wgpu::ShaderModuleDescriptor {
            label: Some($file),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(concat!(
                include_str!("layer.wgsl"),
                include_str!("../../aratu-render/src/shaders/shapes.wgsl"),
                include_str!(concat!("../../aratu-render/src/shaders/", $file))
            ))),
        }
    };
}

/// The two columns of a `Store` on the GPU, and what binds them.
struct GpuStore {
    rects: wgpu::Buffer,
    styles: wgpu::Buffer,
    columns: wgpu::BindGroup,
    capacity: usize,
    slots: u32,
}

impl GpuStore {
    fn sync<S: Pod + Default + PartialEq>(
        slot: &mut Option<Self>,
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        store: &mut Store<S>,
        stats: &mut SyncStats,
    ) {
        const {
            assert!(
                size_of::<S>() as u64 == SLOT,
                "a slot is as long in both columns"
            )
        };
        if store.slots() == 0 {
            *slot = None;
            return;
        }
        if slot
            .as_ref()
            .is_none_or(|target| store.slots() > target.capacity)
        {
            let capacity = store.slots().next_power_of_two().max(MIN_SLOTS);
            let column = |label| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(label),
                    size: capacity as u64 * SLOT,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            };
            let [rects, styles] = ["aratu rects", "aratu styles"].map(column);
            let entries = [(0, &rects), (1, &styles)].map(|(binding, column)| {
                let resource = column.as_entire_binding();
                wgpu::BindGroupEntry { binding, resource }
            });
            let columns = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("aratu columns"),
                layout,
                entries: &entries,
            });
            *slot = Some(Self {
                rects,
                styles,
                columns,
                capacity,
                slots: 0,
            });
            store.invalidate();
        }
        let Some(target) = slot else {
            return;
        };
        target.slots = store.slots() as u32;
        store.flush_rects(|first, rects| {
            let bytes: &[u8] = bytemuck::cast_slice(rects);
            gpu.queue
                .write_buffer(&target.rects, first as u64 * SLOT, bytes);
            stats.add(bytes.len() as u64);
        });
        store.flush_styles(|first, styles| {
            let bytes: &[u8] = bytemuck::cast_slice(styles);
            gpu.queue
                .write_buffer(&target.styles, first as u64 * SLOT, bytes);
            stats.add(bytes.len() as u64);
        });
    }

    /// Draws slots, each whole or in the four quads that are left around what one ahead hides, and
    /// returns how many draw calls it took.
    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, slots: Range<u32>, ahead: u32) -> u32 {
        pass.set_bind_group(1, &self.columns, &[]);
        let quads = if ahead > 0 { 4 } else { 1 };
        let mut draw_calls = 0;
        for (vertex, indices) in draws(slots, quads) {
            pass.draw_indexed(0..indices, vertex, ahead..ahead + 1);
            draw_calls += 1;
        }
        draw_calls
    }
}

#[derive(Default)]
struct GpuLayer {
    quads: Option<GpuStore>,
    looks: Looks,
    pictures: Option<GpuStore>,
    runs: Vec<PictureRun>,
    glyphs: Option<GpuStore>,
    place: Placement,
    track: Option<Track>,
}

/// An image's texture, for the generation of its slot, and what binds it to the picture pipeline.
struct GpuImage {
    generation: u32,
    bind_group: wgpu::BindGroup,
}

struct GpuAtlas {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    size: (u32, u32),
    generation: u32,
}

/// Draws a scene from persistent buffers, with a texture per image the pictures show.
pub struct QuadRenderer {
    box_pipelines: [wgpu::RenderPipeline; Look::ALL.len()],
    cut_pipelines: [wgpu::RenderPipeline; 2],
    picture_pipeline: wgpu::RenderPipeline,
    glyph_pipeline: wgpu::RenderPipeline,
    images: Vec<Option<GpuImage>>,
    removals: u64,
    triangles: wgpu::Buffer,
    layer_layout: wgpu::BindGroupLayout,
    columns_layout: wgpu::BindGroupLayout,
    atlas_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    uniform_stride: u64,
    uniform_capacity: usize,
    layers: Vec<GpuLayer>,
    order: Vec<usize>,
    atlas: Option<GpuAtlas>,
    viewport: Option<Viewport>,
}

impl QuadRenderer {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Self {
        let device = &gpu.device;

        let layer_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
        let column = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: NonZeroU64::new(SLOT),
            },
            count: None,
        };
        let columns_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aratu columns"),
            entries: &[column(0), column(1)],
        });
        let atlas_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aratu atlas"),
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

        let pipeline = |label,
                        shader: &wgpu::ShaderModule,
                        [vertex, fragment]: [&str; 2],
                        groups: &[Option<&wgpu::BindGroupLayout>]| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some(vertex),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let groups = [&layer_layout, &columns_layout, &atlas_layout].map(Some);
        let shader = device.create_shader_module(shader!("quad.wgsl"));
        let boxes = |names| pipeline("aratu quads", &shader, names, &groups[..2]);
        let box_pipelines = Look::ALL.map(|look| {
            boxes(match look {
                Look::Plain => ["vs_plain", "fs_plain"],
                Look::Rich => ["vs_box", "fs_rich"],
                Look::Whole => ["vs_box", "fs_whole"],
            })
        });
        let cut_pipelines = [["vs_cut", "fs_rich"], ["vs_cut", "fs_whole"]].map(boxes);
        let main = ["vs_main", "fs_main"];
        let shader = device.create_shader_module(shader!("picture.wgsl"));
        let picture_pipeline = pipeline("aratu pictures", &shader, main, &groups);
        let shader = device.create_shader_module(shader!("glyph.wgsl"));
        let glyph_pipeline = pipeline("aratu glyphs", &shader, main, &groups);

        let indices: Vec<u16> = triangles().collect();
        let indices: &[u8] = bytemuck::cast_slice(&indices);
        let triangles = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aratu triangles"),
            size: indices.len() as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&triangles, 0, indices);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("aratu atlas"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let uniform_stride = UNIFORM_SIZE.next_multiple_of(alignment);
        let (uniforms, bind_group) =
            create_uniforms(gpu, &layer_layout, uniform_stride, MIN_LAYERS);

        Self {
            box_pipelines,
            cut_pipelines,
            picture_pipeline,
            glyph_pipeline,
            images: Vec::new(),
            removals: 0,
            triangles,
            layer_layout,
            columns_layout,
            atlas_layout,
            sampler,
            uniforms,
            bind_group,
            uniform_stride,
            uniform_capacity: MIN_LAYERS,
            layers: Vec::new(),
            order: Vec::new(),
            atlas: None,
            viewport: None,
        }
    }

    /// Sends to the GPU only the pages that changed and leaves the scene clean.
    pub fn sync(&mut self, gpu: &Gpu, scene: &mut Scene, viewport: Viewport) -> SyncStats {
        let now = Instant::now();
        let mut stats = SyncStats::default();

        let mut rewrite_uniforms = self.viewport != Some(viewport);
        self.viewport = Some(viewport);

        let layer_count = scene.layers().len();
        if layer_count > self.uniform_capacity {
            self.uniform_capacity = layer_count.next_power_of_two();
            (self.uniforms, self.bind_group) = create_uniforms(
                gpu,
                &self.layer_layout,
                self.uniform_stride,
                self.uniform_capacity,
            );
            rewrite_uniforms = true;
        }

        scene.take_reorder();
        self.order.clear();
        self.order.extend(scene.order().iter().map(|id| id.index()));
        let mut pictures_changed = scene.images.removals() != self.removals;
        for (index, layer) in scene.layers_mut().iter_mut().enumerate() {
            if index == self.layers.len() {
                self.layers.push(GpuLayer::default());
                layer.invalidate();
            }
            let (target, layout) = (&mut self.layers[index], &self.columns_layout);
            target.looks.sync(&layer.quads, viewport);
            GpuStore::sync(&mut target.quads, gpu, layout, &mut layer.quads, &mut stats);
            if layer.pictures.is_dirty() {
                layer.pictures.runs(&mut target.runs);
                pictures_changed = true;
            }
            let pictures = &mut layer.pictures;
            GpuStore::sync(&mut target.pictures, gpu, layout, pictures, &mut stats);
            GpuStore::sync(
                &mut target.glyphs,
                gpu,
                layout,
                &mut layer.glyphs,
                &mut stats,
            );
            let left_track = layer.take_track_change();
            if left_track {
                target.track = layer.track().cloned();
            }
            layer.advance(now);
            target.place.clip = layer.clip();
            layer.take_clip_change();
            if layer.take_offset_change() || rewrite_uniforms || left_track {
                target.place = layer.placement();
                if target.track.is_none() {
                    let offset = index as u64 * self.uniform_stride;
                    write_uniform(gpu, &self.uniforms, offset, viewport, &target.place);
                    stats.add(UNIFORM_SIZE);
                }
            }
        }

        if pictures_changed {
            self.sync_images(gpu, &scene.images, &mut stats);
        }
        self.sync_atlas(gpu, &mut scene.atlas, &mut stats);
        stats
    }

    /// Drops the textures of removed images and makes one for each image a picture shows.
    fn sync_images(&mut self, gpu: &Gpu, images: &Images, stats: &mut SyncStats) {
        if images.removals() != self.removals {
            self.removals = images.removals();
            for (slot, made) in self.images.iter_mut().enumerate() {
                let current = images.slot(slot as u32).map(|(generation, _)| generation);
                if made.as_ref().map(|made| made.generation) != current {
                    *made = None;
                }
            }
        }
        for index in 0..self.layers.len() {
            for at in 0..self.layers[index].runs.len() {
                let image = self.layers[index].runs[at].image;
                let slot = image as usize;
                let Some((generation, pixels)) = images.slot(image) else {
                    continue;
                };
                if slot >= self.images.len() {
                    self.images.resize_with(slot + 1, || None);
                }
                if self.images[slot]
                    .as_ref()
                    .is_some_and(|made| made.generation == generation)
                {
                    continue;
                }
                let bind_group = self.upload(gpu, pixels);
                self.images[slot] = Some(GpuImage {
                    generation,
                    bind_group,
                });
                stats.add(pixels.pixels().len() as u64);
            }
        }
    }

    fn upload(&self, gpu: &Gpu, image: &Image) -> wgpu::BindGroup {
        let size = wgpu::Extent3d {
            width: image.width(),
            height: image.height(),
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aratu image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            image.pixels(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width() * 4),
                rows_per_image: None,
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aratu image"),
            layout: &self.atlas_layout,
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
        })
    }

    fn sync_atlas(&mut self, gpu: &Gpu, atlas: &mut Atlas, stats: &mut SyncStats) {
        if atlas.is_empty() {
            return;
        }
        let (size, generation) = (atlas.size(), atlas.generation());
        let (width, height) = size;
        if self
            .atlas
            .as_ref()
            .is_none_or(|current| (current.size, current.generation) != (size, generation))
        {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("aratu atlas"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("aratu atlas"),
                layout: &self.atlas_layout,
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
            self.atlas = Some(GpuAtlas {
                texture,
                bind_group,
                size,
                generation,
            });
            atlas.invalidate();
        }
        let (Some(region), Some(target)) = (atlas.take_dirty(), &self.atlas) else {
            return;
        };
        let first = (region.y * width + region.x) as usize;
        let last = ((region.y + region.height - 1) * width + region.x + region.width) as usize;
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &target.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: region.x,
                    y: region.y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.pixels()[first..last],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: region.width,
                height: region.height,
                depth_or_array_layers: 1,
            },
        );
        stats.add(u64::from(region.width * region.height));
    }

    /// The drawing area of the last `sync`.
    pub fn viewport(&self) -> Option<Viewport> {
        self.viewport
    }

    /// Whether some layer was still on its way along a track in the last frame drawn.
    pub fn is_playing(&self) -> bool {
        self.layers.iter().any(|layer| layer.track.is_some())
    }

    /// Takes the layers that follow tracks to where they are at an instant.
    fn advance(&mut self, gpu: &Gpu, now: Instant) {
        let Some(viewport) = self.viewport else {
            return;
        };
        for (index, layer) in self.layers.iter_mut().enumerate() {
            let Some(track) = &layer.track else { continue };
            layer.place = track.at(now);
            if now >= track.end() {
                layer.track = None;
            }
            let offset = index as u64 * self.uniform_stride;
            write_uniform(gpu, &self.uniforms, offset, viewport, &layer.place);
        }
    }

    /// Clears `target` and draws the scene from the last `sync`; returns the number of draw calls.
    pub fn render(&mut self, gpu: &Gpu, target: &wgpu::TextureView, clear: Rgba) -> u32 {
        self.advance(gpu, Instant::now());
        let start = self.viewport.map(|viewport| {
            let layers = self.order.iter().map(|index| &self.layers[*index]);
            Start::find(
                viewport,
                clear,
                layers.map(|layer| (&layer.looks, &layer.place)),
            )
        });
        let clear = start.map_or(clear, |start| start.clear);
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aratu frame"),
            });
        let draw_calls = {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aratu scene"),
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
            start.map_or(0, |start| self.draw(&mut pass, start))
        };
        gpu.queue.submit([encoder.finish()]);
        draw_calls
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, start: Start) -> u32 {
        let Some(bounds) = self.viewport else {
            return 0;
        };
        let whole = [0, 0, bounds.width, bounds.height];
        pass.set_index_buffer(self.triangles.slice(..), wgpu::IndexFormat::Uint16);
        let mut scissor = whole;
        let mut draw_calls = 0;
        for (at, &index) in self.order.iter().enumerate().skip(start.layer) {
            let layer = &self.layers[index];
            let Placement { opacity, clip, .. } = layer.place;
            if opacity <= 0.0 {
                continue;
            }
            let Some(wanted) = clip.map_or(Some(whole), |clip| bounds.scissor(clip)) else {
                continue;
            };
            if wanted != scissor {
                scissor = wanted;
                let [x, y, width, height] = wanted;
                pass.set_scissor_rect(x, y, width, height);
            }
            let uniform_offset = (index as u64 * self.uniform_stride) as u32;
            if let Some(quads) = &layer.quads {
                pass.set_bind_group(0, &self.bind_group, &[uniform_offset]);
                let sight = bounds.sight(wanted, &layer.place);
                let from = start.slot(at);
                (layer.looks).runs(from, sight, &layer.place, |look, ahead, slots| {
                    pass.set_pipeline(match (look, ahead) {
                        (Look::Rich, 1..) => &self.cut_pipelines[0],
                        (Look::Whole, 1..) => &self.cut_pipelines[1],
                        _ => &self.box_pipelines[look as usize],
                    });
                    draw_calls += quads.draw(pass, slots, ahead);
                });
            }
            if let Some(pictures) = &layer.pictures {
                let mut bound = false;
                for run in &layer.runs {
                    let Some(Some(image)) = self.images.get(run.image as usize) else {
                        continue;
                    };
                    if !bound {
                        pass.set_pipeline(&self.picture_pipeline);
                        pass.set_bind_group(0, &self.bind_group, &[uniform_offset]);
                        bound = true;
                    }
                    pass.set_bind_group(2, &image.bind_group, &[]);
                    let first = run.first as u32;
                    draw_calls += pictures.draw(pass, first..first + run.count as u32, 0);
                }
            }
            if let (Some(glyphs), Some(atlas)) = (&layer.glyphs, &self.atlas) {
                pass.set_pipeline(&self.glyph_pipeline);
                pass.set_bind_group(0, &self.bind_group, &[uniform_offset]);
                pass.set_bind_group(2, &atlas.bind_group, &[]);
                draw_calls += glyphs.draw(pass, 0..glyphs.slots, 0);
            }
        }
        draw_calls
    }
}

fn write_uniform(
    gpu: &Gpu,
    uniforms: &wgpu::Buffer,
    offset: u64,
    viewport: Viewport,
    place: &Placement,
) {
    let [width, height] = [viewport.width, viewport.height].map(|side| side as f32);
    let transform = place.transform;
    let uniform = LayerUniform {
        scale: [2.0 * viewport.scale / width, -2.0 * viewport.scale / height],
        offset: place.offset,
        pixel: 1.0 / (viewport.scale * transform.scale()).max(f32::MIN_POSITIVE),
        opacity: place.opacity,
        translate: transform.translate,
        matrix: transform.matrix,
    };
    let bytes = bytemuck::bytes_of(&uniform);
    gpu.queue.write_buffer(uniforms, offset, bytes);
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
