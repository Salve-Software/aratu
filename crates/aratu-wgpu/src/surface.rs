use crate::{Error, Gpu};

pub struct RenderSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

/// Resultado de pedir o próximo frame: desenhar, pedir de novo ou esperar o próximo evento.
pub enum Acquired {
    Frame(Frame),
    Retry,
    Skip,
}

pub struct Frame {
    texture: wgpu::SurfaceTexture,
    pub view: wgpu::TextureView,
}

impl Frame {
    pub fn present(self, gpu: &Gpu) {
        gpu.queue.present(self.texture);
    }
}

impl RenderSurface {
    pub fn create(
        gpu: &Gpu,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, Error> {
        let surface = gpu.instance.create_surface(target)?;
        Self::configure_new(gpu, surface, width, height)
    }

    pub(crate) fn configure_new(
        gpu: &Gpu,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self, Error> {
        let mut config = surface
            .get_default_config(&gpu.adapter, width.max(1), height.max(1))
            .ok_or(Error::Incompatible)?;

        let formats = surface.get_capabilities(&gpu.adapter).formats;
        if let Some(format) = formats.into_iter().find(|format| !format.has_srgb_suffix()) {
            config.format = format;
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;

        surface.configure(&gpu.device, &config);
        Ok(Self { surface, config })
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.size() {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&gpu.device, &self.config);
    }

    pub fn acquire(&mut self, gpu: &Gpu) -> Acquired {
        use wgpu::CurrentSurfaceTexture as Current;

        match self.surface.get_current_texture() {
            Current::Success(texture) | Current::Suboptimal(texture) => {
                let view = texture
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                Acquired::Frame(Frame { texture, view })
            }
            Current::Outdated | Current::Lost => {
                self.surface.configure(&gpu.device, &self.config);
                Acquired::Retry
            }
            Current::Timeout => Acquired::Retry,
            Current::Occluded | Current::Validation => Acquired::Skip,
        }
    }
}
