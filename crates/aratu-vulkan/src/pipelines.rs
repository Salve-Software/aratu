//! How each kind of slot is drawn, and the passes it is drawn in.

use std::ffi::CStr;
use std::sync::Arc;

use aratu_render::Look;
use ash::vk;

use crate::gpu::{Device, Error};
use crate::quads::LayerConstants;

/// What is done with a color image from its clear to where it ends up.
pub(crate) struct Pass {
    device: Arc<Device>,
    pub(crate) handle: vk::RenderPass,
}

impl Pass {
    /// Clears an image of `format`, keeps what is drawn and leaves it in the layout `last`.
    pub(crate) fn new(
        device: &Arc<Device>,
        format: vk::Format,
        last: vk::ImageLayout,
    ) -> Result<Self, Error> {
        let attachments = [vk::AttachmentDescription::default()
            .format(format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(last)];
        let colors = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let subpasses = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&colors)];
        let output = vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT;
        let dependencies = [vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(output)
            .dst_stage_mask(output)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)];
        let info = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpasses)
            .dependencies(&dependencies);
        // SAFETY: what `info` points at outlives the call, and its indices are in range.
        let handle = unsafe { device.handle.create_render_pass(&info, None)? };
        Ok(Self {
            device: Arc::clone(device),
            handle,
        })
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        // SAFETY: who holds a pass waits for the frames drawn in it before letting it go.
        unsafe { self.device.handle.destroy_render_pass(self.handle, None) };
    }
}

/// What the driver compiled for one pipeline, to use again in the next.
struct Cache {
    device: Arc<Device>,
    handle: vk::PipelineCache,
}

impl Cache {
    fn new(device: &Arc<Device>) -> Result<Self, Error> {
        let info = vk::PipelineCacheCreateInfo::default();
        // SAFETY: the cache goes before the device, which it holds.
        let handle = unsafe { device.handle.create_pipeline_cache(&info, None)? };
        Ok(Self {
            device: Arc::clone(device),
            handle,
        })
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        // SAFETY: a pipeline does not use the cache once it is made.
        unsafe { (self.device.handle).destroy_pipeline_cache(self.handle, None) };
    }
}

/// The shaders of one file, which the build script made SPIR-V of.
struct Module {
    device: Arc<Device>,
    handle: vk::ShaderModule,
}

impl Module {
    fn new(device: &Arc<Device>, spirv: &[u8]) -> Result<Self, Error> {
        let words = spirv.chunks_exact(size_of::<u32>());
        let words: Vec<u32> = words.map(bytemuck::pod_read_unaligned).collect();
        let info = vk::ShaderModuleCreateInfo::default().code(&words);
        // SAFETY: the build script wrote valid SPIR-V, and the module goes before the device.
        let handle = unsafe { device.handle.create_shader_module(&info, None)? };
        Ok(Self {
            device: Arc::clone(device),
            handle,
        })
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: a pipeline does not use its module once it is made.
        unsafe { (self.device.handle).destroy_shader_module(self.handle, None) };
    }
}

/// The shaders of boxes, of pictures and of glyphs, in this order.
const MODULES: [&[u8]; 3] = [
    include_bytes!(concat!(env!("OUT_DIR"), "/quad.spv")),
    include_bytes!(concat!(env!("OUT_DIR"), "/picture.spv")),
    include_bytes!(concat!(env!("OUT_DIR"), "/glyph.spv")),
];
/// The module of each pipeline and its entry points: the looks of whole boxes, two of cut ones,
/// pictures and glyphs.
const SHADERS: [(usize, [&CStr; 2]); 7] = [
    (0, [c"vs_plain", c"fs_plain"]),
    (0, [c"vs_box", c"fs_rich"]),
    (0, [c"vs_box", c"fs_whole"]),
    (0, [c"vs_cut", c"fs_rich"]),
    (0, [c"vs_cut", c"fs_whole"]),
    (1, [c"vs_main", c"fs_main"]),
    (2, [c"vs_main", c"fs_main"]),
];
/// How far after the pipeline of a look is the one of the same look for cut boxes.
const CUT: usize = 2;
const PICTURES: usize = 5;
const GLYPHS: usize = 6;

/// The ways to draw a slot, on one layout, so that what is bound for one stays for the rest.
pub(crate) struct Pipelines {
    device: Arc<Device>,
    format: vk::Format,
    pub(crate) sampler: vk::Sampler,
    pub(crate) image: vk::DescriptorSetLayout,
    pub(crate) columns: vk::DescriptorSetLayout,
    pub(crate) layout: vk::PipelineLayout,
    made: Vec<vk::Pipeline>,
}

impl Pipelines {
    /// Compiles everything a frame needs, for passes that draw in images of `format`.
    pub(crate) fn new(device: &Arc<Device>, format: vk::Format) -> Result<Self, Error> {
        let mut pipelines = Self {
            device: Arc::clone(device),
            format: vk::Format::UNDEFINED,
            sampler: vk::Sampler::null(),
            image: vk::DescriptorSetLayout::null(),
            columns: vk::DescriptorSetLayout::null(),
            layout: vk::PipelineLayout::null(),
            made: Vec::new(),
        };
        let handle = &device.handle;
        let clamp = vk::SamplerAddressMode::CLAMP_TO_EDGE;
        let info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(clamp)
            .address_mode_v(clamp)
            .address_mode_w(clamp);
        // SAFETY: `pipelines` destroys the sampler, before the device it holds.
        pipelines.sampler = unsafe { handle.create_sampler(&info, None)? };

        let samplers = [pipelines.sampler];
        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
                .immutable_samplers(&samplers),
        ];
        let info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        // SAFETY: the sampler is alive, and lives as long as the layout.
        pipelines.image = unsafe { handle.create_descriptor_set_layout(&info, None)? };

        let bindings = [0, 1].map(|binding| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX)
        });
        let info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        // SAFETY: `pipelines` destroys the layout, before the device it holds.
        pipelines.columns = unsafe { handle.create_descriptor_set_layout(&info, None)? };

        let sets = [pipelines.image, pipelines.columns];
        let constants = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX)
            .size(size_of::<LayerConstants>() as u32)];
        let info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&sets)
            .push_constant_ranges(&constants);
        // SAFETY: the layouts of the sets were just made on this device.
        pipelines.layout = unsafe { handle.create_pipeline_layout(&info, None)? };
        pipelines.draw_in(format)?;
        Ok(pipelines)
    }

    /// Makes the pipelines for passes that draw in images of `format`, if they are for others.
    pub(crate) fn draw_in(&mut self, format: vk::Format) -> Result<(), Error> {
        if self.format == format {
            return Ok(());
        }
        self.drop_pipelines();
        let layout = vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL;
        let pass = Pass::new(&self.device, format, layout)?;
        self.make(&pass)?;
        self.format = format;
        Ok(())
    }

    /// What draws boxes with a look, whole or without the part that others hide.
    pub(crate) fn boxes(&self, look: Look, is_cut: bool) -> vk::Pipeline {
        self.made[look as usize + if is_cut { CUT } else { 0 }]
    }

    pub(crate) fn pictures(&self) -> vk::Pipeline {
        self.made[PICTURES]
    }

    pub(crate) fn glyphs(&self) -> vk::Pipeline {
        self.made[GLYPHS]
    }

    fn drop_pipelines(&mut self) {
        self.format = vk::Format::UNDEFINED;
        for gone in self.made.drain(..) {
            // SAFETY: the renderer waits for its frames before letting go of its pipelines, and
            // a null handle is ignored.
            unsafe { self.device.handle.destroy_pipeline(gone, None) };
        }
    }

    /// All of them at once: each draws triangles whose corners it reads itself, blended over what
    /// is below.
    fn make(&mut self, pass: &Pass) -> Result<(), Error> {
        let cache = Cache::new(&self.device)?;
        let mut modules = Vec::with_capacity(MODULES.len());
        for spirv in MODULES {
            modules.push(Module::new(&self.device, spirv)?);
        }
        let stages = SHADERS.map(|(module, [vertex, fragment])| {
            let stage = |stage, name| {
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(stage)
                    .module(modules[module].handle)
                    .name(name)
            };
            [
                stage(vk::ShaderStageFlags::VERTEX, vertex),
                stage(vk::ShaderStageFlags::FRAGMENT, fragment),
            ]
        });
        let input = vk::PipelineVertexInputStateCreateInfo::default();
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .line_width(1.0);
        let samples = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let (one, rest) = (vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA);
        let blends = [vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(one)
            .dst_color_blend_factor(rest)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(one)
            .dst_alpha_blend_factor(rest)
            .alpha_blend_op(vk::BlendOp::ADD)
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blends);
        let set_later = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&set_later);
        let infos = stages.each_ref().map(|stages| {
            vk::GraphicsPipelineCreateInfo::default()
                .stages(stages)
                .vertex_input_state(&input)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .rasterization_state(&raster)
                .multisample_state(&samples)
                .color_blend_state(&blend)
                .dynamic_state(&dynamic)
                .layout(self.layout)
                .render_pass(pass.handle)
        });
        let device = &self.device.handle;
        // SAFETY: what `infos` point at outlives the call, and matches the shaders' interfaces.
        let made = unsafe { device.create_graphics_pipelines(cache.handle, &infos, None) };
        let (made, failure) =
            made.map_or_else(|(made, error)| (made, Some(error)), |made| (made, None));
        self.made = made;
        failure.map_or(Ok(()), |error| Err(error.into()))
    }
}

impl Drop for Pipelines {
    fn drop(&mut self) {
        self.drop_pipelines();
        let handle = &self.device.handle;
        // SAFETY: the pipelines and the sets made with these are gone, and null ones are ignored.
        unsafe {
            handle.destroy_pipeline_layout(self.layout, None);
            handle.destroy_descriptor_set_layout(self.image, None);
            handle.destroy_descriptor_set_layout(self.columns, None);
            handle.destroy_sampler(self.sampler, None);
        }
    }
}
