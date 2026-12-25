use aratu_render::{
    LayerConstants, Renderer, SceneChanges, Shader, Staging, TexelFormat, Viewport, quad_indices,
};
use aratu_scene::{NativeViewFrame, Placement, Rgba, TexelRegion};
use ash::vk;

use crate::columns::{Columns, PendingCopies};
use crate::frames::{self, Frames};
use crate::gpu::{Error, Gpu};
use crate::memory::Buffer;
use crate::pipelines::{LAYER_STAGES, Pipelines};
use crate::rotation::Rotation;
use crate::surface::Frame;
use crate::textures::{Texture, Textures};

struct VulkanApi {
    frames: Frames,
    commands: vk::CommandBuffer,
    copies: PendingCopies,
    textures: Textures,
    staging: Staging<Buffer>,
    index_buffer: Buffer,
    pipelines: Pipelines,
    gpu: Gpu,
}

impl VulkanApi {
    fn new(gpu: &Gpu) -> Result<Self, Error> {
        let pipelines = Pipelines::new(&gpu.0, QuadRenderer::FORMAT)?;
        let indices: Vec<u16> = quad_indices().collect();
        let (bytes, usage) = (
            bytemuck::cast_slice(&indices),
            vk::BufferUsageFlags::INDEX_BUFFER,
        );
        let index_buffer = Buffer::new(&gpu.0, bytes.len() as u64, usage, false)?;
        index_buffer.write(0, bytes);
        Ok(Self {
            frames: Frames::new(&gpu.0)?,
            commands: vk::CommandBuffer::null(),
            copies: PendingCopies::default(),
            textures: Textures::new(&gpu.0, pipelines.image),
            staging: Staging::default(),
            index_buffer,
            pipelines,
            gpu: gpu.clone(),
        })
    }

    fn begin(&mut self) -> Result<(), Error> {
        self.commands = self.frames.begin()?;
        self.trim();
        Ok(())
    }

    fn trim(&mut self) {
        let frames = &self.frames;
        self.staging.reclaim(|frame| frames.is_in_flight(frame));
        self.textures.trim();
    }

    fn stage_bytes(&mut self, bytes: &[u8]) -> Result<(vk::Buffer, u64), Error> {
        let usage = vk::BufferUsageFlags::TRANSFER_SRC;
        let make = |size| Buffer::new(&self.gpu.0, size, usage, false);
        let (buffer, at) = self.staging.reserve(bytes.len() as u64, make)?;
        buffer.write(at, bytes);
        Ok((buffer.handle, at))
    }
}

impl aratu_render::Gpu for VulkanApi {
    type Error = Error;
    type Columns = Columns;
    type Texture = Texture;
    type Target = Frame;
    type Pass<'a> = PassRecorder<'a>;

    fn next_frame(&self) -> u64 {
        self.frames.next_frame()
    }

    fn is_in_flight(&self, frame: u64) -> bool {
        self.frames.is_in_flight(frame)
    }

    fn columns(&mut self, bytes: u64) -> Result<Columns, Error> {
        Columns::new(&self.gpu.0, self.pipelines.columns, bytes)
    }

    fn write(&mut self, columns: &Columns, at: u64, bytes: &[u8]) {
        columns.buffer.write(at, bytes);
    }

    fn stage_write(&mut self, columns: &Columns, at: u64, bytes: &[u8]) -> Result<(), Error> {
        let (from, into) = (self.stage_bytes(bytes)?, (columns.buffer.handle, at));
        self.copies.add(from, into, bytes.len() as u64);
        Ok(())
    }

    fn texture(&mut self, size: [u32; 2], texels: TexelFormat) -> Result<Texture, Error> {
        let format = match texels {
            TexelFormat::Mask => vk::Format::R8_UNORM,
            TexelFormat::Color => vk::Format::R8G8B8A8_UNORM,
        };
        self.textures.make(size, format)
    }

    fn upload_texels(
        &mut self,
        texture: &mut Texture,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), Error> {
        let from = self.stage_bytes(rows)?;
        self.textures.upload(texture, region, from);
        Ok(())
    }

    fn stage_texels(
        &mut self,
        texture: &mut Texture,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), Error> {
        self.upload_texels(texture, region, rows)
    }

    fn canvas(&mut self, size: [u32; 2]) -> Result<Texture, Error> {
        let pass = &self.pipelines.pass;
        (self.textures).make_canvas(size, QuadRenderer::FORMAT, pass)
    }

    fn draw_apart(
        &mut self,
        _: &Frame,
        canvas: &Texture,
        draw: impl FnOnce(&mut PassRecorder<'_>),
    ) -> Result<(), Error> {
        let frame = Frame {
            framebuffer: canvas.framebuffer(),
            pass: self.pipelines.pass.handle,
            size: canvas.size,
            turn: Rotation::None,
            ready: None,
            drawn: None,
        };
        (self.textures).record_canvas_for_drawing(self.commands);
        self.render_pass(&frame, Rgba::TRANSPARENT, draw)?;
        (self.textures).record_canvas_for_sampling(self.commands, canvas);
        Ok(())
    }

    fn render_pass(
        &mut self,
        frame: &Frame,
        clear: Rgba,
        draw: impl FnOnce(&mut PassRecorder<'_>),
    ) -> Result<(), Error> {
        let (device, commands) = (&self.gpu.0.handle, self.commands);
        self.copies.record(device, commands);
        self.textures.record(commands);
        self.staging.seal(self.frames.next_frame());
        let [width, height] = frame.size;
        let area = vk::Rect2D {
            offset: vk::Offset2D::default(),
            extent: vk::Extent2D { width, height },
        };
        let clears = [clear_value(clear)];
        let info = vk::RenderPassBeginInfo::default()
            .render_pass(frame.pass)
            .framebuffer(frame.framebuffer)
            .render_area(area)
            .clear_values(&clears);
        let viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: width as f32,
            height: height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        // SAFETY: the buffer is recording, and the frame's image stays until it is presented.
        unsafe {
            device.cmd_begin_render_pass(commands, &info, vk::SubpassContents::INLINE);
            device.cmd_set_viewport(commands, 0, &[viewport]);
            device.cmd_set_scissor(commands, 0, &[area]);
            let (index_buffer, kind) = (self.index_buffer.handle, vk::IndexType::UINT16);
            device.cmd_bind_index_buffer(commands, index_buffer, 0, kind);
        }
        draw(&mut PassRecorder {
            device,
            commands,
            pipelines: &self.pipelines,
            turn: frame.turn,
            upright: frame.turn.rotate_size(frame.size),
        });
        // SAFETY: the pass was begun above in the same buffer.
        unsafe { device.cmd_end_render_pass(commands) };
        Ok(())
    }
}

struct PassRecorder<'a> {
    device: &'a ash::Device,
    commands: vk::CommandBuffer,
    pipelines: &'a Pipelines,
    turn: Rotation,
    upright: [u32; 2],
}

impl PassRecorder<'_> {
    fn bind(&self, at: u32, set: vk::DescriptorSet) {
        let (graphics, layout) = (vk::PipelineBindPoint::GRAPHICS, self.pipelines.layout);
        // SAFETY: the set is of the kind the layout has there, and stays until the frame is done.
        unsafe {
            (self.device).cmd_bind_descriptor_sets(
                self.commands,
                graphics,
                layout,
                at,
                &[set],
                &[],
            );
        };
    }
}

impl aratu_render::Pass<VulkanApi> for PassRecorder<'_> {
    fn clip(&mut self, area: [u32; 4]) {
        let [x, y, width, height] = self.turn.rotate_rect(area, self.upright);
        let scissor = vk::Rect2D {
            offset: vk::Offset2D {
                x: x as i32,
                y: y as i32,
            },
            extent: vk::Extent2D { width, height },
        };
        // SAFETY: the buffer is recording a pass, and the scissor is inside the frame.
        unsafe { (self.device).cmd_set_scissor(self.commands, 0, &[scissor]) };
    }

    fn layer(&mut self, layer: &LayerConstants) {
        let turned = layer
            .map_axes(|vector| self.turn.rotate_vector(vector))
            .map_arcs(|pixel| self.turn.rotate_point(pixel, self.upright));
        let (layout, bytes) = (self.pipelines.layout, bytemuck::bytes_of(&turned));
        // SAFETY: the buffer is recording, and the layout has one range, of these constants.
        unsafe { (self.device).cmd_push_constants(self.commands, layout, LAYER_STAGES, 0, bytes) };
    }

    fn shader(&mut self, shader: Shader) {
        let (graphics, pipeline) = (vk::PipelineBindPoint::GRAPHICS, self.pipelines.of(shader));
        // SAFETY: the buffer is recording a pass that the pipeline was made for.
        unsafe { (self.device).cmd_bind_pipeline(self.commands, graphics, pipeline) };
    }

    fn columns(&mut self, columns: &Columns) {
        self.bind(1, columns.set);
    }

    fn texture(&mut self, texture: &Texture) {
        self.bind(0, texture.set());
    }

    fn draw(&mut self, vertex: i32, corners: u32, ahead: u32) {
        // SAFETY: the buffer is recording a pass with a pipeline and what it reads bound, and both
        // the slots and the indices are inside their buffers.
        unsafe { (self.device).cmd_draw_indexed(self.commands, corners, 1, 0, vertex, ahead) };
    }
}

/// Draws a scene from its changes. It can be used from any thread, one at a time.
pub struct QuadRenderer(Renderer<VulkanApi>);

impl QuadRenderer {
    pub(crate) const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;

    /// Compiles the pipelines, which is slow; it can run on any thread before there is a window.
    pub fn new(gpu: &Gpu) -> Result<Self, Error> {
        Ok(Self(Renderer::new(VulkanApi::new(gpu)?)))
    }

    pub(crate) fn gpu(&self) -> &Gpu {
        &self.0.gpu().gpu
    }

    /// Frees the GPU memory of the scene, which must be sent again.
    pub fn free_memory(&mut self) {
        self.0.gpu_mut().frames.wait_all();
        self.0.release();
        let api = self.0.gpu_mut();
        api.copies.clear();
        api.staging.free();
        api.textures.free();
    }

    /// Returns the bytes of buffers and textures held.
    pub fn held_bytes(&self) -> u64 {
        self.0.held_bytes()
    }

    /// Returns the viewport of the last frame.
    pub fn viewport(&self) -> Option<Viewport> {
        self.0.viewport()
    }

    /// Shows or hides the hole for a native view, from the next frame on.
    pub fn set_hole(&mut self, view: u32, open: bool) {
        self.0.set_hole(view, open);
    }

    /// Returns the native views of the last frame and the placement of their layers, back to front.
    pub fn native_views(&self) -> impl Iterator<Item = (NativeViewFrame, Placement)> {
        self.0.native_views()
    }

    /// Returns whether a layer was still moving along a track in the last frame.
    pub fn is_playing(&self) -> bool {
        self.0.is_playing()
    }

    /// Returns the frame that `render` would wait for, so that the caller can wait without the
    /// renderer.
    pub fn blocking_frame(&self) -> PendingFrame {
        PendingFrame {
            gpu: self.gpu().clone(),
            fence: self.0.gpu().frames.blocking_fence(),
        }
    }

    /// Returns the last frame drawn, to wait until the GPU is done with it.
    pub fn last_frame(&self) -> PendingFrame {
        PendingFrame {
            gpu: self.gpu().clone(),
            fence: self.0.gpu().frames.last_fence(),
        }
    }

    /// Draws the scene with its changes and returns the number of draw calls. The frame must be
    /// shown with `present_awaited` when `awaited` says so.
    pub fn render(
        &mut self,
        frame: &Frame,
        clear: Rgba,
        changes: &mut SceneChanges,
        awaited: impl FnOnce(&Self) -> bool,
    ) -> Result<u32, Error> {
        self.0.gpu_mut().begin()?;
        let draw_calls = self.0.draw(frame, clear, changes)?;
        let drawn = frame.drawn.filter(|_| !awaited(self));
        let frames = &mut self.0.gpu_mut().frames;
        frames.submit(frame.ready, drawn)?;
        Ok(draw_calls)
    }

    pub(crate) fn submit_and_wait(
        &mut self,
        record: impl FnOnce(&ash::Device, vk::CommandBuffer),
    ) -> Result<(), Error> {
        let api = self.0.gpu_mut();
        let commands = api.frames.begin()?;
        record(&api.gpu.0.handle, commands);
        api.frames.submit(None, None)?;
        api.frames.wait_all();
        Ok(())
    }

    /// Waits for every frame and frees what they were using.
    pub fn wait_idle(&mut self) {
        self.0.gpu_mut().frames.wait_all();
        self.0.trim();
        self.0.gpu_mut().trim();
    }
}

/// A frame to wait for, if any.
pub struct PendingFrame {
    gpu: Gpu,
    fence: Option<vk::Fence>,
}

impl PendingFrame {
    pub fn wait(self) -> Result<(), Error> {
        match self.fence {
            Some(fence) => frames::wait(&self.gpu.0, fence),
            None => Ok(()),
        }
    }
}

fn clear_value(color: Rgba) -> vk::ClearValue {
    let [r, g, b, a] = color.0.map(|channel| f32::from(channel) / 255.0);
    vk::ClearValue {
        color: vk::ClearColorValue {
            float32: [r * a, g * a, b * a, a],
        },
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use aratu_render::ChangeTracker;
    use aratu_scene::{Atlas, GlyphStyle, Image, ImageStyle, Layer, QuadStyle, Rect, Scene};

    use super::*;
    use crate::Offscreen;

    const VIEWPORT: Viewport = Viewport {
        width: 48,
        height: 16,
        scale: 1.0,
    };
    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);
    const GREEN: Rgba = Rgba::rgb(0, 255, 0);

    const SLOW_COPY_BYTES: u64 = 16 << 20;

    struct TestRig {
        renderer: QuadRenderer,
        targets: [Offscreen; 2],
        load: Buffer,
        tracker: ChangeTracker,
        changes: SceneChanges,
    }

    impl TestRig {
        fn open() -> Option<Self> {
            let gpu = match Gpu::new() {
                Ok(gpu) => gpu,
                Err(error) => {
                    eprintln!("skipping GPU test: {error}");
                    return None;
                }
            };
            let [width, height] = [VIEWPORT.width, VIEWPORT.height];
            let target = || Offscreen::new(&gpu, width, height, Rotation::None).expect("a target");
            let usage = vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST;
            Some(Self {
                renderer: QuadRenderer::new(&gpu).expect("the pipelines"),
                targets: [target(), target()],
                load: Buffer::new(&gpu.0, 2 * SLOW_COPY_BYTES, usage, false).expect("a buffer"),
                tracker: ChangeTracker::default(),
                changes: SceneChanges::default(),
            })
        }

        fn is_late(&self, frame: u64) -> bool {
            self.renderer.0.gpu().frames.is_in_flight(frame)
        }

        fn draw(&mut self, scene: &mut Scene, target: usize) {
            self.tracker
                .collect(scene, VIEWPORT, Instant::now(), &mut self.changes);
            let (renderer, changes) = (&mut self.renderer, &mut self.changes);
            let drawn = self.targets[target].draw(renderer, Rgba::WHITE, changes);
            drawn.expect("a frame");
        }

        fn read(&mut self, target: usize) -> Vec<u8> {
            let pixels = self.targets[target].read(&mut self.renderer);
            pixels.expect("the pixels")
        }

        fn draw_after(&mut self, scene: &mut Scene, copies: u32) -> u64 {
            self.tracker
                .collect(scene, VIEWPORT, Instant::now(), &mut self.changes);
            let api = self.renderer.0.gpu_mut();
            api.begin().expect("a frame");
            let commands = api.commands;
            let copy = [vk::BufferCopy::default()
                .dst_offset(SLOW_COPY_BYTES)
                .size(SLOW_COPY_BYTES)];
            let copied = [vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
            let all = vk::PipelineStageFlags::ALL_COMMANDS;
            let none = vk::DependencyFlags::empty();
            let (device, load) = (&api.gpu.0.handle, self.load.handle);
            for _ in 0..copies {
                // SAFETY: the buffer is recording, and the load goes after the renderer.
                unsafe {
                    device.cmd_copy_buffer(commands, load, load, &copy);
                    device.cmd_pipeline_barrier(commands, all, all, none, &copied, &[], &[]);
                }
            }
            let (frame, changes) = (self.targets[0].frame(), &mut self.changes);
            let drawn = self.renderer.0.draw(&frame, Rgba::WHITE, changes);
            drawn.expect("room for the scene");
            let frames = &mut self.renderer.0.gpu_mut().frames;
            let late = frames.next_frame();
            frames.submit(None, None).expect("a submission");
            late
        }

        fn draw_late(&mut self, scene: &mut Scene) -> u64 {
            for copies in (3..16).map(|power| 1 << power) {
                self.renderer.wait_idle();
                let late = self.draw_after(scene, copies);
                std::thread::sleep(Duration::from_millis(5));
                let frames = &mut self.renderer.0.gpu_mut().frames;
                frames.poll().expect("a device");
                if frames.is_in_flight(late) {
                    self.renderer.wait_idle();
                    return self.draw_after(scene, 4 * copies);
                }
            }
            panic!("the GPU was never late");
        }
    }

    fn at(pixels: &[u8], x: usize, y: usize) -> Rgba {
        let start = (y * VIEWPORT.width as usize + x) * 4;
        Rgba([0, 1, 2, 3].map(|channel| pixels[start + channel]))
    }

    fn scene() -> Scene {
        let mut scene = Scene::new();
        scene.atlas = Atlas::new(64, 64);
        let square = Rect::new(0.0, 0.0, 8.0, 8.0);
        let layer = scene.push_layer();
        scene[layer].quads.insert(square, QuadStyle::fill(RED));

        let image = Image::new(8, 8, RED.0.repeat(64)).expect("four bytes a texel");
        let image = scene.images.insert(image);
        let layer = scene.push_layer();
        let picture = ImageStyle::new(image.slot(), [0, 0, 8, 8]);
        scene[layer].pictures.insert(square.at(16.0, 0.0), picture);

        let [x, y, w, h] = scene.atlas.allocate(8, 8).expect("room");
        scene.atlas.write([x, y, w, h], &[255; 64]);
        let layer = scene.push_layer();
        let glyph = GlyphStyle::new(x, y, w, h, RED);
        scene[layer].glyphs.insert(square.at(32.0, 0.0), glyph);
        scene
    }

    fn repaint(scene: &mut Scene, round: usize) {
        let [quads, pictures, glyphs] = [0, 1, 2].map(|at| scene.order()[at]);
        let square = Rect::new(0.0, 0.0, 8.0, 8.0);
        let color = [BLUE, GREEN, RED][round % 3];

        for _ in 0..40 << round {
            scene[quads].quads.insert(square, QuadStyle::fill(color));
        }

        let gone = scene[pictures].pictures.styles()[0].image();
        let image = Image::new(8, 8, color.0.repeat(64)).expect("four bytes a texel");
        let fresh = scene.images.insert(image);
        let styles = scene[pictures].pictures.styles().len();
        let picture = ImageStyle::new(fresh.slot(), [0, 0, 8, 8]);
        assert_ne!(gone, fresh.slot(), "round {round}, {styles} pictures");
        let rect = square.at(16.0, 0.0);
        scene[pictures] = Layer::default();
        scene[pictures].invalidate();
        scene[pictures].pictures.insert(rect, picture);

        let style = scene[glyphs].glyphs.styles()[0];
        scene[glyphs] = Layer::default();
        scene[glyphs].invalidate();
        let glyph = GlyphStyle { color, ..style };
        scene[glyphs].glyphs.insert(square.at(32.0, 0.0), glyph);
        scene.atlas.invalidate();
    }

    #[test]
    #[ignore = "prints timings: cargo test --release -p aratu-vulkan time_ -- --ignored --nocapture"]
    fn time_getting_ready_to_draw() {
        for _ in 0..3 {
            let start = Instant::now();
            let gpu = Gpu::new().expect("a device");
            let device = start.elapsed();
            let renderer = QuadRenderer::new(&gpu).expect("the pipelines");
            println!(
                "{device:?} for the device, {:?} with the pipelines",
                start.elapsed()
            );
            drop(renderer);
        }
    }

    #[test]
    fn what_the_gpu_let_go_of_comes_back_when_it_is_told_anew() {
        let Some(mut rig) = TestRig::open() else {
            return;
        };
        let mut scene = scene();
        rig.draw(&mut scene, 0);
        let before = rig.read(0);
        let held = rig.renderer.held_bytes();

        rig.renderer.free_memory();
        let released = rig.renderer.held_bytes();
        rig.tracker = ChangeTracker::default();
        rig.draw(&mut scene, 0);

        assert!(held > 0 && released == 0, "{held} bytes, then {released}");
        assert_eq!(rig.read(0), before);
    }

    #[test]
    fn a_frame_on_the_gpu_keeps_the_scene_it_was_drawn_from() {
        let Some(mut rig) = TestRig::open() else {
            return;
        };
        let mut scene = scene();
        let mut before = RED;
        for round in 0..4 {
            let late = rig.draw_late(&mut scene);
            repaint(&mut scene, round);
            rig.draw(&mut scene, 1);
            assert!(rig.is_late(late), "round {round}: it waited");

            let after = [BLUE, GREEN, RED][round % 3];
            let shots = [0, 1].map(|target| rig.read(target));
            for (x, what) in [(4, "quad"), (20, "picture"), (36, "glyph")] {
                let shown = shots.each_ref().map(|pixels| at(pixels, x, 4));
                assert_eq!(shown, [before, after], "the {what} of round {round}");
            }
            before = after;
        }
    }

    #[test]
    fn a_store_a_frame_reads_changes_where_it_is() {
        let Some(mut rig) = TestRig::open() else {
            return;
        };
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let square = Rect::new(0.0, 0.0, 8.0, 8.0);
        let mut ids = (0..1_000).map(|_| scene[layer].quads.insert(square, QuadStyle::fill(RED)));
        let last = ids.by_ref().last().expect("a thousand boxes");
        let mut before = RED;
        for (round, after) in [BLUE, GREEN, RED, BLUE].into_iter().enumerate() {
            let late = rig.draw_late(&mut scene);
            scene[layer].quads.set_style(last, QuadStyle::fill(after));
            rig.draw(&mut scene, 1);
            assert!(rig.is_late(late), "round {round}: it waited");

            let shown = [0, 1].map(|target| at(&rig.read(target), 4, 4));
            assert_eq!(shown, [before, after], "round {round}");
            before = after;
        }
    }
}
