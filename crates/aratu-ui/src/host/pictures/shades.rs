//! The shadows that images cast with their shape. Each is a box over that of its element, which
//! shows the blurred shape, so that what comes after the element covers it as any other shadow.

use std::rc::Rc;

use aratu_image::Shade;
use aratu_scene::{Image, ImageId, Rect, Rgba, Scene};

use crate::element::decoration::CastBy;
use crate::host::Host;
use crate::host::shadows::Cast;

#[derive(Default)]
pub(super) struct Shades {
    made: Vec<Rc<Shade>>,
    under: Option<Rect>,
    painted: Vec<PaintedShade>,
}

struct PaintedShade {
    shade: Rc<Shade>,
    color: Rgba,
    image: ImageId,
}

fn paint(shade: &Shade, Rgba([red, green, blue, alpha]): Rgba) -> Image {
    let levels: [[u8; 4]; 256] = std::array::from_fn(|level| {
        let covered = level as u32 * u32::from(alpha);
        let part = |channel: u8| ((u32::from(channel) * covered + 32_512) / 65_025) as u8;
        [red, green, blue, u8::MAX].map(part)
    });
    let texels = shade.texels.iter().map(|level| levels[usize::from(*level)]);
    let texels: Vec<[u8; 4]> = texels.collect();
    let [width, height] = shade.size;
    Image::new(width, height, texels.into_flattened()).expect("as many texels as its size says")
}

fn place_of(shade: &Shade, of: Rect, [x, y]: [f32; 2]) -> Rect {
    let [[left, top], [right, bottom]] = shade.ends;
    Rect::new(
        of.x + left * of.w + x,
        of.y + top * of.h + y,
        (right - left) * of.w,
        (bottom - top) * of.h,
    )
}

impl Shades {
    fn image(&mut self, scene: &mut Scene, at: usize, color: Rgba) -> ImageId {
        let shade = &self.made[at];
        let known = self.painted.get(at);
        let is_known =
            |known: &&PaintedShade| Rc::ptr_eq(&known.shade, shade) && known.color == color;
        if let Some(known) = known.filter(is_known) {
            return known.image;
        }
        let image = scene.images.insert(paint(shade, color));
        let painted = PaintedShade {
            shade: Rc::clone(shade),
            color,
            image,
        };
        if let Some(before) = self.painted.get_mut(at) {
            scene.images.remove(before.image);
            *before = painted;
        } else {
            self.painted.push(painted);
        }
        image
    }

    fn keep(&mut self, scene: &mut Scene, count: usize) {
        for painted in self.painted.drain(count.min(self.painted.len())..) {
            scene.images.remove(painted.image);
        }
    }
}

impl Host {
    pub(super) fn show_shades(
        &mut self,
        scene: &mut Scene,
        node: usize,
        (under, made): (Option<Rect>, Vec<Rc<Shade>>),
    ) {
        let index = self.pictures.of_node.get(node);
        let shown = index.and_then(|at| self.pictures.shown[at].as_mut());
        if let Some(shown) = shown {
            let shades = shown.shades.get_or_insert_default();
            (shades.under, shades.made) = (under, made);
            self.place_shades(scene, node);
        }
    }

    fn place_shades(&mut self, scene: &mut Scene, node: usize) {
        let index = self.pictures.of_node.get(node);
        let shown = index.and_then(|at| self.pictures.shown[at].as_mut());
        let Some(shades) = shown.and_then(|shown| shown.shades.as_deref_mut()) else {
            return;
        };
        let trim = self.boxes.decorations.get(node);
        let casts = trim.into_iter();
        let casts = casts.flat_map(|trim| trim.casts_by(CastBy::Shape));
        let made = shades.under.map_or(0, |_| shades.made.len());
        let count = casts.clone().count().min(made);
        shades.keep(scene, count);
        for (at, cast) in casts.enumerate() {
            let looks = shades.under.filter(|_| at < count).map(|under| {
                let Cast { shadow, .. } = cast;
                let image = shades.image(scene, at, shadow.color);
                let place = place_of(&shades.made[at], under, shadow.offset);
                (place, scene.images.show_in_quads(image))
            });
            let (rect, style) = looks.unwrap_or_default();
            if let Some(trim) = trim {
                let quads = &mut scene[trim.layer].quads;
                quads.set_rect(cast.quad, rect);
                quads.set_style(cast.quad, style);
            }
        }
    }

    pub(super) fn forget_shades(&mut self, scene: &mut Scene, node: usize) {
        self.show_shades(scene, node, (None, Vec::new()));
    }
}
