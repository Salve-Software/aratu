use aratu_render::{
    LayerConstants, Renderer, SceneChanges, Shader, Staging, TexelFormat, Viewport, quad_indices,
};
use aratu_scene::{AtlasRegion, Guest, Placement, Rgba};
use ash::vk;

use crate::columns::{Columns, Copies};
use crate::frames::{self, Frames};
use crate::gpu::{Error, Gpu};
use crate::memory::Buffer;
use crate::pipelines::Pipelines;
use crate::surface::Frame;
use crate::textures::{Texture, Textures};
use crate::turn::Turn;

/// The API the renderer draws with, and what is on its way to the GPU.
struct Api {
    frames: Frames,
    commands: vk::CommandBuffer,
    copies: Copies,
    textures: Textures,
    staging: Staging<Buffer>,
    index_buffer: Buffer,
    pipelines: Pipelines,
    gpu: Gpu,
}

impl Api {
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
            copies: Copies::default(),
            textures: Textures::new(&gpu.0, pipelines.image),
            staging: Staging::default(),
            index_buffer,
            pipelines,
            gpu: gpu.clone(),
        })
    }

    /// Starts recording the next frame, after waiting for a place for it.
    fn begin(&mut self) -> Result<(), Error> {
        self.commands = self.frames.begin()?;
        self.trim();
        Ok(())
    }

    /// Lets go of what only frames that are done were using.
    fn trim(&mut self) {
        let frames = &self.frames;
        self.staging.reclaim(|frame| frames.uses(frame));
        self.textures.trim();
    }

    /// Bytes that the next frame copies elsewhere, in a buffer for it.
    fn stage(&mut self, bytes: &[u8]) -> Result<(vk::Buffer, u64), Error> {
        let usage = vk::BufferUsageFlags::TRANSFER_SRC;
        let make = |size| Buffer::new(&self.gpu.0, size, usage, false);
        let (buffer, at) = self.staging.reserve(bytes.len() as u64, make)?;
        buffer.write(at, bytes);
        Ok((buffer.handle, at))
    }
}

impl aratu_render::Gpu for Api {
    type Error = Error;
    type Columns = Columns;
    type Texture = Texture;
    type Target = Frame;
    type Pass<'a> = Pen<'a>;

    fn next_frame(&self) -> u64 {
        self.frames.next()
    }

    fn is_in_flight(&self, frame: u64) -> bool {
        self.frames.uses(frame)
    }

    fn columns(&mut self, bytes: u64) -> Result<Columns, Error> {
        Columns::new(&self.gpu.0, self.pipelines.columns, bytes)
    }

    fn write(&mut self, columns: &Columns, at: u64, bytes: &[u8]) {
        columns.buffer.write(at, bytes);
    }

    fn stage_write(&mut self, columns: &Columns, at: u64, bytes: &[u8]) -> Result<(), Error> {
        let (from, into) = (self.stage(bytes)?, (columns.buffer.handle, at));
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
        region: AtlasRegion,
        rows: &[u8],
    ) -> Result<(), Error> {
        let from = self.stage(rows)?;
        self.textures.fill(texture, region, from);
        Ok(())
    }

    fn render_pass(
        &mut self,
        frame: &Frame,
        clear: Rgba,
        draw: impl FnOnce(&mut Pen<'_>),
    ) -> Result<(), Error> {
        let (device, commands) = (&self.gpu.0.handle, self.commands);
        self.copies.record(device, commands);
        self.textures.record(commands);
        self.staging.seal(self.frames.next());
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
        draw(&mut Pen {
            device,
            commands,
            pipelines: &self.pipelines,
            turn: frame.turn,
            upright: frame.turn.size(frame.size),
        });
        // SAFETY: the pass was begun above in the same buffer.
        unsafe { device.cmd_end_render_pass(commands) };
        Ok(())
    }
}

/// Records the draws of a frame that the display holds turned.
struct Pen<'a> {
    device: &'a ash::Device,
    commands: vk::CommandBuffer,
    pipelines: &'a Pipelines,
    turn: Turn,
    upright: [u32; 2],
}

impl Pen<'_> {
    fn bind(&self, at: u32, set: vk::DescriptorSet) {
        let (graphics, layout) = (vk::PipelineBindPoint::GRAPHICS, self.pipelines.layout);
        // SAFETY: the set is of the kind the layout has there, and stays until the frame is done.
        unsafe {
            (self.device).cmd_bind_descriptor_sets(self.commands, graphics, layout, at, &[set], &[])
        };
    }
}

impl aratu_render::Pass<Api> for Pen<'_> {
    fn clip(&mut self, area: [u32; 4]) {
        let [x, y, width, height] = self.turn.rect(area, self.upright);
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
        let turned = layer.map_axes(|vector| self.turn.vector(vector));
        let (stage, bytes) = (vk::ShaderStageFlags::VERTEX, bytemuck::bytes_of(&turned));
        let layout = self.pipelines.layout;
        // SAFETY: the buffer is recording, and the layout has one range, of these constants.
        unsafe { (self.device).cmd_push_constants(self.commands, layout, stage, 0, bytes) };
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

/// Draws a scene it is told of, on any one thread.
pub struct QuadRenderer(Renderer<Api>);

impl QuadRenderer {
    /// What the images it draws in are made of.
    pub(crate) const FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;

    /// Makes the pipelines, ahead of any window; it is slow, and any thread may do it.
    pub fn new(gpu: &Gpu) -> Result<Self, Error> {
        Ok(Self(Renderer::new(Api::new(gpu)?)))
    }

    pub(crate) fn gpu(&self) -> &Gpu {
        &self.0.gpu().gpu
    }

    /// Lets go of what the GPU holds for the scene, which has to be told anew from then on.
    pub fn release(&mut self) {
        self.0.gpu_mut().frames.finish();
        self.0.release();
        let api = self.0.gpu_mut();
        api.copies.clear();
        api.staging.free();
        api.textures.release();
    }

    /// Bytes held for the scene's slots, images and glyphs.
    pub fn held_bytes(&self) -> u64 {
        self.0.held_bytes()
    }

    /// The drawing area of the last frame.
    pub fn viewport(&self) -> Option<Viewport> {
        self.0.viewport()
    }

    /// Has the box of a guest be a hole from the next frame on, or be nothing again.
    pub fn open(&mut self, guest: u32, open: bool) {
        self.0.open(guest, open);
    }

    /// The guests there were in the last frame drawn, and where their layers were, from the back.
    pub fn guests(&self) -> impl Iterator<Item = (Guest, Placement)> {
        self.0.guests()
    }

    /// Whether some layer was still on its way along a track in the last frame drawn.
    pub fn is_playing(&self) -> bool {
        self.0.is_playing()
    }

    /// What `render` would wait for before it starts, to wait for without holding the renderer.
    pub fn backlog(&self) -> Backlog {
        Backlog {
            gpu: self.gpu().clone(),
            fence: self.0.gpu().frames.in_the_way(),
        }
    }

    /// The last frame drawn, to wait until the GPU is done with it.
    pub fn last_frame(&self) -> Backlog {
        Backlog {
            gpu: self.gpu().clone(),
            fence: self.0.gpu().frames.last(),
        }
    }

    /// Clears the frame and draws the scene as `changes` leave it; returns how many draw calls. The
    /// frame has to be shown with `present_awaited` if `awaited` says so once it is drawn.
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

    /// Records commands of its own after the frames so far, and waits for all of them.
    pub(crate) fn finish_with(
        &mut self,
        record: impl FnOnce(&ash::Device, vk::CommandBuffer),
    ) -> Result<(), Error> {
        let api = self.0.gpu_mut();
        let commands = api.frames.begin()?;
        record(&api.gpu.0.handle, commands);
        api.frames.submit(None, None)?;
        api.frames.finish();
        Ok(())
    }

    /// Waits for the frames so far, and lets go of what only they were using.
    pub fn finish(&mut self) {
        self.0.gpu_mut().frames.finish();
        self.0.trim();
        self.0.gpu_mut().trim();
    }
}

/// A frame to wait for, if any.
pub struct Backlog {
    gpu: Gpu,
    fence: Option<vk::Fence>,
}

impl Backlog {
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
    use aratu_scene::{Atlas, GlyphStyle, Image, ImageStyle, QuadStyle, Rect, Scene};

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

    /// Bytes that go from one half of a buffer to the other, as many times as it takes to be slow.
    const LOAD: u64 = 16 << 20;

    /// A renderer, what it was told and two images to draw in, one frame in each.
    struct Rig {
        renderer: QuadRenderer,
        targets: [Offscreen; 2],
        load: Buffer,
        told: ChangeTracker,
        changes: SceneChanges,
    }

    impl Rig {
        fn open() -> Option<Self> {
            let gpu = match Gpu::new() {
                Ok(gpu) => gpu,
                Err(error) => {
                    eprintln!("skipping GPU test: {error}");
                    return None;
                }
            };
            let [width, height] = [VIEWPORT.width, VIEWPORT.height];
            let target = || Offscreen::new(&gpu, width, height, Turn::None).expect("a target");
            let usage = vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST;
            Some(Self {
                renderer: QuadRenderer::new(&gpu).expect("the pipelines"),
                targets: [target(), target()],
                load: Buffer::new(&gpu.0, 2 * LOAD, usage, false).expect("a buffer"),
                told: ChangeTracker::default(),
                changes: SceneChanges::default(),
            })
        }

        fn is_late(&self, frame: u64) -> bool {
            self.renderer.0.gpu().frames.uses(frame)
        }

        fn draw(&mut self, scene: &mut Scene, target: usize) {
            self.told.collect(scene, VIEWPORT, &mut self.changes);
            let (renderer, changes) = (&mut self.renderer, &mut self.changes);
            let drawn = self.targets[target].draw(renderer, Rgba::WHITE, changes);
            drawn.expect("a frame");
        }

        fn read(&mut self, target: usize) -> Vec<u8> {
            let pixels = self.targets[target].read(&mut self.renderer);
            pixels.expect("the pixels")
        }

        /// Draws in the first target once the GPU has copied something so many times.
        fn draw_after(&mut self, scene: &mut Scene, copies: u32) -> u64 {
            self.told.collect(scene, VIEWPORT, &mut self.changes);
            let api = self.renderer.0.gpu_mut();
            api.begin().expect("a frame");
            let commands = api.commands;
            let copy = [vk::BufferCopy::default().dst_offset(LOAD).size(LOAD)];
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
            let late = frames.next();
            frames.submit(None, None).expect("a submission");
            late
        }

        /// Draws in the first target a frame that the GPU takes long to get to, and names it.
        fn draw_late(&mut self, scene: &mut Scene) -> u64 {
            for copies in (3..16).map(|power| 1 << power) {
                self.renderer.finish();
                let late = self.draw_after(scene, copies);
                std::thread::sleep(Duration::from_millis(5));
                let frames = &mut self.renderer.0.gpu_mut().frames;
                frames.follow().expect("a device");
                if frames.uses(late) {
                    self.renderer.finish();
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

    /// A quad, a picture and a glyph of eight by eight, side by side, each on a layer.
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

    /// The same places in another color, all by changes to what is there or was there before.
    fn repaint(scene: &mut Scene, round: usize) {
        let [quads, pictures, glyphs] = [0, 1, 2].map(|at| scene.order()[at]);
        let square = Rect::new(0.0, 0.0, 8.0, 8.0);
        let color = [BLUE, GREEN, RED][round % 3];

        for _ in 0..40 << round {
            scene[quads].quads.insert(square, QuadStyle::fill(color));
        }

        let gone = scene[pictures].pictures.styles()[0].image;
        let image = Image::new(8, 8, color.0.repeat(64)).expect("four bytes a texel");
        let fresh = scene.images.insert(image);
        let styles = scene[pictures].pictures.styles().len();
        let picture = ImageStyle::new(fresh.slot(), [0, 0, 8, 8]);
        assert_ne!(gone, fresh.slot(), "round {round}, {styles} pictures");
        let rect = square.at(16.0, 0.0);
        scene[pictures] = Default::default();
        scene[pictures].invalidate();
        scene[pictures].pictures.insert(rect, picture);

        let style = scene[glyphs].glyphs.styles()[0];
        scene[glyphs] = Default::default();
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
        let Some(mut rig) = Rig::open() else {
            return;
        };
        let mut scene = scene();
        rig.draw(&mut scene, 0);
        let before = rig.read(0);
        let held = rig.renderer.held_bytes();

        rig.renderer.release();
        let released = rig.renderer.held_bytes();
        rig.told = ChangeTracker::default();
        rig.draw(&mut scene, 0);

        assert!(held > 0 && released == 0, "{held} bytes, then {released}");
        assert_eq!(rig.read(0), before);
    }

    #[test]
    fn a_frame_on_the_gpu_keeps_the_scene_it_was_drawn_from() {
        let Some(mut rig) = Rig::open() else {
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
        let Some(mut rig) = Rig::open() else {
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
