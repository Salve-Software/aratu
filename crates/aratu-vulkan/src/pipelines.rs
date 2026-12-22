//! How each kind of instance is drawn, and the passes it is drawn in.

use std::sync::Arc;

use ash::vk;

use crate::columns::SLOT;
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

/// The three ways to draw a slot, on one layout, so that what is bound for one stays for the rest.
pub(crate) struct Pipelines {
    device: Arc<Device>,
    format: vk::Format,
    pub(crate) sampler: vk::Sampler,
    pub(crate) image: vk::DescriptorSetLayout,
    pub(crate) layout: vk::PipelineLayout,
    pub(crate) quad: vk::Pipeline,
    pub(crate) picture: vk::Pipeline,
    pub(crate) glyph: vk::Pipeline,
}

/// The style of a slot, by the shader's location, format and place in its sixteen bytes.
type Style<'a> = &'a [(u32, vk::Format, u32)];

const QUAD: Style<'static> = &[
    (1, vk::Format::R8G8B8A8_UNORM, 0),
    (2, vk::Format::R8G8B8A8_UNORM, 4),
    (3, vk::Format::R16G16B16A16_UINT, 8),
];
const PICTURE: Style<'static> = &[
    (1, vk::Format::R16G16B16A16_UINT, 0),
    (2, vk::Format::R16G16_UINT, 12),
];
const GLYPH: Style<'static> = &[
    (1, vk::Format::R16G16B16A16_UINT, 0),
    (2, vk::Format::R8G8B8A8_UNORM, 8),
];

impl Pipelines {
    /// Compiles everything a frame needs, for passes that draw in images of `format`.
    pub(crate) fn new(device: &Arc<Device>, format: vk::Format) -> Result<Self, Error> {
        let mut pipelines = Self {
            device: Arc::clone(device),
            format: vk::Format::UNDEFINED,
            sampler: vk::Sampler::null(),
            image: vk::DescriptorSetLayout::null(),
            layout: vk::PipelineLayout::null(),
            quad: vk::Pipeline::null(),
            picture: vk::Pipeline::null(),
            glyph: vk::Pipeline::null(),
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

        let sets = [pipelines.image];
        let constants = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX)
            .size(size_of::<LayerConstants>() as u32)];
        let info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&sets)
            .push_constant_ranges(&constants);
        // SAFETY: the set's layout was just made on this device.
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
        let spirv = |bytes: &[u8]| -> Vec<u32> {
            let words = bytes.chunks_exact(size_of::<u32>());
            words.map(bytemuck::pod_read_unaligned).collect()
        };
        self.quad = self.pipeline(
            &pass,
            &spirv(include_bytes!(concat!(env!("OUT_DIR"), "/quad.spv"))),
            QUAD,
        )?;
        self.picture = self.pipeline(
            &pass,
            &spirv(include_bytes!(concat!(env!("OUT_DIR"), "/picture.spv"))),
            PICTURE,
        )?;
        self.glyph = self.pipeline(
            &pass,
            &spirv(include_bytes!(concat!(env!("OUT_DIR"), "/glyph.spv"))),
            GLYPH,
        )?;
        self.format = format;
        Ok(())
    }

    fn drop_pipelines(&mut self) {
        self.format = vk::Format::UNDEFINED;
        for pipeline in [&mut self.quad, &mut self.picture, &mut self.glyph] {
            let gone = std::mem::replace(pipeline, vk::Pipeline::null());
            // SAFETY: the renderer waits for its frames before letting go of its pipelines, and
            // a null handle is ignored.
            unsafe { self.device.handle.destroy_pipeline(gone, None) };
        }
    }

    /// One instance of a strip of four vertices per slot, blended over what is below it.
    fn pipeline(
        &self,
        pass: &Pass,
        spirv: &[u32],
        style: Style<'_>,
    ) -> Result<vk::Pipeline, Error> {
        let handle = &self.device.handle;
        let info = vk::ShaderModuleCreateInfo::default().code(spirv);
        // SAFETY: the build script wrote valid SPIR-V.
        let module = unsafe { handle.create_shader_module(&info, None)? };
        let stages = [
            (vk::ShaderStageFlags::VERTEX, c"vs_main"),
            (vk::ShaderStageFlags::FRAGMENT, c"fs_main"),
        ]
        .map(|(stage, name)| {
            vk::PipelineShaderStageCreateInfo::default()
                .stage(stage)
                .module(module)
                .name(name)
        });
        let bindings = [0, 1].map(|binding| {
            vk::VertexInputBindingDescription::default()
                .binding(binding)
                .stride(SLOT as u32)
                .input_rate(vk::VertexInputRate::INSTANCE)
        });
        let attribute = |binding: u32, (location, format, offset): (u32, vk::Format, u32)| {
            vk::VertexInputAttributeDescription::default()
                .location(location)
                .binding(binding)
                .format(format)
                .offset(offset)
        };
        let rect = attribute(0, (0, vk::Format::R32G32B32A32_SFLOAT, 0));
        let attributes: Vec<_> = std::iter::once(rect)
            .chain(style.iter().map(|part| attribute(1, *part)))
            .collect();
        let input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attributes);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_STRIP);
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
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&samples)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic)
            .layout(self.layout)
            .render_pass(pass.handle);
        // SAFETY: what `info` points at outlives the call, and matches the shader's interface.
        let made =
            unsafe { handle.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) };
        // SAFETY: a pipeline does not use its module once it is made.
        unsafe { handle.destroy_shader_module(module, None) };
        match made {
            Ok(pipelines) => Ok(pipelines[0]),
            Err((_, error)) => Err(error.into()),
        }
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
            handle.destroy_sampler(self.sampler, None);
        }
    }
}
