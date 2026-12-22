use std::ops::Range;
use std::time::Instant;

use aratu_render::{Changes, Looks, Start, Viewport, draws, triangles};
use aratu_scene::{PictureRun, Placement, Rgba, Track, Transform};
use ash::vk;
use bytemuck::{Pod, Zeroable};

use crate::columns::{ColumnHeap, Span};
use crate::frames::{self, Frames};
use crate::gpu::{Error, Gpu};
use crate::memory::{Buffer, Staging};
use crate::pipelines::Pipelines;
use crate::surface::Frame;
use crate::textures::Textures;
use crate::turn::Turn;

/// What the shaders take of a layer: the map from its points to the frame, and how much it shows.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct LayerConstants {
    across: [f32; 2],
    down: [f32; 2],
    offset: [f32; 2],
    translate: [f32; 2],
    pixel: f32,
    opacity: f32,
}

impl LayerConstants {
    fn new(place: &Placement, viewport: Viewport, turn: Turn) -> Self {
        let clip = |side: u32| 2.0 * viewport.scale / side as f32;
        let (width, height) = (clip(viewport.width), clip(viewport.height));
        let Transform {
            matrix: [a, b, c, d],
            translate: [x, y],
        } = place.transform;
        let scale = viewport.scale * place.transform.scale();
        Self {
            across: turn.vector([a * width, b * height]),
            down: turn.vector([c * width, d * height]),
            offset: place.offset,
            translate: turn.vector([x * width - 1.0, y * height - 1.0]),
            pixel: 1.0 / scale.max(f32::MIN_POSITIVE),
            opacity: place.opacity,
        }
    }
}

#[derive(Default)]
struct GpuLayer {
    quads: Option<Span>,
    looks: Looks,
    pictures: Option<Span>,
    runs: Vec<PictureRun>,
    glyphs: Option<Span>,
    place: Placement,
    track: Option<Track>,
}

/// Draws a scene it is told of, from columns and a texture for each image, on any one thread.
pub struct QuadRenderer {
    frames: Frames,
    layers: Vec<GpuLayer>,
    order: Vec<u32>,
    triangles: Buffer,
    columns: ColumnHeap,
    textures: Textures,
    staging: Staging,
    pipelines: Pipelines,
    viewport: Option<Viewport>,
    gpu: Gpu,
}

impl QuadRenderer {
    /// The format of nearly every window, for pipelines made before there is one.
    pub(crate) const LIKELY: vk::Format = vk::Format::R8G8B8A8_UNORM;

    /// Makes the pipelines, ahead of any window; it is slow, and any thread may do it.
    pub fn new(gpu: &Gpu) -> Result<Self, Error> {
        let pipelines = Pipelines::new(&gpu.0, Self::LIKELY)?;
        let indices: Vec<u16> = triangles().collect();
        let (bytes, usage) = (
            bytemuck::cast_slice(&indices),
            vk::BufferUsageFlags::INDEX_BUFFER,
        );
        let triangles = Buffer::new(&gpu.0, bytes.len() as u64, usage, false)?;
        triangles.write(0, bytes);
        Ok(Self {
            frames: Frames::new(&gpu.0)?,
            layers: Vec::new(),
            order: Vec::new(),
            triangles,
            columns: ColumnHeap::new(&gpu.0, pipelines.columns),
            textures: Textures::new(&gpu.0, pipelines.image),
            staging: Staging::new(&gpu.0),
            pipelines,
            viewport: None,
            gpu: gpu.clone(),
        })
    }

    pub(crate) fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// Lets go of what the GPU holds for the scene, which has to be told anew from then on.
    pub fn release(&mut self) {
        self.frames.finish();
        self.viewport = None;
        self.order.clear();
        self.layers.clear();
        self.textures.release();
        self.columns.release();
        self.staging.release();
    }

    /// Bytes of the GPU's memory held for the scene's slots, images and glyphs.
    pub fn held_bytes(&self) -> u64 {
        self.columns.bytes() + self.textures.bytes() + self.staging.bytes()
    }

    /// Makes the pipelines again if the ones there are do not draw in images of `format`.
    pub(crate) fn draw_in(&mut self, format: vk::Format) -> Result<(), Error> {
        self.frames.finish();
        self.pipelines.draw_in(format)
    }

    /// Brings the GPU what is new in the scene, and leaves the message empty.
    fn take(&mut self, changes: &mut Changes) -> Result<(), Error> {
        let Some(viewport) = changes.viewport() else {
            return Ok(());
        };
        self.viewport = Some(viewport);
        self.order.clear();
        self.order.extend_from_slice(changes.order());
        let (columns, textures) = (&mut self.columns, &mut self.textures);
        let (frames, staging) = (&mut self.frames, &mut self.staging);
        for change in changes.layers() {
            if change.index >= self.layers.len() {
                (self.layers).resize_with(change.index + 1, GpuLayer::default);
            }
            let layer = &mut self.layers[change.index];
            layer.place = change.place;
            layer.track = change.track.cloned();
            layer.looks.resize(change.quads.slots as usize);
            for told in change.quads.runs() {
                let first = told.run.slots.start;
                (layer.looks).take(first, told.rects, told.styles, viewport);
            }
            columns.take(&mut layer.quads, &change.quads, frames, staging)?;
            columns.take(&mut layer.pictures, &change.pictures, frames, staging)?;
            columns.take(&mut layer.glyphs, &change.glyphs, frames, staging)?;
            if let Some(shown) = change.shown {
                layer.runs.clear();
                layer.runs.extend_from_slice(shown);
            }
        }
        textures.take(changes, frames, staging)?;
        columns.trim();
        textures.trim();
        staging.trim();
        changes.clear();
        Ok(())
    }

    /// The drawing area of the last frame.
    pub fn viewport(&self) -> Option<Viewport> {
        self.viewport
    }

    /// Whether some layer was still on its way along a track in the last frame drawn.
    pub fn is_playing(&self) -> bool {
        self.layers.iter().any(|layer| layer.track.is_some())
    }

    /// What `render` would wait for before it starts, to wait for without holding the renderer.
    pub fn backlog(&self) -> Backlog {
        Backlog {
            gpu: self.gpu.clone(),
            fence: self.frames.in_the_way(),
        }
    }

    /// The last frame drawn, to wait until the GPU is done with it.
    pub fn last_frame(&self) -> Backlog {
        Backlog {
            gpu: self.gpu.clone(),
            fence: self.frames.last(),
        }
    }

    /// Takes the layers that follow tracks to where they are at an instant.
    fn advance(&mut self, now: Instant) {
        for layer in &mut self.layers {
            let Some(track) = &layer.track else { continue };
            layer.place = track.at(now);
            if now >= track.end() {
                layer.track = None;
            }
        }
    }

    /// Clears the frame and draws the scene as `changes` leave it; returns how many draw calls.
    pub fn render(
        &mut self,
        frame: &Frame,
        clear: Rgba,
        changes: &mut Changes,
    ) -> Result<u32, Error> {
        let commands = self.frames.begin()?;
        let draw_calls = self.record(commands, frame, clear, changes)?;
        self.frames.submit(frame.ready, frame.drawn)?;
        Ok(draw_calls)
    }

    fn record(
        &mut self,
        commands: vk::CommandBuffer,
        frame: &Frame,
        clear: Rgba,
        changes: &mut Changes,
    ) -> Result<u32, Error> {
        self.take(changes)?;
        self.advance(Instant::now());
        self.columns.record(commands, &mut self.frames);
        self.textures.record(commands, &mut self.frames);
        let start = self.viewport.map(|viewport| {
            let layers = self.order.iter().map(|index| &self.layers[*index as usize]);
            Start::find(
                viewport,
                clear,
                layers.map(|layer| (&layer.looks, &layer.place)),
            )
        });

        let device = &self.gpu.0.handle;
        let [width, height] = frame.size;
        let area = vk::Rect2D {
            offset: vk::Offset2D::default(),
            extent: vk::Extent2D { width, height },
        };
        let clears = [clear_value(start.map_or(clear, |start| start.clear))];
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
            let (triangles, kind) = (self.triangles.handle, vk::IndexType::UINT16);
            device.cmd_bind_index_buffer(commands, triangles, 0, kind);
        }
        let draw_calls = start.map_or(0, |start| self.draw(commands, frame.turn, start));
        // SAFETY: the pass was begun above in the same buffer.
        unsafe { self.gpu.0.handle.cmd_end_render_pass(commands) };
        Ok(draw_calls)
    }

    fn draw(&mut self, commands: vk::CommandBuffer, turn: Turn, start: Start) -> u32 {
        let Some(bounds) = self.viewport else {
            return 0;
        };
        let now = self.frames.next();
        let whole = [0, 0, bounds.width, bounds.height];
        let mut pen = Pen {
            device: &self.gpu.0.handle,
            commands,
            layout: self.pipelines.layout,
            pipeline: vk::Pipeline::null(),
            image: vk::DescriptorSet::null(),
            columns: vk::DescriptorSet::null(),
            draw_calls: 0,
        };
        let mut scissor = whole;
        for (at, &index) in self.order.iter().enumerate().skip(start.layer) {
            let layer = &mut self.layers[index as usize];
            let Placement { opacity, clip, .. } = layer.place;
            let empty = layer.quads.is_none() && layer.pictures.is_none() && layer.glyphs.is_none();
            if empty || opacity <= 0.0 {
                continue;
            }
            let Some(wanted) = clip.map_or(Some(whole), |clip| bounds.scissor(clip)) else {
                continue;
            };
            if wanted != scissor {
                scissor = wanted;
                pen.clip(turn.rect(wanted, [bounds.width, bounds.height]));
            }
            pen.tell(&LayerConstants::new(&layer.place, bounds, turn));
            if let Some(quads) = &mut layer.quads {
                quads.used = now;
                let sight = bounds.sight(wanted, &layer.place);
                let from = start.slot(at);
                (layer.looks).runs(from, sight, &layer.place, |look, ahead, slots| {
                    pen.take(self.pipelines.boxes(look, ahead > 0));
                    pen.draw(quads, slots, ahead);
                });
            }
            if let Some(pictures) = &mut layer.pictures {
                for run in &layer.runs {
                    let Some(texture) = self.textures.image(run.image) else {
                        continue;
                    };
                    (texture.used, pictures.used) = (now, now);
                    pen.take(self.pipelines.pictures());
                    pen.sample(texture.set());
                    let first = run.first as u32;
                    pen.draw(pictures, first..first + run.count as u32, 0);
                }
            }
            if let (Some(glyphs), Some(atlas)) = (&mut layer.glyphs, self.textures.atlas()) {
                (atlas.used, glyphs.used) = (now, now);
                pen.take(self.pipelines.glyphs());
                pen.sample(atlas.set());
                pen.draw(glyphs, 0..glyphs.slots, 0);
            }
        }
        pen.draw_calls
    }

    /// Records commands of its own after the frames so far, and waits for all of them.
    pub(crate) fn finish_with(
        &mut self,
        record: impl FnOnce(&ash::Device, vk::CommandBuffer),
    ) -> Result<(), Error> {
        let commands = self.frames.begin()?;
        record(&self.gpu.0.handle, commands);
        self.frames.submit(None, None)?;
        self.frames.finish();
        Ok(())
    }

    /// Waits for the frames so far, and lets go of what only they were using.
    pub fn finish(&mut self) {
        self.frames.finish();
        self.columns.trim();
        self.textures.trim();
        self.staging.trim();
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

/// Records draws, and only the state that changes between them.
struct Pen<'a> {
    device: &'a ash::Device,
    commands: vk::CommandBuffer,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    image: vk::DescriptorSet,
    columns: vk::DescriptorSet,
    draw_calls: u32,
}

impl Pen<'_> {
    fn clip(&self, [x, y, width, height]: [u32; 4]) {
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

    fn tell(&self, layer: &LayerConstants) {
        let (stage, bytes) = (vk::ShaderStageFlags::VERTEX, bytemuck::bytes_of(layer));
        // SAFETY: the buffer is recording, and the layout has one range, of these constants.
        unsafe {
            (self.device).cmd_push_constants(self.commands, self.layout, stage, 0, bytes);
        }
    }

    fn take(&mut self, pipeline: vk::Pipeline) {
        if self.pipeline != pipeline {
            self.pipeline = pipeline;
            let graphics = vk::PipelineBindPoint::GRAPHICS;
            // SAFETY: the buffer is recording a pass that the pipeline was made for.
            unsafe { (self.device).cmd_bind_pipeline(self.commands, graphics, pipeline) };
        }
    }

    fn sample(&mut self, image: vk::DescriptorSet) {
        if self.image != image {
            self.image = image;
            self.bind(0, image);
        }
    }

    fn bind(&self, at: u32, set: vk::DescriptorSet) {
        let graphics = vk::PipelineBindPoint::GRAPHICS;
        // SAFETY: the set is of the kind the layout has there, and `Frames` keeps what it binds.
        unsafe {
            (self.device).cmd_bind_descriptor_sets(
                self.commands,
                graphics,
                self.layout,
                at,
                &[set],
                &[],
            );
        }
    }

    /// Draws slots, each whole or in the four quads that are left around what one ahead hides.
    fn draw(&mut self, span: &Span, slots: Range<u32>, ahead: u32) {
        if self.columns != span.set() {
            self.columns = span.set();
            self.bind(1, self.columns);
        }
        let slots = span.first() + slots.start..span.first() + slots.end;
        let quads = if ahead > 0 { 4 } else { 1 };
        for (vertex, indices) in draws(slots, quads) {
            // SAFETY: the buffer is recording a pass with a pipeline and what it reads bound, and
            // both the slots and the indices are inside their buffers.
            unsafe {
                (self.device).cmd_draw_indexed(self.commands, indices, 1, 0, vertex, ahead);
            }
            self.draw_calls += 1;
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
    use std::time::Duration;

    use aratu_render::Told;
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
        told: Told,
        changes: Changes,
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
                told: Told::default(),
                changes: Changes::default(),
            })
        }

        fn draw(&mut self, scene: &mut Scene, target: usize) {
            self.told.tell(scene, VIEWPORT, &mut self.changes);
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
            self.told.tell(scene, VIEWPORT, &mut self.changes);
            let commands = self.renderer.frames.begin().expect("a frame");
            let copy = [vk::BufferCopy::default().dst_offset(LOAD).size(LOAD)];
            let copied = [vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
            let all = vk::PipelineStageFlags::ALL_COMMANDS;
            let none = vk::DependencyFlags::empty();
            let (device, load) = (&self.renderer.gpu.0.handle, self.load.handle);
            for _ in 0..copies {
                // SAFETY: the buffer is recording, and the load goes after the renderer.
                unsafe {
                    device.cmd_copy_buffer(commands, load, load, &copy);
                    device.cmd_pipeline_barrier(commands, all, all, none, &copied, &[], &[]);
                }
            }
            let (frame, changes) = (self.targets[0].frame(), &mut self.changes);
            let drawn = (self.renderer).record(commands, &frame, Rgba::WHITE, changes);
            drawn.expect("room for the scene");
            let late = self.renderer.frames.next();
            (self.renderer.frames.submit(None, None)).expect("a submission");
            late
        }

        /// Draws in the first target a frame that the GPU takes long to get to, and names it.
        fn draw_late(&mut self, scene: &mut Scene) -> u64 {
            for copies in (3..16).map(|power| 1 << power) {
                self.renderer.finish();
                let late = self.draw_after(scene, copies);
                std::thread::sleep(Duration::from_millis(5));
                self.renderer.frames.follow().expect("a device");
                if self.renderer.frames.uses(late) {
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
        rig.told = Told::default();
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
            assert!(rig.renderer.frames.uses(late), "round {round}: it waited");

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
            let place = |rig: &Rig| rig.renderer.layers[0].quads.as_ref().map(Span::first);
            let first = place(&rig);
            scene[layer].quads.set_style(last, QuadStyle::fill(after));
            rig.draw(&mut scene, 1);
            assert!(rig.renderer.frames.uses(late), "round {round}: it waited");
            assert_eq!(place(&rig), first, "round {round}");

            let shown = [0, 1].map(|target| at(&rig.read(target), 4, 4));
            assert_eq!(shown, [before, after], "round {round}");
            before = after;
        }
    }

    #[test]
    fn what_is_gone_leaves_its_memory_to_what_comes() {
        let Some(mut rig) = Rig::open() else {
            return;
        };
        let mut scene = scene();
        for round in 0..400 {
            let layer = scene.order()[0];
            let rect = Rect::new(0.0, 0.0, 8.0, 8.0);
            let many = 1 + round * 7 % 300;
            let ids: Vec<_> = (0..many)
                .map(|_| scene[layer].quads.insert(rect, QuadStyle::fill(BLUE)))
                .collect();
            rig.draw(&mut scene, 0);
            for id in ids {
                scene[layer].quads.remove(id);
            }
        }
        rig.renderer.finish();
        let blocks = rig.renderer.columns.blocks();
        assert_eq!(blocks, 1, "one block holds so little");
    }
}
