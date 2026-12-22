use aratu_render::LayerConstants;

use crate::RenderSurface;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot create a drawing surface: {0}")]
    Surface(#[from] wgpu::CreateSurfaceError),
    #[error("the adapter cannot present to this surface")]
    Incompatible,
    #[error("no usable graphics adapter: {0}")]
    Adapter(#[from] wgpu::RequestAdapterError),
    #[error("cannot open the graphics device: {0}")]
    Device(#[from] wgpu::RequestDeviceError),
}

/// Connection to the GPU; one per process.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    /// Opens the GPU with no window to show in yet.
    pub fn headless() -> Result<Self, Error> {
        let opened = Self::open(new_instance(wgpu::Backends::PRIMARY), None);
        opened.or_else(|_| Self::open(new_instance(wgpu::Backends::GL), None))
    }

    /// Opens a GPU that can show in a window.
    pub(crate) fn with_surface(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<(Self, RenderSurface), Error> {
        let instance = new_instance(wgpu::Backends::all());
        let surface = instance.create_surface(target)?;
        let gpu = Self::open(instance, Some(&surface))?;
        let surface = RenderSurface::configure_new(&gpu, surface, width, height)?;
        Ok((gpu, surface))
    }

    fn open(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'static>>,
    ) -> Result<Self, Error> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: surface,
            ..Default::default()
        }))?;

        let limits = wgpu::Limits {
            max_immediate_size: size_of::<LayerConstants>() as u32,
            ..wgpu::Limits::downlevel_defaults()
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("aratu"),
                required_features: wgpu::Features::IMMEDIATES,
                required_limits: limits.using_resolution(adapter.limits()),
                ..Default::default()
            }))?;

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }
}

fn new_instance(backends: wgpu::Backends) -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    })
}
