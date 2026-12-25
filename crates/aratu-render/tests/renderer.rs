//! Tests the renderer on a fake GPU that completes its frames as late as allowed.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use aratu_render::{
    Arcs, ChangeTracker, Gpu, LayerConstants, Pass, Renderer, SceneChanges, SceneMirror, Shader,
    TexelFormat, Viewport,
};
use aratu_scene::{
    Atlas, AtlasChange, Clip, Corners, GlyphStyle, Image, ImageId, ImageStyle, Layer, LayerId,
    MaskPart, Masking, PictureId, PictureRun, Placement, QuadStyle, Rect, Rgba, Scene, Store,
    TexelRegion, Transform,
};

const VIEWPORT: Viewport = Viewport {
    width: 400,
    height: 400,
    scale: 4.0,
};
const SIDE: f32 = 100.0;
const RADIUS: f32 = 10.0;
const ARCS_AT_THE_TOP: Arcs = Arcs {
    x: [40.0, 360.0, 0.0, 0.0],
    y: [40.0, 40.0, 0.0, 0.0],
    radius: [40.0, 40.0, 1e9, 1e9],
};
const SLOT: u64 = 16;
const LATE: usize = 3;

type Memory = Rc<RefCell<Vec<u8>>>;

#[derive(Clone)]
struct Sheet {
    width: usize,
    each: usize,
    texels: Memory,
}

impl Sheet {
    fn rows(&self, [x, y, width, height]: [usize; 4]) -> Vec<u8> {
        let texels = self.texels.borrow();
        let rows = (y..y + height).map(|row| (row * self.width + x) * self.each);
        rows.flat_map(|at| texels[at..at + width * self.each].to_vec())
            .collect()
    }
}

#[derive(Debug, PartialEq)]
enum Thing {
    Layer(LayerConstants, [u32; 4]),
    Box(Rect, QuadStyle),
    Picture(Rect, ImageStyle, Vec<u8>),
    Glyph(Rect, GlyphStyle, Vec<u8>),
}

struct Draw {
    layer: LayerConstants,
    clip: [u32; 4],
    shader: Shader,
    columns: Memory,
    sheet: Option<Sheet>,
    slots: Range<u64>,
}

impl Draw {
    fn reads(&self) -> [Range<u64>; 2] {
        let half = self.columns.borrow().len() as u64 / 2;
        [0, half].map(|first| first + self.slots.start * SLOT..first + self.slots.end * SLOT)
    }

    fn run(&self, shown: &mut Vec<Thing>) {
        if let Some(layer) = changed_layer(shown, Thing::Layer(self.layer, self.clip)) {
            shown.push(layer);
        }
        let columns = self.columns.borrow();
        let half = columns.len() as u64 / 2;
        for slot in self.slots.clone() {
            let cell = |first: u64| {
                let at = (first + slot * SLOT) as usize;
                &columns[at..at + SLOT as usize]
            };
            let rect: Rect = bytemuck::pod_read_unaligned(cell(0));
            if rect.w <= 0.0 || rect.h <= 0.0 {
                continue;
            }
            let rows = |region: [usize; 4]| self.sheet.as_ref().expect("a texture").rows(region);
            shown.push(match self.shader {
                Shader::Picture | Shader::PictureInCorners => {
                    let style: ImageStyle = bytemuck::pod_read_unaligned(cell(half));
                    Thing::Picture(rect, style, rows([0, 0, 2, 2]))
                }
                Shader::Glyph | Shader::GlyphInCorners => {
                    let style: GlyphStyle = bytemuck::pod_read_unaligned(cell(half));
                    Thing::Glyph(rect, style, rows(style.atlas.map(usize::from)))
                }
                _ => {
                    let style = bytemuck::pod_read_unaligned(cell(half));
                    Thing::Box(rect, style)
                }
            });
        }
    }
}

struct Write {
    columns: Memory,
    at: u64,
    bytes: Vec<u8>,
}

impl Sheet {
    fn writes(&self, region: TexelRegion, rows: &[u8]) -> impl Iterator<Item = Write> {
        let row = region.width as usize * self.each;
        assert_eq!(rows.len(), row * region.height as usize);
        let rows = (region.y as usize..).zip(rows.chunks_exact(row));
        rows.map(move |(y, texels)| Write {
            columns: Rc::clone(&self.texels),
            at: ((y * self.width + region.x as usize) * self.each) as u64,
            bytes: texels.to_vec(),
        })
    }
}

impl Write {
    fn run(&self) {
        let at = self.at as usize;
        self.columns.borrow_mut()[at..at + self.bytes.len()].copy_from_slice(&self.bytes);
    }
}

#[derive(Default)]
struct Fake {
    given: u64,
    done: u64,
    waiting: Vec<Write>,
    frames: VecDeque<(Vec<Write>, Vec<Draw>)>,
    shown: Vec<Vec<Thing>>,
    made: usize,
    canvases: Vec<Memory>,
    apart: Vec<Vec<Shader>>,
}

impl Fake {
    fn run(&mut self) {
        let (writes, draws) = self.frames.pop_front().expect("a frame");
        writes.iter().for_each(Write::run);
        let mut shown = Vec::new();
        for draw in draws {
            draw.run(&mut shown);
        }
        self.shown.push(shown);
        self.done += 1;
    }
}

struct FakePass<'a> {
    layer: LayerConstants,
    clip: [u32; 4],
    shader: Option<Shader>,
    columns: Option<Memory>,
    sheet: Option<Sheet>,
    draws: &'a mut Vec<Draw>,
}

impl<'a> FakePass<'a> {
    fn new(draws: &'a mut Vec<Draw>) -> Self {
        Self {
            layer: bytemuck::Zeroable::zeroed(),
            clip: [0, 0, VIEWPORT.width, VIEWPORT.height],
            shader: None,
            columns: None,
            sheet: None,
            draws,
        }
    }
}

impl Gpu for Fake {
    type Error = ();
    type Columns = Memory;
    type Texture = Sheet;
    type Target = ();
    type Pass<'a> = FakePass<'a>;

    fn next_frame(&self) -> u64 {
        self.given + 1
    }

    fn is_in_flight(&self, frame: u64) -> bool {
        frame > self.done
    }

    fn columns(&mut self, bytes: u64) -> Result<Memory, ()> {
        self.made += 1;
        Ok(Rc::new(RefCell::new(vec![0; bytes as usize])))
    }

    fn write(&mut self, columns: &Memory, at: u64, bytes: &[u8]) {
        let ends = at..at + bytes.len() as u64;
        for draw in self.frames.iter().flat_map(|(_, draws)| draws) {
            let is_read = |read: Range<u64>| read.start < ends.end && ends.start < read.end;
            let same = Rc::ptr_eq(&draw.columns, columns);
            assert!(
                !same || !draw.reads().into_iter().any(is_read),
                "it is read"
            );
        }
        columns.borrow_mut()[at as usize..ends.end as usize].copy_from_slice(bytes);
    }

    fn stage_write(&mut self, columns: &Memory, at: u64, bytes: &[u8]) -> Result<(), ()> {
        self.waiting.push(Write {
            columns: Rc::clone(columns),
            at,
            bytes: bytes.to_vec(),
        });
        Ok(())
    }

    fn texture(&mut self, [width, height]: [u32; 2], texels: TexelFormat) -> Result<Sheet, ()> {
        let each = if texels == TexelFormat::Color { 4 } else { 1 };
        let width = width as usize;
        let texels = Rc::new(RefCell::new(vec![9; width * height as usize * each]));
        Ok(Sheet {
            width,
            each,
            texels,
        })
    }

    fn upload_texels(
        &mut self,
        sheet: &mut Sheet,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), ()> {
        for draw in self.frames.iter().flat_map(|(_, draws)| draws) {
            let sampled = draw
                .sheet
                .as_ref()
                .filter(|_| matches!(draw.shader, Shader::Picture | Shader::PictureInCorners));
            let is_same = |sampled: &Sheet| Rc::ptr_eq(&sampled.texels, &sheet.texels);
            assert!(!sampled.is_some_and(is_same), "it is sampled");
        }
        sheet.writes(region, rows).for_each(|write| write.run());
        Ok(())
    }

    fn stage_texels(
        &mut self,
        sheet: &mut Sheet,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), ()> {
        self.waiting.extend(sheet.writes(region, rows));
        Ok(())
    }

    fn canvas(&mut self, size: [u32; 2]) -> Result<Sheet, ()> {
        let sheet = self.texture(size, TexelFormat::Color)?;
        self.canvases.push(Rc::clone(&sheet.texels));
        Ok(sheet)
    }

    fn draw_apart(
        &mut self,
        (): &(),
        canvas: &Sheet,
        draw: impl FnOnce(&mut FakePass<'_>),
    ) -> Result<(), ()> {
        let is_known = |known: &Memory| Rc::ptr_eq(known, &canvas.texels);
        assert!(self.canvases.iter().any(is_known));
        let mut draws = Vec::new();
        draw(&mut FakePass::new(&mut draws));
        let shaders = draws.iter().map(|draw| draw.shader);
        self.apart.push(shaders.collect());
        Ok(())
    }

    fn render_pass(
        &mut self,
        (): &(),
        _: Rgba,
        draw: impl FnOnce(&mut FakePass<'_>),
    ) -> Result<(), ()> {
        let mut draws = Vec::new();
        draw(&mut FakePass::new(&mut draws));
        self.frames
            .push_back((std::mem::take(&mut self.waiting), draws));
        self.given += 1;
        Ok(())
    }
}

impl Pass<Fake> for FakePass<'_> {
    fn clip(&mut self, area: [u32; 4]) {
        assert_ne!(area, self.clip, "set only when it changes");
        self.clip = area;
    }

    fn layer(&mut self, layer: &LayerConstants) {
        self.layer = *layer;
    }

    fn shader(&mut self, shader: Shader) {
        assert_ne!(self.shader, Some(shader), "set only when it changes");
        self.shader = Some(shader);
    }

    fn columns(&mut self, columns: &Memory) {
        self.columns = Some(Rc::clone(columns));
    }

    fn texture(&mut self, sheet: &Sheet) {
        self.sheet = Some(sheet.clone());
    }

    fn draw(&mut self, vertex: i32, corners: u32, ahead: u32) {
        let shader = self.shader.expect("a shader");
        let is_cut = matches!(shader, Shader::RichCut | Shader::WholeCut);
        assert_eq!(is_cut, ahead > 0);
        let in_corners = shader as usize >= Shader::BoxInCorners as usize;
        let in_corners = in_corners && shader.uses_columns();
        assert_eq!(in_corners, self.layer.arcs != Arcs::NONE);
        let quads = if is_cut { 4 } else { 1 };
        let first = vertex as u64 / 4 / quads;
        self.draws.push(Draw {
            layer: self.layer,
            clip: self.clip,
            shader,
            columns: self.columns.clone().unwrap_or_default(),
            sheet: self.sheet.clone(),
            slots: first..first + u64::from(corners) / 6 / quads,
        });
    }
}

fn changed_layer(shown: &[Thing], layer: Thing) -> Option<Thing> {
    let mut layers = shown.iter().rev();
    let last = layers.find(|thing| matches!(thing, Thing::Layer(..)));
    (last != Some(&layer)).then_some(layer)
}

fn wanted(scene: &Scene) -> Vec<Thing> {
    let mut shown = Vec::new();
    for id in scene.order() {
        let layer = &scene[*id];
        let first = shown.len();
        shown.extend(boxes(layer));
        let mut runs: Vec<PictureRun> = Vec::new();
        layer.pictures.runs(&mut runs);
        for run in runs {
            let Some((_, image)) = scene.images.slot(run.image) else {
                continue;
            };
            let slots = run.first..run.first + run.count;
            for (rect, style) in seen(&layer.pictures)
                .filter(|(slot, _)| slots.contains(slot))
                .map(|(_, thing)| thing)
            {
                shown.push(Thing::Picture(rect, style, image.pixels().to_vec()));
            }
        }
        for (_, (rect, style)) in seen(&layer.glyphs) {
            let rows = scene.atlas.texels().rows(style.atlas.into());
            shown.push(Thing::Glyph(rect, style, rows.flatten().copied().collect()));
        }
        if shown.len() > first {
            let Placement {
                clip,
                offset,
                stretch,
                transform,
                opacity,
            } = layer.placement();
            let arcs = if clip.is_some_and(|clip| clip.is_round()) {
                ARCS_AT_THE_TOP
            } else {
                Arcs::NONE
            };
            let clip = clip.and_then(|clip| VIEWPORT.scissor(clip.rect));
            let Transform { matrix, translate } = transform;
            assert_eq!((matrix, translate), ([1.0, 0.0, 0.0, 1.0], [0.0; 2]));
            let points = 2.0 / SIDE;
            let constants = LayerConstants {
                across: [points, 0.0],
                down: [0.0, points],
                offset,
                translate: [-1.0; 2],
                pixel: 0.25,
                opacity,
                stretch,
                arcs,
            };
            let whole = [0, 0, VIEWPORT.width, VIEWPORT.height];
            let layer = Thing::Layer(constants, clip.unwrap_or(whole));
            if let Some(layer) = changed_layer(&shown[..first], layer) {
                shown.insert(first, layer);
            }
        }
    }
    shown
}

fn seen<S: Copy + Default + PartialEq>(
    store: &Store<S>,
) -> impl Iterator<Item = (usize, (Rect, S))> + '_ {
    let slots = store
        .rects()
        .iter()
        .copied()
        .zip(store.styles().iter().copied());
    slots.enumerate().filter(|(_, (rect, _))| rect.w > 0.0)
}

fn boxes(layer: &Layer) -> impl Iterator<Item = Thing> + '_ {
    seen(&layer.quads).map(|(_, (rect, style))| Thing::Box(rect, style))
}

struct Random(u32);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % end
    }

    fn rect(&mut self) -> Rect {
        let [w, h] = [(); 2].map(|()| 1.0 + self.below([8, 90][self.0 as usize >> 20 & 1]) as f32);
        let x = self.below((SIDE - w) as usize) as f32;
        Rect::new(x, self.below((SIDE - h) as usize) as f32, w, h)
    }

    fn color(&mut self) -> Rgba {
        Rgba::rgb(self.below(256) as u8, self.below(256) as u8, 7)
    }

    fn style(&mut self) -> QuadStyle {
        let (fill, other) = (self.color(), self.color());
        match self.below(4) {
            0 => QuadStyle::fill(fill).radius(3.0).border(1.0, other),
            1 => QuadStyle::shadow(other, 6.0),
            _ => QuadStyle::fill(fill),
        }
    }
}

struct Screen {
    random: Random,
    scene: Scene,
    layers: Vec<LayerId>,
    images: Vec<ImageId>,
    pictures: Vec<(LayerId, PictureId)>,
    glyphs: Vec<[u16; 4]>,
}

impl Screen {
    fn new(seed: u32) -> Self {
        let mut scene = Scene::new();
        scene.atlas = Atlas::new(64, 16);
        let layers = (0..3).map(|_| scene.push_layer()).collect();
        Self {
            random: Random(seed),
            scene,
            layers,
            images: Vec::new(),
            pictures: Vec::new(),
            glyphs: Vec::new(),
        }
    }

    fn change_an_image(&mut self) {
        let image = self.images[self.random.below(self.images.len())];
        let (x, y) = (self.random.below(2) as u16, self.random.below(2) as u16);
        let region = TexelRegion::from([x, y, 2 - x, 2 - y]);
        let row = [self.random.color(), self.random.color()].map(|color| color.0);
        let row = &row.as_flattened()[..region.width as usize * 4];
        assert!(self.scene.images.update(image, region, [row; 2]));
    }

    fn change(&mut self) {
        let layer = self.layers[self.random.below(self.layers.len())];
        let rect = self.random.rect();
        match self.random.below(18) {
            0..=3 => {
                for _ in 0..=self.random.below(60) {
                    let (rect, style) = (self.random.rect(), self.random.style());
                    self.scene[layer].quads.insert(rect, style);
                }
            }
            4 => {
                for _ in 0..self.random.below(900) {
                    let style = self.random.style();
                    self.scene[layer].quads.insert(rect, style);
                }
            }
            5..=7 => {
                let slots = self.scene[layer].quads.slots();
                for _ in 0..self.random.below(40) {
                    let at = Rect::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, 0.0, 0.0);
                    let Some(id) = self.scene[layer].quads.hit_test(at.x, at.y) else {
                        break;
                    };
                    let style = self.random.style();
                    match self.random.below(3) {
                        0 => drop(self.scene[layer].quads.remove(id)),
                        1 => drop(self.scene[layer].quads.set_style(id, style)),
                        _ => drop(self.scene[layer].quads.set_rect(id, self.random.rect())),
                    }
                }
                assert!(self.scene[layer].quads.slots() <= slots);
            }
            8 | 9 => {
                let texels: Vec<u8> = (0..4).flat_map(|_| self.random.color().0).collect();
                let image = Image::new(2, 2, texels).expect("four bytes a texel");
                let image = self.scene.images.insert(image);
                self.images.push(image);
                let style = ImageStyle::new(image.slot(), [0, 0, 2, 2]);
                for _ in 0..=self.random.below(3) {
                    let rect = self.random.rect();
                    let picture = self.scene[layer].pictures.insert(rect, style);
                    self.pictures.push((layer, picture));
                }
            }
            10 if !self.images.is_empty() => {
                let gone = self
                    .images
                    .swap_remove(self.random.below(self.images.len()));
                self.scene.images.remove(gone);
                for (layer, picture) in &self.pictures {
                    let pictures = &mut self.scene[*layer].pictures;
                    let shows = pictures.style(*picture).map(|style| style.image);
                    if shows == Some(gone.slot()) {
                        pictures.remove(*picture);
                    }
                }
            }
            11..=13 => {
                let (w, h) = (
                    1 + self.random.below(12) as u32,
                    1 + self.random.below(12) as u32,
                );
                let region = loop {
                    if let Some(region) = self.scene.atlas.allocate(w, h) {
                        break region;
                    }
                    let room = self.scene.make_room([w, h], []);
                    if let Some(AtlasChange::Packed(moves)) = room {
                        let kept = self.glyphs.iter().filter_map(|old| moves.get(*old));
                        self.glyphs = kept.collect();
                    }
                };
                let coverage: Vec<u8> = (0..w * h).map(|_| self.random.below(256) as u8).collect();
                self.scene.atlas.write(region, &coverage);
                self.glyphs.push(region);
                for _ in 0..=self.random.below(30) {
                    let [x, y, w, h] = self.glyphs[self.random.below(self.glyphs.len())];
                    let style = GlyphStyle::new(x, y, w, h, self.random.color());
                    let rect = self.random.rect();
                    self.scene[layer].glyphs.insert(rect, style);
                }
            }
            14 => {
                self.scene.remove_layer(layer);
                self.pictures.retain(|(at, _)| *at != layer);
                self.layers.retain(|id| *id != layer);
                self.layers.push(self.scene.push_layer());
            }
            16 | 17 if !self.images.is_empty() => self.change_an_image(),
            _ => {
                let cut = self.random.below(4) as f32 / 4.0;
                let clip = Rect::new(0.0, 0.0, SIDE, SIDE - 1.0 + cut);
                let radius = [0.0, RADIUS][self.random.below(2)];
                self.scene[layer].set_clip(Some(Clip::rounded(clip, radius, Corners::TOP)));
                self.scene[layer].set_opacity(0.25 + self.random.below(3) as f32 / 4.0);
            }
        }
    }
}

#[test]
fn a_frame_shows_the_scene_it_was_told_of_however_late_it_runs() {
    for seed in 0..60 {
        let mut screen = Screen::new(seed);
        let mut renderer = Renderer::new(Fake::default());
        let (mut tracker, mut changes) = (ChangeTracker::default(), SceneChanges::default());
        let mut expected = Vec::new();
        for _ in 0..60 {
            for _ in 0..screen.random.below(4) {
                screen.change();
            }
            tracker.collect(&mut screen.scene, VIEWPORT, Instant::now(), &mut changes);
            if screen.random.below(4) == 0 {
                continue;
            }
            expected.push(wanted(&screen.scene));
            let drawn = renderer.draw(&(), Rgba::WHITE, &mut changes);
            assert!(drawn.is_ok());
            let gpu = renderer.gpu_mut();
            while gpu.frames.len() > screen.random.below(LATE + 1) {
                gpu.run();
            }
        }
        expect_frames(renderer.gpu_mut(), &expected, seed);
    }
}

fn expect_frames(gpu: &mut Fake, expected: &[Vec<Thing>], seed: u32) {
    while !gpu.frames.is_empty() {
        gpu.run();
    }
    assert_eq!(gpu.shown.len(), expected.len());
    for (frame, (shown, wanted)) in gpu.shown.iter().zip(expected).enumerate() {
        let same = shown.iter().zip(wanted).take_while(|(a, b)| a == b).count();
        assert!(
            shown == wanted,
            "seed {seed}, frame {frame}: {:?} instead of {:?}",
            shown.get(same),
            wanted.get(same)
        );
    }
}

#[test]
fn another_renderer_goes_on_from_a_copy_of_the_scene() {
    for seed in 0..40 {
        let mut screen = Screen::new(seed);
        let mut renderer = Renderer::new(Fake::default());
        let (mut tracker, mut changes) = (ChangeTracker::default(), SceneChanges::default());
        let mut copy = SceneMirror::default();
        let (mut expected, mut next) = (Vec::new(), None);
        for _ in 0..60 {
            for _ in 0..screen.random.below(4) {
                screen.change();
            }
            tracker.collect(&mut screen.scene, VIEWPORT, Instant::now(), &mut changes);
            copy.apply(&changes, |_, _| ());
            if screen.random.below(8) == 0 {
                let mut other = Renderer::new(Fake::default());
                assert!(other.draw(&(), Rgba::WHITE, &mut copy.whole()).is_ok());
                next = Some((other, vec![wanted(&screen.scene)], copy.clone()));
            }
            let is_time = screen.random.below(4) == 0;
            if let Some((other, drawn, before)) = next.take_if(|_| is_time) {
                expect_frames(renderer.gpu_mut(), &expected, seed);
                (renderer, expected, changes) = (other, drawn, copy.changes_since(&before));
            }
            expected.push(wanted(&screen.scene));
            assert!(renderer.draw(&(), Rgba::WHITE, &mut changes).is_ok());
        }
        expect_frames(renderer.gpu_mut(), &expected, seed);
    }
}

#[test]
fn what_is_gone_leaves_its_memory_to_what_comes() {
    let mut renderer = Renderer::new(Fake::default());
    let (mut tracker, mut changes) = (ChangeTracker::default(), SceneChanges::default());
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let rect = Rect::new(0.0, 0.0, 8.0, 8.0);
    for round in 0..400 {
        let many = 1 + round * 7 % 300;
        let style = QuadStyle::fill(Rgba::BLACK);
        let ids: Vec<_> = (0..many)
            .map(|_| scene[layer].quads.insert(rect, style))
            .collect();
        tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
        assert_eq!(renderer.draw(&(), Rgba::WHITE, &mut changes), Ok(1));
        if round % 3 > 0 {
            renderer.gpu_mut().run();
        }
        for id in ids {
            scene[layer].quads.remove(id);
        }
        while renderer.gpu().frames.len() > 2 {
            renderer.gpu_mut().run();
        }
    }
    assert_eq!(renderer.gpu().made, 1, "one block holds so little");
}

#[test]
fn what_was_let_go_of_comes_back_when_told_anew() {
    let mut renderer = Renderer::new(Fake::default());
    let mut screen = Screen::new(7);
    for _ in 0..40 {
        screen.change();
    }
    let mut changes = SceneChanges::default();
    for _ in 0..2 {
        ChangeTracker::default().collect(&mut screen.scene, VIEWPORT, Instant::now(), &mut changes);
        let drawn = renderer.draw(&(), Rgba::WHITE, &mut changes);
        assert!(drawn.is_ok() && renderer.held_bytes() > 0);
        renderer.gpu_mut().run();
        renderer.release();
        assert_eq!(renderer.held_bytes(), 0);
    }
    let shown = &renderer.gpu().shown;
    assert!(shown[0] == wanted(&screen.scene) && shown[0] == shown[1]);
}

#[test]
fn a_mask_keeps_two_canvases_while_it_is_there() {
    let mut renderer = Renderer::new(Fake::default());
    let (mut tracker, mut changes) = (ChangeTracker::default(), SceneChanges::default());
    let mut scene = Scene::new();
    let [below, shape, content] = std::array::from_fn(|_| scene.push_layer());
    let half = Rect::new(0.0, 0.0, SIDE / 2.0, SIDE);
    for layer in [below, shape, content] {
        let style = QuadStyle::fill(Rgba::BLACK);
        scene[layer].quads.insert(half, style);
        scene[layer].set_clip(Some(half.into()));
    }
    for (layer, is_shape) in [(shape, true), (content, false)] {
        let within = Some(MaskPart {
            base: shape,
            is_shape,
        });
        let around = None;
        scene.set_masking(layer, Masking { within, around });
    }
    let mut draw = |scene: &mut Scene, renderer: &mut Renderer<Fake>| {
        tracker.collect(scene, VIEWPORT, Instant::now(), &mut changes);
        assert!(renderer.draw(&(), Rgba::WHITE, &mut changes).is_ok());
        renderer.gpu_mut().run();
        std::mem::take(&mut renderer.gpu_mut().apart)
    };
    for frame in 0..5 {
        scene[content].set_offset([frame as f32, 0.0]);
        let apart = draw(&mut scene, &mut renderer);
        assert_eq!(
            apart,
            [vec![Shader::Plain], vec![Shader::Plain, Shader::Cut]]
        );
    }
    assert_eq!(renderer.gpu().canvases.len(), 2);
    let held = renderer.held_bytes();

    scene[shape].set_opacity(0.0);
    let apart = draw(&mut scene, &mut renderer);
    assert!(apart.is_empty(), "nothing of it is seen");
    let canvas = 4 * 256 * 448;
    assert_eq!(renderer.held_bytes(), held - 2 * canvas);
}
