use std::ffi::CString;
use std::sync::Arc;

use aratu_render::{Blend, LayerConstants, Shader};
use ash::vk;

use crate::gpu::{Device, Error};

pub(crate) struct RenderPass {
    device: Arc<Device>,
    pub(crate) handle: vk::RenderPass,
}

impl RenderPass {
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

impl Drop for RenderPass {
    fn drop(&mut self) {
        // SAFETY: who holds a pass waits for the frames drawn in it before letting it go.
        unsafe { self.device.handle.destroy_render_pass(self.handle, None) };
    }
}

struct PipelineCache {
    device: Arc<Device>,
    handle: vk::PipelineCache,
}

impl PipelineCache {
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

impl Drop for PipelineCache {
    fn drop(&mut self) {
        // SAFETY: a pipeline does not use the cache once it is made.
        unsafe { (self.device.handle).destroy_pipeline_cache(self.handle, None) };
    }
}

struct ShaderModule {
    device: Arc<Device>,
    handle: vk::ShaderModule,
}

impl ShaderModule {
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

impl Drop for ShaderModule {
    fn drop(&mut self) {
        // SAFETY: a pipeline does not use its module once it is made.
        unsafe { (self.device.handle).destroy_shader_module(self.handle, None) };
    }
}

pub(crate) const LAYER_STAGES: vk::ShaderStageFlags = vk::ShaderStageFlags::from_raw(
    vk::ShaderStageFlags::VERTEX.as_raw() | vk::ShaderStageFlags::FRAGMENT.as_raw(),
);

const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shaders.spv"));

pub(crate) struct Pipelines {
    device: Arc<Device>,
    pub(crate) pass: RenderPass,
    pub(crate) sampler: vk::Sampler,
    pub(crate) image: vk::DescriptorSetLayout,
    pub(crate) columns: vk::DescriptorSetLayout,
    pub(crate) layout: vk::PipelineLayout,
    made: Vec<vk::Pipeline>,
}

impl Pipelines {
    pub(crate) fn new(device: &Arc<Device>, format: vk::Format) -> Result<Self, Error> {
        let drawn = vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL;
        let mut pipelines = Self {
            device: Arc::clone(device),
            pass: RenderPass::new(device, format, drawn)?,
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
            .stage_flags(LAYER_STAGES)
            .size(size_of::<LayerConstants>() as u32)];
        let info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&sets)
            .push_constant_ranges(&constants);
        // SAFETY: the layouts of the sets were just made on this device.
        pipelines.layout = unsafe { handle.create_pipeline_layout(&info, None)? };
        pipelines.make()?;
        Ok(pipelines)
    }

    pub(crate) fn of(&self, shader: Shader) -> vk::Pipeline {
        self.made[shader as usize]
    }

    fn make(&mut self) -> Result<(), Error> {
        let cache = PipelineCache::new(&self.device)?;
        let module = ShaderModule::new(&self.device, SPIRV)?;
        let names = Shader::ALL.map(|shader| {
            (shader.entry_points()).map(|name| CString::new(name).expect("a name has no zeros"))
        });
        let stages = names.each_ref().map(|[vertex, fragment]| {
            let stage = |stage, name| {
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(stage)
                    .module(module.handle)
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
        let blends = [Blend::Over, Blend::Erase, Blend::Keep].map(|blend| {
            let (own, below) = match blend {
                Blend::Over => (vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA),
                Blend::Erase => (vk::BlendFactor::ZERO, vk::BlendFactor::ONE_MINUS_SRC_ALPHA),
                Blend::Keep => (vk::BlendFactor::ZERO, vk::BlendFactor::SRC_ALPHA),
            };
            [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(true)
                .src_color_blend_factor(own)
                .dst_color_blend_factor(below)
                .color_blend_op(vk::BlendOp::ADD)
                .src_alpha_blend_factor(own)
                .dst_alpha_blend_factor(below)
                .alpha_blend_op(vk::BlendOp::ADD)
                .color_write_mask(vk::ColorComponentFlags::RGBA)]
        });
        let blends = blends
            .each_ref()
            .map(|blends| vk::PipelineColorBlendStateCreateInfo::default().attachments(blends));
        let set_later = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&set_later);
        let infos = Shader::ALL.map(|shader| {
            vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages[shader as usize])
                .vertex_input_state(&input)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .rasterization_state(&raster)
                .multisample_state(&samples)
                .color_blend_state(&blends[shader.blend() as usize])
                .dynamic_state(&dynamic)
                .layout(self.layout)
                .render_pass(self.pass.handle)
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
        let handle = &self.device.handle;
        // SAFETY: the renderer waits for its frames before letting go of its pipelines, the sets
        // made with the layouts are gone, and null handles are ignored.
        unsafe {
            for pipeline in &self.made {
                handle.destroy_pipeline(*pipeline, None);
            }
            handle.destroy_pipeline_layout(self.layout, None);
            handle.destroy_descriptor_set_layout(self.image, None);
            handle.destroy_descriptor_set_layout(self.columns, None);
            handle.destroy_sampler(self.sampler, None);
        }
    }
}
