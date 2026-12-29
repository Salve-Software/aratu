//! A layer is looked at by pages of its items. That tells the same as one layer for each of them.

use aratu_raster::{Area, Content, Raster};
use aratu_render::Viewport;
use aratu_scene::{
    Clip, GlyphStyle, Image, ImageStyle, Layer, Placement, QuadId, QuadStyle, Radii, Rect, Rgba,
    Scene,
};

const WINDOW: [f32; 2] = [200.0, 300.0];
const SCALE: f32 = 2.0;
const VIEWPORT: Viewport = Viewport {
    width: (WINDOW[0] * SCALE) as u32,
    height: (WINDOW[1] * SCALE) as u32,
    scale: SCALE,
};
const LETTER: GlyphStyle = GlyphStyle::new(0, 0, 8, 8, Rgba::BLACK);

struct Random(u32);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn halves(&mut self, limit: f32) -> f32 {
        self.below(2 * limit as u32) as f32 / 2.0
    }

    fn rect(&mut self) -> Rect {
        let [x, y] = WINDOW.map(|side| self.halves(1.4 * side) - 0.2 * side);
        if self.below(12) == 0 {
            return Rect::new(0.0, y - 40.0, WINDOW[0], 200.0);
        }
        Rect::new(x, y, self.halves(30.0), self.halves(30.0))
    }

    fn style(&mut self) -> QuadStyle {
        let color = [
            Rgba::BLACK,
            Rgba::WHITE,
            Rgba::new(9, 90, 200, 120),
            Rgba::TRANSPARENT,
        ][self.below(4) as usize];
        let fill = QuadStyle::fill(color);
        match self.below(6) {
            0 => QuadStyle::shadow(color, 3.0),
            1 => fill.radius(4.0),
            2 => fill.border(1.0, Rgba::BLACK),
            _ => fill,
        }
    }

    fn place(&mut self) -> Placement {
        let [dx, dy] = WINDOW.map(|side| self.halves(side) / 3.0 - side / 6.0);
        let cut = Rect::new(20.0, 30.0, 150.0, 200.0);
        Placement {
            offset: [dx, dy],
            stretch: [[0.0; 2], [0.0; 2], [6.5, 3.0], [-4.0, 0.0]][self.below(4) as usize],
            opacity: [1.0, 1.0, 0.5][self.below(3) as usize],
            clip: match self.below(4) {
                0 => Some(cut.into()),
                1 => Some(Clip::rounded(cut, Radii::all(12.0))),
                _ => None,
            },
            ..Placement::default()
        }
    }

    fn area(&mut self) -> Area {
        let [x, y] = [VIEWPORT.width, VIEWPORT.height].map(|side| self.below(side) as i32 - 20);
        Area::new([x, y], [1 + self.below(300), 1 + self.below(300)])
    }
}

struct Stage {
    scene: Scene,
    raster: Raster,
}

impl Stage {
    fn new() -> Self {
        let mut scene = Scene::new();
        let image = Image::new(1, 1, vec![9; 4]).expect("a texel");
        scene.images.insert(image);
        Self {
            scene,
            raster: Raster::default(),
        }
    }

    // What it has in its only layer, each in one of its own.
    fn taken_apart(&self, place: Placement) -> Self {
        let mut apart = Self::new();
        let layer = &self.scene[self.scene.order()[0]];
        let mut add = |add: &dyn Fn(&mut Layer)| {
            let id = apart.scene.push_layer();
            apart.scene[id].place(place);
            add(&mut apart.scene[id]);
        };
        for (rect, style) in layer.quads.rects().iter().zip(layer.quads.styles()) {
            add(&|own| {
                own.quads.insert(*rect, *style);
            });
        }
        for (rect, style) in layer.pictures.rects().iter().zip(layer.pictures.styles()) {
            add(&|own| {
                own.pictures.insert(*rect, *style);
            });
        }
        for (rect, style) in layer.glyphs.rects().iter().zip(layer.glyphs.styles()) {
            add(&|own| {
                own.glyphs.insert(*rect, *style);
            });
        }
        apart
    }

    fn content(&mut self, area: &Area) -> Content {
        self.raster.sync(&mut self.scene, VIEWPORT);
        let layers: Vec<_> = self.raster.layers().collect();
        self.raster.content(&layers, area)
    }

    fn bounds(&self) -> Option<Rect> {
        let layers = 0..self.raster.layers().count() as u32;
        let bounds = layers.filter_map(|layer| self.raster.bounds(layer));
        bounds.reduce(Rect::union)
    }
}

fn change(scene: &mut Scene, ids: &mut Vec<QuadId>, random: &mut Random) {
    let layer = scene.order()[0];
    for _ in 0..random.below(30) {
        let quads = &mut scene[layer].quads;
        let at = random.below(ids.len().max(1) as u32) as usize;
        match (random.below(4), ids.get(at).copied()) {
            (1, Some(id)) => assert!(quads.set_rect(id, random.rect())),
            (2, Some(id)) => assert!(quads.set_style(id, random.style())),
            (3, Some(id)) => {
                quads.remove(id);
                ids.swap_remove(at);
            }
            _ => ids.push(quads.insert(random.rect(), random.style())),
        }
    }
    for _ in 0..random.below(12) {
        scene[layer].glyphs.insert(random.rect(), LETTER);
    }
    if random.below(4) == 0 {
        let style = ImageStyle::new(0, [0, 0, 1, 1]);
        scene[layer].pictures.insert(random.rect(), style);
    }
}

#[test]
fn a_page_tells_what_its_items_do() {
    for seed in 1..=60 {
        let (mut random, mut ids) = (Random(seed), Vec::new());
        let mut together = Stage::new();
        let layer = together.scene.push_layer();
        for round in 0..12 {
            change(&mut together.scene, &mut ids, &mut random);
            let place = random.place();
            together.scene[layer].place(place);
            let mut apart = together.taken_apart(place);
            for _ in 0..6 {
                let area = random.area();
                let [found, expected] = [&mut together, &mut apart].map(|it| it.content(&area));
                assert_eq!(found, expected, "seed {seed}, round {round}, {area:?}");
            }
            let [found, expected] = [&together, &apart].map(Stage::bounds);
            let sides = |rect: Rect| [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h];
            let pairs = found.map(sides).into_iter().flatten();
            let pairs = pairs.zip(expected.map(sides).into_iter().flatten());
            assert_eq!(found.is_some(), expected.is_some());
            for (found, expected) in pairs {
                assert!((found - expected).abs() < 1e-3, "{found} for {expected}");
            }
        }
    }
}
