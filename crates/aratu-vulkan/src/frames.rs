//! The frames given to the GPU, and what each of them still needs.

use std::sync::Arc;

use ash::vk;

use crate::blocks::Part;
use crate::columns::Columns;
use crate::gpu::{Device, Error};
use crate::memory::Buffer;
use crate::textures::Texture;

/// How many frames the GPU may be given before the first of them is done.
const IN_FLIGHT: usize = 2;

/// What nothing draws any more but a frame on the GPU may still be using.
#[expect(dead_code, reason = "held only to be dropped later")]
pub(crate) enum Retired {
    Columns(Part<Columns>),
    Staging(Part<Buffer>),
    Texture(Texture),
    #[cfg(test)]
    Load(Buffer),
}

struct Slot {
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    done: vk::Fence,
}

/// Counts the frames from one on, records them, and knows the last one the GPU is done with.
pub(crate) struct Frames {
    device: Arc<Device>,
    slots: Vec<Slot>,
    submitted: u64,
    done: u64,
    retired: Vec<(u64, Retired)>,
}

impl Frames {
    pub(crate) fn new(device: &Arc<Device>) -> Result<Self, Error> {
        let mut frames = Self {
            device: Arc::clone(device),
            slots: Vec::with_capacity(IN_FLIGHT),
            submitted: 0,
            done: 0,
            retired: Vec::new(),
        };
        let handle = &device.handle;
        for _ in 0..IN_FLIGHT {
            let info = vk::CommandPoolCreateInfo::default()
                .flags(vk::CommandPoolCreateFlags::TRANSIENT)
                .queue_family_index(device.family);
            // SAFETY: the family is the one the device's queue was made from.
            let pool = unsafe { handle.create_command_pool(&info, None)? };
            frames.slots.push(Slot {
                pool,
                commands: vk::CommandBuffer::null(),
                done: vk::Fence::null(),
            });
            let info = vk::CommandBufferAllocateInfo::default()
                .command_pool(pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            // SAFETY: the pool was just made, and one buffer is asked for.
            let commands = unsafe { handle.allocate_command_buffers(&info)?[0] };
            // SAFETY: the fence goes before the device, with the slot.
            let done = unsafe { handle.create_fence(&vk::FenceCreateInfo::default(), None)? };
            let slot = frames.slots.last_mut().expect("the slot was just pushed");
            (slot.commands, slot.done) = (commands, done);
        }
        Ok(frames)
    }

    /// The number of the frame that will be drawn next.
    pub(crate) fn next(&self) -> u64 {
        self.submitted + 1
    }

    /// Whether the GPU may still use what frame `used` did, as of the last `follow`.
    pub(crate) fn uses(&self, used: u64) -> bool {
        used > self.done
    }

    fn slot(&self, frame: u64) -> &Slot {
        &self.slots[frame as usize % IN_FLIGHT]
    }

    /// Asks how far the GPU is, and drops what no frame uses any more.
    pub(crate) fn follow(&mut self) -> Result<(), Error> {
        while self.done < self.submitted {
            let fence = self.slot(self.done + 1).done;
            // SAFETY: the fence was given to the queue with that frame, and is not reset yet.
            if !unsafe { self.device.handle.get_fence_status(fence)? } {
                break;
            }
            self.done += 1;
        }
        let done = self.done;
        self.retired.retain(|(used, _)| *used > done);
        Ok(())
    }

    /// Keeps what frame `used` was the last to use until the GPU is done with it.
    pub(crate) fn retire(&mut self, used: u64, retired: Retired) {
        if self.uses(used) {
            self.retired.push((used, retired));
        }
    }

    /// The fence that `begin` would wait for, to be waited for without holding anything.
    pub(crate) fn in_the_way(&self) -> Option<vk::Fence> {
        let first = (self.submitted + 1).checked_sub(IN_FLIGHT as u64)?;
        (first > self.done).then(|| self.slot(first).done)
    }

    /// The fence of the last frame given to the GPU, unless that is done.
    pub(crate) fn last(&self) -> Option<vk::Fence> {
        (self.submitted > self.done).then(|| self.slot(self.submitted).done)
    }

    /// Starts recording the next frame, after waiting for a place for it.
    pub(crate) fn begin(&mut self) -> Result<vk::CommandBuffer, Error> {
        if let Some(fence) = self.in_the_way() {
            wait(&self.device, fence)?;
        }
        self.follow()?;
        let Slot { pool, commands, .. } = *self.slot(self.next());
        let flags = vk::CommandPoolResetFlags::empty();
        let info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        // SAFETY: the frame that used the pool last is done.
        unsafe {
            self.device.handle.reset_command_pool(pool, flags)?;
            self.device.handle.begin_command_buffer(commands, &info)?;
        }
        Ok(commands)
    }

    /// Gives the frame to the GPU, to start after `wait` and to signal `signal` when done.
    pub(crate) fn submit(
        &mut self,
        wait: Option<vk::Semaphore>,
        signal: Option<vk::Semaphore>,
    ) -> Result<(), Error> {
        let slot = self.slot(self.next());
        let commands = [slot.commands];
        let stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
        let info = vk::SubmitInfo::default()
            .wait_semaphores(wait.as_slice())
            .wait_dst_stage_mask(&stages[..wait.iter().len()])
            .command_buffers(&commands)
            .signal_semaphores(signal.as_slice());
        // SAFETY: the buffer is recording since `begin`, the frame that used the fence last is
        // done, and only who holds the renderer submits to the queue.
        unsafe {
            self.device.handle.end_command_buffer(slot.commands)?;
            self.device.handle.reset_fences(&[slot.done])?;
            (self.device.handle).queue_submit(self.device.queue, &[info], slot.done)?;
        }
        self.submitted += 1;
        Ok(())
    }

    /// Waits for every frame, and drops all that was retired.
    pub(crate) fn finish(&mut self) {
        self.device.wait_idle();
        self.done = self.submitted;
        self.retired.clear();
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        self.finish();
        for slot in &self.slots {
            // SAFETY: the GPU was just waited for, and the pool takes its commands along.
            unsafe {
                self.device.handle.destroy_fence(slot.done, None);
                self.device.handle.destroy_command_pool(slot.pool, None);
            }
        }
    }
}

pub(crate) fn wait(device: &Device, fence: vk::Fence) -> Result<(), Error> {
    // SAFETY: the fence was given to the queue with a frame, or is signaled.
    unsafe { device.handle.wait_for_fences(&[fence], true, u64::MAX)? };
    Ok(())
}
