//! Tracks the frames submitted to the GPU and which ones are done.

use std::sync::Arc;

use ash::vk;

use crate::gpu::{Device, Error};

const MAX_IN_FLIGHT: usize = 2;

struct FrameSlot {
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    done: vk::Fence,
}

pub(crate) struct Frames {
    device: Arc<Device>,
    slots: Vec<FrameSlot>,
    submitted: u64,
    done: u64,
}

impl Frames {
    pub(crate) fn new(device: &Arc<Device>) -> Result<Self, Error> {
        let mut frames = Self {
            device: Arc::clone(device),
            slots: Vec::with_capacity(MAX_IN_FLIGHT),
            submitted: 0,
            done: 0,
        };
        let handle = &device.handle;
        for _ in 0..MAX_IN_FLIGHT {
            let info = vk::CommandPoolCreateInfo::default()
                .flags(vk::CommandPoolCreateFlags::TRANSIENT)
                .queue_family_index(device.family);
            // SAFETY: the family is the one the device's queue was made from.
            let pool = unsafe { handle.create_command_pool(&info, None)? };
            frames.slots.push(FrameSlot {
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

    pub(crate) fn next_frame(&self) -> u64 {
        self.submitted + 1
    }

    pub(crate) fn is_in_flight(&self, used: u64) -> bool {
        used > self.done
    }

    fn slot(&self, frame: u64) -> &FrameSlot {
        &self.slots[frame as usize % MAX_IN_FLIGHT]
    }

    pub(crate) fn poll(&mut self) -> Result<(), Error> {
        while self.done < self.submitted {
            let fence = self.slot(self.done + 1).done;
            // SAFETY: the fence was given to the queue with that frame, and is not reset yet.
            if !unsafe { self.device.handle.get_fence_status(fence)? } {
                break;
            }
            self.done += 1;
        }
        Ok(())
    }

    pub(crate) fn blocking_fence(&self) -> Option<vk::Fence> {
        let first = (self.submitted + 1).checked_sub(MAX_IN_FLIGHT as u64)?;
        (first > self.done).then(|| self.slot(first).done)
    }

    pub(crate) fn last_fence(&self) -> Option<vk::Fence> {
        (self.submitted > self.done).then(|| self.slot(self.submitted).done)
    }

    pub(crate) fn begin(&mut self) -> Result<vk::CommandBuffer, Error> {
        if let Some(fence) = self.blocking_fence() {
            wait(&self.device, fence)?;
        }
        self.poll()?;
        let FrameSlot { pool, commands, .. } = *self.slot(self.next_frame());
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

    pub(crate) fn submit(
        &mut self,
        wait: Option<vk::Semaphore>,
        signal: Option<vk::Semaphore>,
    ) -> Result<(), Error> {
        let slot = self.slot(self.next_frame());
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

    pub(crate) fn wait_all(&mut self) {
        self.device.wait_idle();
        self.done = self.submitted;
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        self.wait_all();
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
