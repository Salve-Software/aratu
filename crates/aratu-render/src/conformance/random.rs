//! Random changes compared with the same scene drawn from scratch.

use aratu_scene::{
    Atlas, Clip, Corners, GlyphId, GlyphStyle, Gradient, ImageId, LayerId, MaskPart, Masking,
    PictureId, Placement, QuadId, QuadKind, QuadStyle, Radii, Rect, Rgba, Scene, TexelRegion,
    Transform,
};

use super::pictures::{insert_image, quadrant_image, whole};
use super::{COMPOSITOR_SLACK, TestBackend, WHITE};

pub(super) struct Random(pub u32);

impl Random {
    pub(super) fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    pub(super) fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }

    pub(super) fn color(&mut self) -> Rgba {
        let [r, g, b] = [0; 3].map(|_| self.below(220) as u8);
        Rgba::new(r, g, b, self.pick(&[255, 255, 90]))
    }

    fn at(&mut self) -> [f32; 2] {
        [self.below(180) as f32, self.below(140) as f32]
    }

    fn radii(&mut self) -> Radii {
        let top = Radii::all(5.0).only(Corners::TOP);
        let each = Radii::each([2.0, 9.0, 5.0, 0.0]);
        let long = Radii::each([40.0, 0.0, 0.0, 4.0]);
        self.pick(&[Radii::NONE, Radii::NONE, Radii::all(3.0), top, each, long])
    }

    fn style(&mut self, scene: &mut Scene, still: ImageId) -> QuadStyle {
        let (color, end) = (self.color(), self.color());
        let style = match self.below(9) {
            0 => QuadStyle::fill(color).border(2.0, end),
            1 => QuadStyle::gradient(color, end, 1.0),
            2 => QuadStyle::shadow(color, 4.0),
            4 => QuadStyle::inner_shadow(color, 5.0, [3.0, -2.0], 1.5),
            3 => scene.gradient_style(&Gradient::new([color, end, self.color()]).angle(2.0)),
            8 => scene.images.show_in_quads(still),
            _ => QuadStyle::fill(color),
        };
        style.with_radii(self.radii())
    }
}

#[derive(Default)]
struct HeldTexture {
    quads: Vec<QuadId>,
    glyphs: Vec<Vec<GlyphId>>,
    pictures: Vec<PictureId>,
}

fn rasterize_letters(scene: &mut Scene) -> Vec<GlyphStyle> {
    let letter = |at: u32| {
        let (width, height) = (3 + at, 5 + at * 5 % 8);
        let region = scene.atlas.allocate(width, height).expect("room");
        let texels = (0..width * height).map(|texel| (60 + texel * (7 + at) % 196) as u8);
        scene.atlas.write(region, &texels.collect::<Vec<_>>());
        let [x, y, w, h] = region;
        GlyphStyle::new(x, y, w, h, Rgba::BLACK)
    };
    (0..9).map(letter).collect()
}

fn clear_masks(scene: &mut Scene) {
    for layer in scene.order().to_vec() {
        scene.set_masking(layer, Masking::default());
    }
}

// Puts layers that follow each other in a mask, the first as its base, and some of them in another
// one inside of it.
fn mask_at_random(scene: &mut Scene, random: &mut Random) {
    clear_masks(scene);
    let mut layers = scene.order().to_vec();
    let mut around = None;
    while layers.len() > 1 {
        let first = random.below(layers.len() as u32 - 1) as usize;
        let count = 2 + random.below((layers.len() - first - 1) as u32) as usize;
        layers = layers[first..first + count].to_vec();
        let base = layers[0];
        for layer in &layers {
            let is_shape = *layer == base || random.below(3) == 0;
            let within = Some(MaskPart { base, is_shape });
            let masking = Masking {
                within,
                around: None,
            };
            scene.set_masking(*layer, masking);
        }
        let within = Some(MaskPart {
            base,
            is_shape: true,
        });
        scene.set_masking(base, Masking { within, around });
        around = Some(MaskPart {
            base,
            is_shape: random.below(2) == 0,
        });
        layers.remove(0);
        if random.below(2) == 0 {
            return;
        }
    }
}

fn change_at_random(
    scene: &mut Scene,
    layers: &mut Vec<(LayerId, HeldTexture)>,
    letters: &mut Vec<GlyphStyle>,
    [image, still]: [ImageId; 2],
    random: &mut Random,
) {
    let act = random.below(22);
    if layers.is_empty() || (act == 0 && layers.len() < 6) {
        clear_masks(scene);
        let below = random.below(layers.len() as u32 + 1) as usize;
        let above = below.checked_sub(1).map(|at| layers[at].0);
        let id = scene.insert_layer(above);
        layers.insert(below, (id, HeldTexture::default()));
        return;
    }
    let which = random.below(layers.len() as u32) as usize;
    let (id, held) = &mut layers[which];
    let layer = &mut scene[*id];
    let [x, y] = random.at();
    let drop = |many: usize, random: &mut Random| random.below(many as u32) as usize;
    match act {
        1 => {
            let (id, _) = layers.remove(which);
            clear_masks(scene);
            scene.remove_layer(id);
        }
        2 => {
            let screens_away = random.pick(&[0.0, 0.0, 0.0, 0.0, 1.0, 9.0]);
            layer.set_offset([x - 90.0, y - 70.0 - screens_away * 160.0]);
        }
        3 => layer.set_opacity(random.pick(&[0.0, 0.5, 1.0])),
        4 => {
            let (area, radius) = (Rect::new(x, y, 70.0, 50.0), random.pick(&[0.0, 9.0]));
            let clip = Clip::rounded(area, Radii::all(radius));
            layer.set_clip((random.below(2) == 0).then_some(clip));
        }
        5 => layer.set_transform(match random.below(3) {
            0 => Transform::around([x, y], 0.5, 0.0),
            1 => Transform::around([x, y], 1.0, std::f32::consts::FRAC_PI_2),
            _ => Transform::IDENTITY,
        }),
        6 if !held.quads.is_empty() => {
            let at = drop(held.quads.len(), random);
            layer.quads.remove(held.quads.swap_remove(at));
        }
        7 if !held.quads.is_empty() => {
            let at = held.quads[drop(held.quads.len(), random)];
            let style = random.style(scene, still);
            let quads = &mut scene[*id].quads;
            quads.set_style(at, style);
            quads.set_position(at, x, y);
        }
        8 | 9 => {
            let size = [0; 2].map(|_| 4.0 + random.below(40) as f32);
            let rect = Rect::new(x, y, size[0], size[1]);
            let style = random.style(scene, still);
            held.quads.push(scene[*id].quads.insert(rect, style));
        }
        10 | 11 if !held.glyphs.is_empty() => {
            let at = drop(held.glyphs.len(), random);
            for glyph in held.glyphs.swap_remove(at) {
                layer.glyphs.remove(glyph);
            }
        }
        12 if !held.glyphs.is_empty() => {
            let color = random.color();
            for glyph in &held.glyphs[drop(held.glyphs.len(), random)] {
                let style = layer.glyphs.style(*glyph).expect("still there");
                layer
                    .glyphs
                    .set_style(*glyph, GlyphStyle { color, ..style });
            }
        }
        13 => {
            let rect = Rect::new(x, y, 24.0, 16.0);
            let style = whole(image).with_radii(random.radii());
            held.pictures.push(layer.pictures.insert(rect, style));
        }
        14 if !held.pictures.is_empty() => {
            let at = drop(held.pictures.len(), random);
            layer.pictures.remove(held.pictures.swap_remove(at));
        }
        20 => mask_at_random(scene, random),
        21 => clear_masks(scene),
        15 if random.below(6) == 0 => {
            scene.make_room([40, 40], []).expect("room");
            *letters = rasterize_letters(scene);
        }
        16 => {
            let wider = random.pick(&[0.0, 0.0, 14.0, -6.0]);
            layer.set_stretch([wider, random.pick(&[0.0, 0.0, 21.0, -3.0])]);
        }
        _ => {
            let color = random.color();
            let mut end = x;
            let word = (0..=random.below(9)).map(|_| {
                let letter = random.pick(letters);
                let [_, _, width, height] = letter.atlas.map(f32::from);
                let rect = Rect::new(end, y, width, height);
                end += width + random.pick(&[0.0, 1.0, 1.0, 3.0]);
                layer.glyphs.insert(rect, GlyphStyle { color, ..letter })
            });
            held.glyphs.push(word.collect());
        }
    }
}

fn rebuild(scene: &Scene) -> Scene {
    let mut copy = Scene::new();
    let (width, height) = scene.atlas.size();
    copy.atlas = Atlas::new(width, height);
    let all = copy.atlas.allocate(width, height).expect("as large");
    let texels = scene.atlas.texels().rows(all.into()).flatten();
    copy.atlas.write(all, &texels.copied().collect::<Vec<_>>());
    for slot in 0..2 {
        let (_, image) = scene.images.slot(slot).expect("the image");
        let copied = copy.images.insert(image.clone());
        copy.images.show_in_quads(copied);
    }
    let layers: Vec<LayerId> = scene.order().iter().map(|_| copy.push_layer()).collect();
    let in_copy = |part: Option<MaskPart>| {
        part.map(|part| {
            let at = scene.order().iter().position(|id| *id == part.base);
            let base = layers[at.expect("the base is in the scene")];
            MaskPart { base, ..part }
        })
    };
    for (id, to) in scene.order().iter().zip(&layers) {
        let Masking { within, around } = scene.masking(*id);
        let [within, around] = [within, around].map(in_copy);
        copy.set_masking(*to, Masking { within, around });
        let from = &scene[*id];
        let styles = from.quads.styles().iter().map(|style| match style.kind() {
            QuadKind::Ramp { number } => {
                let gradient = scene.ramps.get(number).expect("one that is shown");
                copy.gradient_style(gradient).with_radii(style.radii())
            }
            _ => *style,
        });
        let styles: Vec<QuadStyle> = styles.collect();
        let to = &mut copy[*to];
        let place = from.placement();
        let [wider, taller] = place.stretch;
        let stretched = |rect: &Rect| {
            if *rect == Rect::default() {
                *rect
            } else {
                Rect::new(rect.x, rect.y, rect.w + wider, rect.h + taller)
            }
        };
        let stretch = [0.0; 2];
        to.place(Placement { stretch, ..place });
        for (rect, style) in from.quads.rects().iter().zip(styles) {
            to.quads.insert(stretched(rect), style);
        }
        for (rect, style) in from.pictures.rects().iter().zip(from.pictures.styles()) {
            to.pictures.insert(stretched(rect), *style);
        }
        for (rect, style) in from.glyphs.rects().iter().zip(from.glyphs.styles()) {
            to.glyphs.insert(stretched(rect), *style);
        }
    }
    copy
}

pub fn random_changes_look_as_if_drawn_anew<S: TestBackend>() {
    const WIDTH: u32 = 200;
    const HEIGHT: u32 = 160;
    let slack = if S::COUNTS_UPLOADS {
        0
    } else {
        COMPOSITOR_SLACK
    };
    for seed in 1..=4 {
        let Some(mut stage) = S::open(WIDTH, HEIGHT, 1.0) else {
            return;
        };
        let mut random = Random(seed);
        let mut scene = Scene::new();
        scene.atlas = Atlas::new(256, 64);
        let mut letters = rasterize_letters(&mut scene);
        let image = if seed % 2 == 0 {
            insert_image::<S>(&mut scene, 255)
        } else {
            scene.images.insert(quadrant_image(255))
        };
        let still = scene.images.insert(quadrant_image(180));
        let (mut layers, images) = (Vec::new(), [image, still]);
        for round in 0..60 {
            for _ in 0..=random.below(6) {
                change_at_random(&mut scene, &mut layers, &mut letters, images, &mut random);
            }
            if random.below(3) == 0 {
                let region = TexelRegion::from([random.below(4) as u16, 2, 4, 3]);
                let row = [random.color().0; 4];
                scene.images.update(image, region, [row.as_flattened(); 3]);
            }
            stage.sync(&mut scene);
            let shot = stage.screenshot(WHITE);
            if round % 6 != 5 {
                continue;
            }
            let mut fresh = S::open(WIDTH, HEIGHT, 1.0).expect("it opened before");
            fresh.sync(&mut rebuild(&scene));
            let anew = fresh.screenshot(WHITE);
            for (x, y) in (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))) {
                let (Rgba(here), Rgba(there)) = (shot.at(x, y), anew.at(x, y));
                let mut channels = here.iter().zip(there);
                assert!(
                    channels.all(|(a, b)| a.abs_diff(b) <= slack),
                    "seed {seed}, round {round}, ({x}, {y}): {here:?} and {there:?} anew",
                );
            }
        }
    }
}
