use std::ffi::CStr;
use std::sync::Arc;

use ash::{khr, vk};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no Vulkan here: {0}")]
    NoDriver(#[from] ash::LoadingError),
    #[error("no device here draws with Vulkan")]
    NoDevice,
    #[error("the device cannot show in this window")]
    UnsupportedWindow,
    #[error("the device has no memory for {0}")]
    Memory(&'static str),
    #[error("the Vulkan driver failed: {0}")]
    Driver(#[from] vk::Result),
}

/// What the shaders read the columns with, and part of Vulkan itself since 1.1.
const STORAGE: &CStr = khr::storage_buffer_storage_class::NAME;

struct Instance {
    handle: ash::Instance,
    entry: ash::Entry,
    shows: bool,
}

impl Instance {
    fn new() -> Result<Self, Error> {
        // SAFETY: it runs the initializers of the system's Vulkan library, which are sound.
        let entry = unsafe { ash::Entry::load()? };
        // SAFETY: the entry points were just loaded.
        let offered = unsafe { entry.enumerate_instance_extension_properties(None)? };
        let extensions = [khr::surface::NAME, khr::android_surface::NAME];
        let shows = (extensions.iter()).all(|name| has_extension(&offered, name));
        let extensions = extensions.map(|name| name.as_ptr());
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
        let info = vk::InstanceCreateInfo::default()
            .application_info(&app)
            .enabled_extension_names(if shows { &extensions } else { &[] });
        // SAFETY: what `info` points at outlives the call, and the extensions are offered.
        let handle = unsafe { entry.create_instance(&info, None)? };
        Ok(Self {
            handle,
            entry,
            shows,
        })
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: only `Device` holds an instance, and what is made on it is gone before it.
        unsafe { self.handle.destroy_instance(None) };
    }
}

fn has_extension(offered: &[vk::ExtensionProperties], name: &CStr) -> bool {
    (offered.iter()).any(|extension| extension.extension_name_as_c_str() == Ok(name))
}

/// What everything on the GPU is made on; whatever is made holds it, so it goes last.
pub(crate) struct Device {
    pub(crate) handle: ash::Device,
    pub(crate) queue: vk::Queue,
    pub(crate) family: u32,
    pub(crate) physical: vk::PhysicalDevice,
    memory: vk::PhysicalDeviceMemoryProperties,
    shows: bool,
    instance: Instance,
}

impl Device {
    fn new() -> Result<Self, Error> {
        let instance = Instance::new()?;
        let (physical, family) = drawing_device(&instance.handle)?;
        // SAFETY: the physical device comes from this instance.
        let offered = unsafe { (instance.handle).enumerate_device_extension_properties(physical)? };
        let shows = instance.shows && has_extension(&offered, khr::swapchain::NAME);
        let wanted = [
            (khr::swapchain::NAME, shows),
            (STORAGE, has_extension(&offered, STORAGE)),
        ];
        let extensions: Vec<_> = (wanted.iter().filter(|(_, offered)| *offered))
            .map(|(name, _)| name.as_ptr())
            .collect();
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions);
        // SAFETY: the family and the extensions are among what the physical device offers.
        let handle = unsafe { instance.handle.create_device(physical, &info, None)? };
        // SAFETY: the device was made with one queue of this family.
        let queue = unsafe { handle.get_device_queue(family, 0) };
        // SAFETY: the physical device comes from this instance.
        let memory = unsafe { (instance.handle).get_physical_device_memory_properties(physical) };
        Ok(Self {
            handle,
            queue,
            family,
            physical,
            memory,
            shows,
            instance,
        })
    }

    /// Whether frames can go to a window.
    pub(crate) fn shows(&self) -> bool {
        self.shows
    }

    pub(crate) fn entry(&self) -> &ash::Entry {
        &self.instance.entry
    }

    pub(crate) fn instance(&self) -> &ash::Instance {
        &self.instance.handle
    }

    /// The first kind of memory among `allowed` with everything `needed`, best with `wished` too.
    pub(crate) fn memory_kind(
        &self,
        allowed: u32,
        needed: vk::MemoryPropertyFlags,
        wished: vk::MemoryPropertyFlags,
    ) -> Option<u32> {
        let kinds = self.memory.memory_types_as_slice();
        let find = |flags: vk::MemoryPropertyFlags| {
            let suits = |(at, kind): &(usize, &vk::MemoryType)| {
                allowed >> at & 1 == 1 && kind.property_flags.contains(flags)
            };
            let found = kinds.iter().enumerate().find(suits);
            found.map(|(at, _)| at as u32)
        };
        find(needed | wished).or_else(|| find(needed))
    }

    /// Waits for the GPU to be done with everything it was given.
    pub(crate) fn wait_idle(&self) {
        // SAFETY: whoever may submit to the queue holds what calls this, so nobody does now.
        let _ = unsafe { self.handle.device_wait_idle() };
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: everything made on the device holds it, so by now all of that is destroyed.
        unsafe { self.handle.destroy_device(None) };
    }
}

/// A device that draws, and the family of queues that do it, a GPU rather than a CPU.
fn drawing_device(instance: &ash::Instance) -> Result<(vk::PhysicalDevice, u32), Error> {
    // SAFETY: the instance is alive.
    let devices = unsafe { instance.enumerate_physical_devices()? };
    let drawing = devices.into_iter().filter_map(|physical| {
        // SAFETY: the physical device comes from this instance.
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let draws = |family: &vk::QueueFamilyProperties| {
            family.queue_flags.contains(vk::QueueFlags::GRAPHICS)
        };
        Some((physical, families.iter().position(draws)? as u32))
    });
    drawing
        .min_by_key(|(physical, _)| {
            // SAFETY: the physical device comes from this instance.
            let properties = unsafe { instance.get_physical_device_properties(*physical) };
            properties.device_type == vk::PhysicalDeviceType::CPU
        })
        .ok_or(Error::NoDevice)
}

/// Connection to the GPU; one per process.
#[derive(Clone)]
pub struct Gpu(pub(crate) Arc<Device>);

impl Gpu {
    pub fn new() -> Result<Self, Error> {
        Ok(Self(Arc::new(Device::new()?)))
    }
}
