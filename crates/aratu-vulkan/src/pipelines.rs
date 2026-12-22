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

/// The ways to draw a slot, on one layout, so that what is bound for one stays for the rest.
pub(crate) struct Pipelines {
    device: Arc<Device>,
    format: vk::Format,
    pub(crate) sampler: vk::Sampler,
    pub(crate) image: vk::DescriptorSetLayout,
    pub(crate) columns: vk::DescriptorSetLayout,
    pub(crate) layout: vk::PipelineLayout,
    boxes: [[vk::Pipeline; Look::ALL.len()]; 2],
    pub(crate) picture: vk::Pipeline,
    pub(crate) glyph: vk::Pipeline,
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
            boxes: [[vk::Pipeline::null(); Look::ALL.len()]; 2],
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
        let spirv = |bytes: &[u8]| -> Vec<u32> {
            let words = bytes.chunks_exact(size_of::<u32>());
            words.map(bytemuck::pod_read_unaligned).collect()
        };
        let main = [c"vs_main", c"fs_main"];
        let quad = spirv(include_bytes!(concat!(env!("OUT_DIR"), "/quad.spv")));
        let kinds = [
            (false, Look::Plain, [c"vs_plain", c"fs_plain"]),
            (false, Look::Rich, [c"vs_box", c"fs_rich"]),
            (false, Look::Whole, [c"vs_box", c"fs_whole"]),
            (true, Look::Rich, [c"vs_cut", c"fs_rich"]),
            (true, Look::Whole, [c"vs_cut", c"fs_whole"]),
        ];
        for (is_cut, look, names) in kinds {
            let made = self.pipeline(&pass, &quad, names)?;
            self.boxes[usize::from(is_cut)][look as usize] = made;
        }
        let picture = spirv(include_bytes!(concat!(env!("OUT_DIR"), "/picture.spv")));
        self.picture = self.pipeline(&pass, &picture, main)?;
        let glyph = spirv(include_bytes!(concat!(env!("OUT_DIR"), "/glyph.spv")));
        self.glyph = self.pipeline(&pass, &glyph, main)?;
        self.format = format;
        Ok(())
    }

    /// What draws boxes with a look, whole or without the part that others hide.
    pub(crate) fn boxes(&self, look: Look, is_cut: bool) -> vk::Pipeline {
        self.boxes[usize::from(is_cut)][look as usize]
    }

    fn drop_pipelines(&mut self) {
        self.format = vk::Format::UNDEFINED;
        let others = [&mut self.picture, &mut self.glyph];
        for pipeline in self.boxes.iter_mut().flatten().chain(others) {
            let gone = std::mem::replace(pipeline, vk::Pipeline::null());
            // SAFETY: the renderer waits for its frames before letting go of its pipelines, and
            // a null handle is ignored.
            unsafe { self.device.handle.destroy_pipeline(gone, None) };
        }
    }

    /// Draws the triangles of slots that its shader reads itself, blended over what is below.
    fn pipeline(
        &self,
        pass: &Pass,
        spirv: &[u32],
        [vertex, fragment]: [&CStr; 2],
    ) -> Result<vk::Pipeline, Error> {
        let handle = &self.device.handle;
        let info = vk::ShaderModuleCreateInfo::default().code(spirv);
        // SAFETY: the build script wrote valid SPIR-V.
        let module = unsafe { handle.create_shader_module(&info, None)? };
        let stages = [
            (vk::ShaderStageFlags::VERTEX, vertex),
            (vk::ShaderStageFlags::FRAGMENT, fragment),
        ]
        .map(|(stage, name)| {
            vk::PipelineShaderStageCreateInfo::default()
                .stage(stage)
                .module(module)
                .name(name)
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
            handle.destroy_descriptor_set_layout(self.columns, None);
            handle.destroy_sampler(self.sampler, None);
        }
    }
}
