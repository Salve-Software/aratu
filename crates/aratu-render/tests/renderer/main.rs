//! Tests the renderer on a fake GPU.

mod fake;
mod masks;

use std::time::Instant;

use aratu_render::{
    Arcs, ChangeTracker, LayerConstants, Renderer, SceneChanges, SceneMirror, Viewport,
};
use aratu_scene::{
    Atlas, AtlasChange, Clip, Corners, GlyphStyle, Gradient, Image, ImageId, ImageStyle, Layer,
    LayerId, PictureId, PictureRun, Placement, QuadKind, QuadStyle, Radii, Rect, Rgba, Scene,
    Store, TexelRegion, Transform,
};

use fake::{Fake, LATE, Thing, changed_layer};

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
fn wanted(scene: &Scene) -> Vec<Thing> {
    let mut shown = Vec::new();
    for id in scene.order() {
        let layer = &scene[*id];
        let first = shown.len();
        shown.extend(boxes(scene, layer));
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
                even: [1.0, 1.0],
                padding: [0.0, 0.0],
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

fn boxes<'a>(scene: &'a Scene, layer: &'a Layer) -> impl Iterator<Item = Thing> + 'a {
    seen(&layer.quads).map(|(_, (rect, style))| match style.kind() {
        QuadKind::Ramp { number } => {
            let gradient = scene.ramps.get(number).expect("one that is shown");
            Thing::Ramp(rect, style, row_of(gradient))
        }
        _ => Thing::Box(rect, style),
    })
}

fn row_of(gradient: &Gradient) -> Vec<u8> {
    let mut scene = Scene::new();
    scene.gradient_style(gradient);
    let slot = scene.paint_ramps().expect("its image");
    let (_, image) = scene.images.slot(slot).expect("its image");
    let first = TexelRegion::from([0, 0, 1024, 1]);
    image
        .rows(first)
        .expect("its own pixels")
        .flatten()
        .copied()
        .collect()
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

    fn show_gradients(&mut self, layer: LayerId) {
        for _ in 0..=self.random.below(6) {
            let colors = [0, 1, 2].map(|_| [Rgba::BLACK, Rgba::WHITE][self.random.below(2)]);
            let places = [0.0, self.random.below(9) as f32 / 9.0, 1.0];
            let gradient = Gradient::new(places.into_iter().zip(colors));
            let style = self.scene.gradient_style(&gradient);
            let (rect, is_new) = (self.random.rect(), self.random.below(2) == 0);
            let quads = &mut self.scene[layer].quads;
            match quads.hit_test(rect.x, rect.y) {
                Some(id) if !is_new => drop(quads.set_style(id, style)),
                _ => drop(quads.insert(rect, style)),
            }
        }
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
                    let shows = pictures.style(*picture).map(|style| style.image());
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
            15 => self.show_gradients(layer),
            16 | 17 if !self.images.is_empty() => self.change_an_image(),
            _ => {
                let cut = self.random.below(4) as f32 / 4.0;
                let clip = Rect::new(0.0, 0.0, SIDE, SIDE - 1.0 + cut);
                let radius = [0.0, RADIUS][self.random.below(2)];
                self.scene[layer].set_clip(Some(Clip::rounded(
                    clip,
                    Radii::all(radius).only(Corners::TOP),
                )));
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
