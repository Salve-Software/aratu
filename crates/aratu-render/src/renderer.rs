//! Draws a scene it is told of, through the API of any GPU.

use std::ops::Range;
use std::time::Instant;

use aratu_scene::{AtlasRegion, Guest, Image, PictureRun, Placement, Rect, Rgba, Scene, Track};
use bytemuck::Pod;

use crate::blocks::{Blocks, Part};
use crate::{
    Changes, Gpu, LayerConstants, Looks, Pass, Shader, Start, StoreChange, SyncStats, Texels, Told,
    Viewport, draws,
};

/// Slots of the first block; each one after it is twice as long, up to the longest.
const FIRST_BLOCK: u64 = 2_048;
const LONGEST_BLOCK: u64 = 32_768;
/// The multiple of slots a store starts at.
const ALIGN: u64 = 16;
/// Bytes of a slot in either column.
const SLOT: u64 = size_of::<Rect>() as u64;

/// Where a store is in the columns, and the last frame that was drawn from there.
struct Span<C> {
    part: Part<C>,
    slots: u32,
    used: u64,
}

impl<C> Span<C> {
    /// The bytes that changed, and where in the memory of the columns they go.
    fn writes<'a, S: Pod>(
        &self,
        change: &StoreChange<'a, S>,
    ) -> impl Iterator<Item = (u64, &'a [u8])> + use<'a, C, S> {
        const {
            assert!(
                size_of::<S>() as u64 == SLOT,
                "both columns have the same slots"
            )
        };
        let (first, styles) = (self.part.start(), self.part.block_length() * SLOT);
        change.runs().flat_map(move |told| {
            let at = (first + told.run.slots.start as u64) * SLOT;
            let rects: &[u8] = bytemuck::cast_slice(told.rects);
            let looks: &[u8] = bytemuck::cast_slice(told.styles);
            let columns = [
                (told.run.rects, at, rects),
                (told.run.styles, styles + at, looks),
            ];
            (columns.into_iter()).filter_map(|(changed, at, bytes)| changed.then_some((at, bytes)))
        })
    }
}

/// A texture, its bytes and the last frame that sampled it.
struct Held<T> {
    texture: T,
    bytes: u64,
    used: u64,
}

/// What nothing draws any more but a frame on the GPU may still be using.
#[expect(dead_code, reason = "held only to be dropped later")]
enum Retired<G: Gpu> {
    Columns(Part<G::Columns>),
    Texture(G::Texture),
}

/// What there is on the GPU, and what leaves it with the frames.
struct Memory<G: Gpu> {
    gpu: G,
    blocks: Blocks<G::Columns>,
    retired: Vec<(u64, Retired<G>)>,
}

impl<G: Gpu> Memory<G> {
    fn part(&mut self, slots: u64) -> Result<Part<G::Columns>, G::Error> {
        let make = |count: usize| {
            let length = (FIRST_BLOCK << count.min(16)).min(LONGEST_BLOCK).max(slots);
            Ok((self.gpu.columns(2 * length * SLOT)?, length))
        };
        self.blocks.part(slots, ALIGN, |_| true, make)
    }

    /// Keeps what frame `used` was the last to use until the GPU is done with it.
    fn retire(&mut self, used: u64, retired: Retired<G>) {
        if self.gpu.uses(used) {
            self.retired.push((used, retired));
        }
    }

    /// Writes what changed in a store, or leaves it to the next frame if another still reads it.
    fn take<S: Pod>(
        &mut self,
        store: &mut Option<Span<G::Columns>>,
        change: &StoreChange<'_, S>,
    ) -> Result<(), G::Error> {
        if change.slots == 0 {
            if let Some(gone) = store.take() {
                self.retire(gone.used, Retired::Columns(gone.part));
            }
            return Ok(());
        }
        if let Some(room) = change.room {
            let (part, slots, used) = (self.part(u64::from(room))?, 0, 0);
            if let Some(old) = store.replace(Span { part, slots, used }) {
                self.retire(old.used, Retired::Columns(old.part));
            }
        }
        let Some(span) = store else { return Ok(()) };
        let fits = u64::from(change.slots) <= span.part.length();
        assert!(fits, "a store outgrew its room and nobody told");
        span.slots = change.slots;
        if !self.gpu.uses(span.used) {
            for (at, bytes) in span.writes(change) {
                self.gpu.write(&span.part, at, bytes);
            }
            return Ok(());
        }
        for (at, bytes) in span.writes(change) {
            self.gpu.write_next(&span.part, at, bytes)?;
            span.used = self.gpu.next();
        }
        Ok(())
    }

    fn texture(&mut self, size: [u32; 2], texels: Texels) -> Result<Held<G::Texture>, G::Error> {
        let each = match texels {
            Texels::Mask => 1,
            Texels::Color => 4,
        };
        Ok(Held {
            texture: self.gpu.texture(size, texels)?,
            bytes: each * u64::from(size[0]) * u64::from(size[1]),
            used: 0,
        })
    }

    fn fill(
        &mut self,
        held: &mut Held<G::Texture>,
        region: AtlasRegion,
        rows: &[u8],
    ) -> Result<(), G::Error> {
        held.used = self.gpu.next();
        self.gpu.fill(&mut held.texture, region, rows)
    }

    /// Lets go of what no frame uses any more, but for one block of columns.
    fn trim(&mut self) {
        let gpu = &self.gpu;
        self.retired.retain(|(used, _)| gpu.uses(*used));
        self.blocks.trim();
    }
}

/// The atlas and the images that pictures show, by their slots.
struct Textures<T> {
    atlas: Option<Held<T>>,
    images: Vec<Option<Held<T>>>,
}

impl<T> Textures<T> {
    /// Lets go of the images that left, and brings the ones that come and the glyphs that changed.
    fn take<G: Gpu<Texture = T>>(
        &mut self,
        memory: &mut Memory<G>,
        changes: &Changes,
    ) -> Result<(), G::Error> {
        for slot in changes.gone() {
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
            self.images[at] = Some(Self::bring(memory, image)?);
        }
        let Some(part) = changes.atlas() else {
            return Ok(());
        };
        if part.fresh {
            let atlas = memory.texture(part.size.into(), Texels::Mask)?;
            if let Some(old) = self.atlas.replace(atlas) {
                memory.retire(old.used, Retired::Texture(old.texture));
            }
        }
        match &mut self.atlas {
            Some(atlas) => memory.fill(atlas, part.region, part.texels),
            None => Ok(()),
        }
    }

    fn bring<G: Gpu<Texture = T>>(
        memory: &mut Memory<G>,
        image: &Image,
    ) -> Result<Held<T>, G::Error> {
        let (width, height) = (image.width(), image.height());
        let mut held = memory.texture([width, height], Texels::Color)?;
        let whole = AtlasRegion {
            x: 0,
            y: 0,
            width,
            height,
        };
        memory.fill(&mut held, whole, image.pixels())?;
        Ok(held)
    }

    fn image(&mut self, slot: u32) -> Option<&mut Held<T>> {
        self.images.get_mut(slot as usize)?.as_mut()
    }

    fn bytes(&self) -> u64 {
        let held = self.images.iter().chain([&self.atlas]).flatten();
        held.map(|held| held.bytes).sum()
    }
}

struct DrawnLayer<C> {
    quads: Option<Span<C>>,
    looks: Looks,
    pictures: Option<Span<C>>,
    runs: Vec<PictureRun>,
    glyphs: Option<Span<C>>,
    guest: Option<Guest>,
    place: Placement,
    track: Option<Track>,
}

impl<C> Default for DrawnLayer<C> {
    fn default() -> Self {
        Self {
            quads: None,
            looks: Looks::default(),
            pictures: None,
            runs: Vec::new(),
            glyphs: None,
            guest: None,
            place: Placement::default(),
            track: None,
        }
    }
}

/// Draws a scene it is told of, from columns that layers share and a texture for each image.
pub struct Renderer<G: Gpu> {
    memory: Memory<G>,
    layers: Vec<DrawnLayer<G::Columns>>,
    order: Vec<u32>,
    textures: Textures<G::Texture>,
    viewport: Option<Viewport>,
    opened: Vec<u32>,
}

impl<G: Gpu> Renderer<G> {
    pub fn new(gpu: G) -> Self {
        Self {
            memory: Memory {
                gpu,
                blocks: Blocks::sparing(u64::MAX),
                retired: Vec::new(),
            },
            layers: Vec::new(),
            order: Vec::new(),
            textures: Textures {
                atlas: None,
                images: Vec::new(),
            },
            viewport: None,
            opened: Vec::new(),
        }
    }

    pub fn gpu(&self) -> &G {
        &self.memory.gpu
    }

    pub fn gpu_mut(&mut self) -> &mut G {
        &mut self.memory.gpu
    }

    /// The drawing area of the last frame.
    pub fn viewport(&self) -> Option<Viewport> {
        self.viewport
    }

    /// Has the box of a guest be a hole from the next frame on, for what is under the frame to show
    /// through, or be nothing again.
    pub fn open(&mut self, guest: u32, open: bool) {
        self.opened.retain(|opened| *opened != guest);
        if open {
            self.opened.push(guest);
        }
    }

    /// The guests there were in the last frame drawn, and where their layers were, from the back.
    pub fn guests(&self) -> impl Iterator<Item = (Guest, Placement)> {
        let layers = self.order.iter().map(|index| &self.layers[*index as usize]);
        layers.filter_map(|layer| Some((layer.guest?, layer.place)))
    }

    /// Whether some layer was still on its way along a track in the last frame drawn.
    pub fn is_playing(&self) -> bool {
        self.layers.iter().any(|layer| layer.track.is_some())
    }

    /// Bytes of columns and textures held for the scene.
    pub fn held_bytes(&self) -> u64 {
        self.memory.blocks.units() * 2 * SLOT + self.textures.bytes()
    }

    /// Lets go of what only frames the GPU is done with were using.
    pub fn trim(&mut self) {
        self.memory.trim();
    }

    /// Lets go of what the GPU holds for the scene, which has to be told anew from then on. No
    /// frame may still be on the GPU.
    pub fn release(&mut self) {
        self.viewport = None;
        self.order.clear();
        self.layers.clear();
        self.textures.atlas = None;
        self.textures.images.clear();
        self.memory.retired.clear();
        self.memory.blocks.release();
    }

    /// Brings the GPU what is new in the scene, and leaves the message empty.
    fn take(&mut self, changes: &mut Changes) -> Result<(), G::Error> {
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
            layer.guest = change.guest;
            layer.looks.resize(change.quads.slots as usize);
            for told in change.quads.runs() {
                let first = told.run.slots.start;
                (layer.looks).take(first, told.rects, told.styles, viewport);
            }
            self.memory.take(&mut layer.quads, &change.quads)?;
            self.memory.take(&mut layer.pictures, &change.pictures)?;
            self.memory.take(&mut layer.glyphs, &change.glyphs)?;
            if let Some(shown) = change.shown {
                layer.runs.clear();
                layer.runs.extend_from_slice(shown);
            }
        }
        self.textures.take(&mut self.memory, changes)?;
        changes.clear();
        Ok(())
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

    /// Clears the target and draws the scene as `changes` leave it; returns how many draw calls.
    pub fn draw(
        &mut self,
        target: &G::Target,
        clear: Rgba,
        changes: &mut Changes,
    ) -> Result<u32, G::Error> {
        self.memory.trim();
        self.take(changes)?;
        self.advance(Instant::now());
        let Some(viewport) = self.viewport else {
            self.memory.gpu.pass(target, clear, |_| ())?;
            return Ok(0);
        };
        let layers = self.order.iter().map(|index| &self.layers[*index as usize]);
        let places = layers.map(|layer| (&layer.looks, &layer.place));
        let start = Start::find(viewport, clear, places);
        let now = self.memory.gpu.next();
        let (layers, textures, opened) = (&mut self.layers, &mut self.textures, &self.opened);
        let mut draw_calls = 0;
        self.memory.gpu.pass(target, start.clear, |pass| {
            let mut pen = Pen::new(pass, viewport);
            for (at, index) in self.order.iter().enumerate().skip(start.layer) {
                let layer = &mut layers[*index as usize];
                pen.layer(layer, textures, start.slot(at), now);
                pen.guest(layer, opened);
            }
            draw_calls = pen.draw_calls;
        })?;
        Ok(draw_calls)
    }
}

/// Draws layers in a pass, and tells it only of the state that changes between draws.
struct Pen<'a, G: Gpu, P> {
    pass: &'a mut P,
    viewport: Viewport,
    clip: [u32; 4],
    shader: Option<Shader>,
    columns: *const G::Columns,
    texture: *const G::Texture,
    draw_calls: u32,
}

impl<'a, G: Gpu, P: Pass<G>> Pen<'a, G, P> {
    fn new(pass: &'a mut P, viewport: Viewport) -> Self {
        Self {
            pass,
            viewport,
            clip: [0, 0, viewport.width, viewport.height],
            shader: None,
            columns: std::ptr::null(),
            texture: std::ptr::null(),
            draw_calls: 0,
        }
    }

    /// Draws the boxes of a layer from a slot on, then its pictures and then its glyphs.
    fn layer(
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
        let Some(clip) = clip.map_or(Some(whole), |clip| self.viewport.scissor(clip)) else {
            return;
        };
        if clip != self.clip {
            self.clip = clip;
            self.pass.clip(clip);
        }
        (self.pass).layer(&LayerConstants::new(&layer.place, self.viewport));
        if let Some(quads) = &mut layer.quads {
            quads.used = now;
            let sight = self.viewport.sight(clip, &layer.place);
            (layer.looks).runs(from, sight, &layer.place, |look, ahead, slots| {
                self.take(Shader::of(look, ahead));
                self.draw(quads, slots, ahead);
            });
        }
        if let Some(pictures) = &mut layer.pictures {
            for run in &layer.runs {
                let Some(image) = textures.image(run.image) else {
                    continue;
                };
                (image.used, pictures.used) = (now, now);
                self.take(Shader::Picture);
                self.sample(&image.texture);
                let first = run.first as u32;
                self.draw(pictures, first..first + run.count as u32, 0);
            }
        }
        if let (Some(glyphs), Some(atlas)) = (&mut layer.glyphs, &mut textures.atlas) {
            (atlas.used, glyphs.used) = (now, now);
            self.take(Shader::Glyph);
            self.sample(&atlas.texture);
            self.draw(glyphs, 0..glyphs.slots, 0);
        }
    }

    /// Leaves a hole where the guest of a layer that was just drawn is, if it is open.
    fn guest(&mut self, layer: &DrawnLayer<G::Columns>, opened: &[u32]) {
        let guest = layer.guest.filter(|guest| opened.contains(&guest.number));
        let (Some(Guest { slot, .. }), Some(quads)) = (guest, &layer.quads) else {
            return;
        };
        let clip = layer.place.clip;
        let is_seen = clip.is_none_or(|clip| self.viewport.scissor(clip).is_some());
        if is_seen && layer.place.opacity > 0.0 {
            self.take(Shader::Hole);
            self.draw(quads, slot..slot + 1, 0);
        }
    }

    fn take(&mut self, shader: Shader) {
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

    /// Draws slots, each whole or in the four quads that are left around what one ahead hides.
    fn draw(&mut self, span: &Span<G::Columns>, slots: Range<u32>, ahead: u32) {
        let columns: &G::Columns = &span.part;
        if !std::ptr::eq(self.columns, columns) {
            self.columns = columns;
            self.pass.columns(columns);
        }
        let first = span.part.start() as u32;
        let quads = if ahead > 0 { 4 } else { 1 };
        for (vertex, corners) in draws(first + slots.start..first + slots.end, quads) {
            self.pass.draw(vertex, corners, ahead);
            self.draw_calls += 1;
        }
    }
}

/// A renderer on the thread that changes the scene, and the message on its way to it.
pub struct SceneRenderer<G: Gpu> {
    renderer: Renderer<G>,
    told: Told,
    changes: Changes,
}

impl<G: Gpu> SceneRenderer<G> {
    pub fn new(gpu: G) -> Self {
        Self {
            renderer: Renderer::new(gpu),
            told: Told::default(),
            changes: Changes::default(),
        }
    }

    pub fn renderer(&self) -> &Renderer<G> {
        &self.renderer
    }

    pub fn gpu_mut(&mut self) -> &mut G {
        self.renderer.gpu_mut()
    }

    /// As `Renderer::open`.
    pub fn open(&mut self, guest: u32, open: bool) {
        self.renderer.open(guest, open);
    }

    /// Copies what is new in the scene for the next `draw`, and leaves it clean.
    pub fn sync(&mut self, scene: &mut Scene, viewport: Viewport) -> SyncStats {
        self.told.tell(scene, viewport, &mut self.changes)
    }

    /// Clears the target and draws the scene from the last `sync`; returns how many draw calls.
    pub fn draw(&mut self, target: &G::Target, clear: Rgba) -> Result<u32, G::Error> {
        self.renderer.draw(target, clear, &mut self.changes)
    }

    /// Lets go of what the GPU holds for the scene; the next `sync` brings all of it back. No frame
    /// may still be on the GPU.
    pub fn release(&mut self) {
        self.renderer.release();
        self.told = Told::default();
        self.changes.clear();
    }
}
