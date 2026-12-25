//! Draws a scene from its changes, on any GPU API.

use std::ops::Range;
use std::time::Instant;

use aratu_scene::{
    Image, NativeViewFrame, PictureRun, Placement, Rect, Rgba, Scene, TexelRegion, Track,
};
use bytemuck::Pod;

use crate::blocks::{Allocation, BlockAllocator};
use crate::{
    BoxPlan, ChangeTracker, FrameBackdrop, Gpu, LayerConstants, Pass, SceneChanges, Shader,
    StoreChange, SyncStats, TexelFormat, Viewport, draw_calls,
};

const FIRST_BLOCK: u64 = 2_048;
const LONGEST_BLOCK: u64 = 32_768;
const ALIGN: u64 = 16;
const SLOT_BYTES: u64 = size_of::<Rect>() as u64;

struct StoreSpan<C> {
    part: Allocation<C>,
    slots: u32,
    used: u64,
}

impl<C> StoreSpan<C> {
    fn dirty_writes<'a, S: Pod>(
        &self,
        change: &StoreChange<'a, S>,
    ) -> impl Iterator<Item = (u64, &'a [u8])> + use<'a, C, S> {
        const {
            assert!(
                size_of::<S>() as u64 == SLOT_BYTES,
                "both columns have the same slots"
            );
        };
        let (first, styles) = (self.part.start(), self.part.block_length() * SLOT_BYTES);
        change.runs().flat_map(move |update| {
            let at = (first + update.run.slots.start as u64) * SLOT_BYTES;
            let rects: &[u8] = bytemuck::cast_slice(update.rects);
            let plan: &[u8] = bytemuck::cast_slice(update.styles);
            let columns = [
                (update.run.rects, at, rects),
                (update.run.styles, styles + at, plan),
            ];
            (columns.into_iter()).filter_map(|(changed, at, bytes)| changed.then_some((at, bytes)))
        })
    }
}

struct HeldTexture<T> {
    texture: T,
    bytes: u64,
    used: u64,
}

#[expect(dead_code, reason = "held only to be dropped later")]
enum Retired<G: Gpu> {
    Columns(Allocation<G::Columns>),
    Texture(G::Texture),
}

struct GpuMemory<G: Gpu> {
    gpu: G,
    blocks: BlockAllocator<G::Columns>,
    retired: Vec<(u64, Retired<G>)>,
}

impl<G: Gpu> GpuMemory<G> {
    fn allocate_columns(&mut self, slots: u64) -> Result<Allocation<G::Columns>, G::Error> {
        let make = |count: usize| {
            let length = (FIRST_BLOCK << count.min(16)).min(LONGEST_BLOCK).max(slots);
            Ok((self.gpu.columns(2 * length * SLOT_BYTES)?, length))
        };
        self.blocks.allocate(slots, ALIGN, |_| true, make)
    }

    fn retire(&mut self, used: u64, retired: Retired<G>) {
        if self.gpu.is_in_flight(used) {
            self.retired.push((used, retired));
        }
    }

    fn write_store<S: Pod>(
        &mut self,
        store: &mut Option<StoreSpan<G::Columns>>,
        change: &StoreChange<'_, S>,
    ) -> Result<(), G::Error> {
        if change.slots == 0 {
            if let Some(gone) = store.take() {
                self.retire(gone.used, Retired::Columns(gone.part));
            }
            return Ok(());
        }
        if let Some(room) = change.room {
            let (part, slots, used) = (self.allocate_columns(u64::from(room))?, 0, 0);
            if let Some(old) = store.replace(StoreSpan { part, slots, used }) {
                self.retire(old.used, Retired::Columns(old.part));
            }
        }
        let Some(span) = store else { return Ok(()) };
        let fits = u64::from(change.slots) <= span.part.length();
        assert!(fits, "a store outgrew its room without a new part");
        span.slots = change.slots;
        if !self.gpu.is_in_flight(span.used) {
            for (at, bytes) in span.dirty_writes(change) {
                self.gpu.write(&span.part, at, bytes);
            }
            return Ok(());
        }
        for (at, bytes) in span.dirty_writes(change) {
            self.gpu.stage_write(&span.part, at, bytes)?;
            span.used = self.gpu.next_frame();
        }
        Ok(())
    }

    fn texture(
        &mut self,
        size: [u32; 2],
        texels: TexelFormat,
    ) -> Result<HeldTexture<G::Texture>, G::Error> {
        let each = match texels {
            TexelFormat::Mask => 1,
            TexelFormat::Color => 4,
        };
        Ok(HeldTexture {
            texture: self.gpu.texture(size, texels)?,
            bytes: each * u64::from(size[0]) * u64::from(size[1]),
            used: 0,
        })
    }

    fn fill(
        &mut self,
        held: &mut HeldTexture<G::Texture>,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), G::Error> {
        held.used = self.gpu.next_frame();
        self.gpu.upload_texels(&mut held.texture, region, rows)
    }

    fn refill(
        &mut self,
        held: &mut HeldTexture<G::Texture>,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), G::Error> {
        if !self.gpu.is_in_flight(held.used) {
            return self.fill(held, region, rows);
        }
        held.used = self.gpu.next_frame();
        self.gpu.stage_texels(&mut held.texture, region, rows)
    }

    fn trim(&mut self) {
        let gpu = &self.gpu;
        self.retired.retain(|(used, _)| gpu.is_in_flight(*used));
        self.blocks.trim();
    }
}

struct Textures<T> {
    atlas: Option<HeldTexture<T>>,
    images: Vec<Option<HeldTexture<T>>>,
}

impl<T> Textures<T> {
    fn update<G: Gpu<Texture = T>>(
        &mut self,
        memory: &mut GpuMemory<G>,
        changes: &SceneChanges,
    ) -> Result<(), G::Error> {
        for slot in changes.removed_images() {
            let held = self.images.get_mut(*slot as usize).and_then(Option::take);
            if let Some(gone) = held {
                memory.retire(gone.used, Retired::Texture(gone.texture));
            }
        }
        for (slot, image) in changes.images() {
            let at = *slot as usize;
            if at >= self.images.len() {
                self.images.resize_with(at + 1, || None);
            }
            let uploaded = Self::upload_image(memory, image)?;
            if let Some(old) = self.images[at].replace(uploaded) {
                memory.retire(old.used, Retired::Texture(old.texture));
            }
        }
        for change in changes.image_changes() {
            if let Some(held) = self.image(change.slot) {
                memory.refill(held, change.region, change.rows)?;
            }
        }
        let Some(part) = changes.atlas() else {
            return Ok(());
        };
        if part.fresh {
            let atlas = memory.texture(part.size.into(), TexelFormat::Mask)?;
            if let Some(old) = self.atlas.replace(atlas) {
                memory.retire(old.used, Retired::Texture(old.texture));
            }
        }
        let Some(atlas) = &mut self.atlas else {
            return Ok(());
        };
        let mut packed = Vec::with_capacity((part.region.width * part.region.height) as usize);
        for row in part.texels.rows(part.region) {
            packed.extend_from_slice(row);
        }
        memory.fill(atlas, part.region, &packed)
    }

    fn upload_image<G: Gpu<Texture = T>>(
        memory: &mut GpuMemory<G>,
        image: &Image,
    ) -> Result<HeldTexture<T>, G::Error> {
        if let Some(texture) = memory.gpu.texture_over(image) {
            return Ok(HeldTexture {
                texture,
                bytes: 0,
                used: 0,
            });
        }
        let (width, height) = (image.width(), image.height());
        let mut held = memory.texture([width, height], TexelFormat::Color)?;
        let whole = TexelRegion {
            x: 0,
            y: 0,
            width,
            height,
        };
        memory.fill(&mut held, whole, &image.pixels())?;
        Ok(held)
    }

    fn image(&mut self, slot: u32) -> Option<&mut HeldTexture<T>> {
        self.images.get_mut(slot as usize)?.as_mut()
    }

    fn bytes(&self) -> u64 {
        let held = self.images.iter().chain([&self.atlas]).flatten();
        held.map(|held| held.bytes).sum()
    }
}

struct DrawnLayer<C> {
    quads: Option<StoreSpan<C>>,
    plan: BoxPlan,
    pictures: Option<StoreSpan<C>>,
    runs: Vec<PictureRun>,
    glyphs: Option<StoreSpan<C>>,
    native_view: Option<NativeViewFrame>,
    place: Placement,
    track: Option<Track>,
}

impl<C> Default for DrawnLayer<C> {
    fn default() -> Self {
        Self {
            quads: None,
            plan: BoxPlan::default(),
            pictures: None,
            runs: Vec::new(),
            glyphs: None,
            native_view: None,
            place: Placement::default(),
            track: None,
        }
    }
}

/// Draws a scene from buffers shared by its layers and a texture per image.
pub struct Renderer<G: Gpu> {
    memory: GpuMemory<G>,
    layers: Vec<DrawnLayer<G::Columns>>,
    order: Vec<u32>,
    textures: Textures<G::Texture>,
    viewport: Option<Viewport>,
    holes: Vec<u32>,
}

impl<G: Gpu> Renderer<G> {
    pub fn new(gpu: G) -> Self {
        Self {
            memory: GpuMemory {
                gpu,
                blocks: BlockAllocator::with_spare(u64::MAX),
                retired: Vec::new(),
            },
            layers: Vec::new(),
            order: Vec::new(),
            textures: Textures {
                atlas: None,
                images: Vec::new(),
            },
            viewport: None,
            holes: Vec::new(),
        }
    }

    pub fn gpu(&self) -> &G {
        &self.memory.gpu
    }

    pub fn gpu_mut(&mut self) -> &mut G {
        &mut self.memory.gpu
    }

    /// Returns the viewport of the last frame.
    pub fn viewport(&self) -> Option<Viewport> {
        self.viewport
    }

    /// Shows or hides the hole for a native view, from the next frame on.
    pub fn set_hole(&mut self, view: u32, open: bool) {
        self.holes.retain(|hole| *hole != view);
        if open {
            self.holes.push(view);
        }
    }

    /// Returns the native views of the last frame and the placement of their layers, back to front.
    pub fn native_views(&self) -> impl Iterator<Item = (NativeViewFrame, Placement)> {
        let layers = self.order.iter().map(|index| &self.layers[*index as usize]);
        layers.filter_map(|layer| Some((layer.native_view?, layer.place)))
    }

    /// Returns whether a layer was still moving along a track in the last frame.
    pub fn is_playing(&self) -> bool {
        self.layers.iter().any(|layer| layer.track.is_some())
    }

    /// Returns the bytes of buffers and textures held.
    pub fn held_bytes(&self) -> u64 {
        self.memory.blocks.capacity() * 2 * SLOT_BYTES + self.textures.bytes()
    }

    /// Frees what only completed frames were using.
    pub fn trim(&mut self) {
        self.memory.trim();
    }

    /// Frees everything; the scene must be sent again. No frame may be in flight.
    pub fn release(&mut self) {
        self.viewport = None;
        self.order.clear();
        self.layers.clear();
        self.textures.atlas = None;
        self.textures.images.clear();
        self.memory.retired.clear();
        self.memory.blocks.free_empty();
    }

    fn apply(&mut self, changes: &mut SceneChanges) -> Result<(), G::Error> {
        let Some(viewport) = changes.viewport() else {
            return Ok(());
        };
        self.viewport = Some(viewport);
        self.order.clear();
        self.order.extend_from_slice(changes.order());
        for change in changes.layers() {
            if change.index >= self.layers.len() {
                (self.layers).resize_with(change.index + 1, DrawnLayer::default);
            }
            let layer = &mut self.layers[change.index];
            layer.place = change.place;
            layer.track = change.track.cloned();
            layer.native_view = change.native_view;
            layer.plan.resize(change.quads.slots as usize);
            for update in change.quads.runs() {
                let first = update.run.slots.start;
                (layer.plan).update_pages(first, update.rects, update.styles, viewport);
            }
            self.memory.write_store(&mut layer.quads, &change.quads)?;
            self.memory
                .write_store(&mut layer.pictures, &change.pictures)?;
            self.memory.write_store(&mut layer.glyphs, &change.glyphs)?;
            if let Some(shown) = change.shown {
                layer.runs.clear();
                layer.runs.extend_from_slice(shown);
            }
        }
        self.textures.update(&mut self.memory, changes)?;
        changes.clear();
        Ok(())
    }

    fn advance_tracks(&mut self, now: Instant) {
        for layer in &mut self.layers {
            let Some(track) = &layer.track else { continue };
            layer.place = track.at(now);
            if now >= track.end() {
                layer.track = None;
            }
        }
    }

    /// Applies the changes and draws the scene; returns the number of draw calls.
    pub fn draw(
        &mut self,
        target: &G::Target,
        clear: Rgba,
        changes: &mut SceneChanges,
    ) -> Result<u32, G::Error> {
        self.memory.trim();
        self.apply(changes)?;
        self.advance_tracks(Instant::now());
        let Some(viewport) = self.viewport else {
            self.memory.gpu.render_pass(target, clear, |_| ())?;
            return Ok(0);
        };
        let layers = self.order.iter().map(|index| &self.layers[*index as usize]);
        let places = layers.map(|layer| (&layer.plan, &layer.place));
        let start = FrameBackdrop::find(viewport, clear, places);
        let now = self.memory.gpu.next_frame();
        let (layers, textures, holes) = (&mut self.layers, &mut self.textures, &self.holes);
        let mut draw_calls = 0;
        self.memory.gpu.render_pass(target, start.clear, |pass| {
            let mut pen = LayerPainter::new(pass, viewport);
            for (at, index) in self.order.iter().enumerate().skip(start.layer) {
                let layer = &mut layers[*index as usize];
                pen.draw_layer(layer, textures, start.slot(at), now);
                pen.cut_hole(layer, holes);
            }
            draw_calls = pen.draw_calls;
        })?;
        Ok(draw_calls)
    }
}

struct LayerPainter<'a, G: Gpu, P> {
    pass: &'a mut P,
    viewport: Viewport,
    clip: [u32; 4],
    in_corners: bool,
    shader: Option<Shader>,
    columns: *const G::Columns,
    texture: *const G::Texture,
    draw_calls: u32,
}

impl<'a, G: Gpu, P: Pass<G>> LayerPainter<'a, G, P> {
    fn new(pass: &'a mut P, viewport: Viewport) -> Self {
        Self {
            pass,
            viewport,
            clip: [0, 0, viewport.width, viewport.height],
            in_corners: false,
            shader: None,
            columns: std::ptr::null(),
            texture: std::ptr::null(),
            draw_calls: 0,
        }
    }

    fn draw_layer(
        &mut self,
        layer: &mut DrawnLayer<G::Columns>,
        textures: &mut Textures<G::Texture>,
        from: u32,
        now: u64,
    ) {
        let whole = [0, 0, self.viewport.width, self.viewport.height];
        let is_empty = layer.quads.is_none() && layer.pictures.is_none() && layer.glyphs.is_none();
        if is_empty || layer.place.opacity <= 0.0 {
            return;
        }
        let clip = layer.place.clip;
        let Some(clip) = clip.map_or(Some(whole), |clip| self.viewport.scissor(clip.rect)) else {
            return;
        };
        if clip != self.clip {
            self.clip = clip;
            self.pass.clip(clip);
        }
        self.in_corners = layer.place.has_round_clip();
        (self.pass).layer(&LayerConstants::new(&layer.place, self.viewport));
        if let Some(quads) = &mut layer.quads {
            quads.used = now;
            let sight = self.viewport.visible_rect(clip, &layer.place);
            (layer.plan).runs(from, sight, &layer.place, |shader, ahead, slots| {
                self.bind(Shader::for_box(shader, ahead));
                self.draw_slots(quads, slots, ahead);
            });
        }
        if let Some(pictures) = &mut layer.pictures {
            for run in &layer.runs {
                let Some(image) = textures.image(run.image) else {
                    continue;
                };
                (image.used, pictures.used) = (now, now);
                self.bind(Shader::Picture);
                self.sample(&image.texture);
                let first = run.first as u32;
                self.draw_slots(pictures, first..first + run.count as u32, 0);
            }
        }
        if let (Some(glyphs), Some(atlas)) = (&mut layer.glyphs, &mut textures.atlas) {
            (atlas.used, glyphs.used) = (now, now);
            self.bind(Shader::Glyph);
            self.sample(&atlas.texture);
            self.draw_slots(glyphs, 0..glyphs.slots, 0);
        }
    }

    fn cut_hole(&mut self, layer: &DrawnLayer<G::Columns>, holes: &[u32]) {
        let view = layer
            .native_view
            .filter(|view| holes.contains(&view.number));
        let (Some(NativeViewFrame { slot, .. }), Some(quads)) = (view, &layer.quads) else {
            return;
        };
        let clip = layer.place.clip;
        let is_seen = clip.is_none_or(|clip| self.viewport.scissor(clip.rect).is_some());
        if is_seen && layer.place.opacity > 0.0 {
            self.in_corners = layer.place.has_round_clip();
            self.bind(Shader::Hole);
            self.draw_slots(quads, slot..slot + 1, 0);
        }
    }

    fn bind(&mut self, shader: Shader) {
        let shader = if self.in_corners {
            shader.in_corners()
        } else {
            shader
        };
        if self.shader != Some(shader) {
            self.shader = Some(shader);
            self.pass.shader(shader);
        }
    }

    fn sample(&mut self, texture: &G::Texture) {
        if !std::ptr::eq(self.texture, texture) {
            self.texture = texture;
            self.pass.texture(texture);
        }
    }

    fn draw_slots(&mut self, span: &StoreSpan<G::Columns>, slots: Range<u32>, ahead: u32) {
        let columns: &G::Columns = &span.part;
        if !std::ptr::eq(self.columns, columns) {
            self.columns = columns;
            self.pass.columns(columns);
        }
        let first = span.part.start() as u32;
        let quads = if ahead > 0 { 4 } else { 1 };
        for (vertex, corners) in draw_calls(first + slots.start..first + slots.end, quads) {
            self.pass.draw(vertex, corners, ahead);
            self.draw_calls += 1;
        }
    }
}

/// A renderer that runs on the same thread as the scene.
pub struct SceneRenderer<G: Gpu> {
    renderer: Renderer<G>,
    tracker: ChangeTracker,
    changes: SceneChanges,
}

impl<G: Gpu> SceneRenderer<G> {
    pub fn new(gpu: G) -> Self {
        Self {
            renderer: Renderer::new(gpu),
            tracker: ChangeTracker::default(),
            changes: SceneChanges::default(),
        }
    }

    pub fn renderer(&self) -> &Renderer<G> {
        &self.renderer
    }

    pub fn gpu_mut(&mut self) -> &mut G {
        self.renderer.gpu_mut()
    }

    /// Shows or hides the hole for a native view, from the next frame on.
    pub fn set_hole(&mut self, view: u32, open: bool) {
        self.renderer.set_hole(view, open);
    }

    /// Collects the changes of the scene for the next `draw` and marks it clean.
    pub fn sync(&mut self, scene: &mut Scene, viewport: Viewport) -> SyncStats {
        self.tracker
            .collect(scene, viewport, Instant::now(), &mut self.changes)
    }

    /// Draws the scene from the last `sync` and returns the number of draw calls.
    pub fn draw(&mut self, target: &G::Target, clear: Rgba) -> Result<u32, G::Error> {
        self.renderer.draw(target, clear, &mut self.changes)
    }

    /// Frees the GPU memory of the scene; the next `sync` sends it again. No frame may be in
    /// flight.
    pub fn release(&mut self) {
        self.renderer.release();
        self.tracker = ChangeTracker::default();
        self.changes.clear();
    }
}
