//! A number for what a scene shows, to tell whether another one shows the same.

use std::time::Instant;

use bytemuck::Pod;

use crate::{Gradient, Layer, LazyStore, QuadKind, Ramps, Rect, Rgba, Scene};

const PARTS_OF_A_POINT: f32 = 64.0;
const PARTS_OF_A_TURN: f32 = 4_096.0;

struct Digest(u64);

impl Digest {
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn add_parts(&mut self, values: &[f32], parts: f32) {
        for value in values {
            self.add((value * parts).round() as i64 as u64);
        }
    }

    fn add_rect(&mut self, rect: Rect) {
        self.add_parts(&[rect.x, rect.y, rect.w, rect.h], PARTS_OF_A_POINT);
    }

    fn add_color(&mut self, color: Rgba) {
        self.add(u32::from_le_bytes(color.0).into());
    }

    fn add_words(&mut self, style: &impl Pod) {
        for word in bytemuck::cast_slice::<_, u32>(std::slice::from_ref(style)) {
            self.add((*word).into());
        }
    }

    fn add_gradient(&mut self, gradient: &Gradient) {
        for (place, color) in gradient.stops() {
            self.add_parts(&[place], PARTS_OF_A_TURN);
            self.add_color(color);
        }
        self.add_parts(gradient.line().numbers(), PARTS_OF_A_POINT);
    }

    fn add_store<S: Copy + Default + PartialEq + 'static>(
        &mut self,
        store: &LazyStore<S>,
        add_style: impl Fn(&mut Self, &S),
    ) {
        let shown = store.rects().iter().zip(store.styles());
        for (rect, style) in shown.filter(|(rect, _)| rect.w > 0.0 && rect.h > 0.0) {
            self.add_rect(*rect);
            add_style(self, style);
        }
    }

    // The numbers of images and gradients are left out: they say nothing of what is shown.
    fn add_layer(&mut self, layer: &Layer, ramps: &Ramps, now: Instant) {
        let place = layer.placement_at(now);
        self.add_parts(&place.offset, PARTS_OF_A_POINT);
        self.add_parts(&place.stretch, PARTS_OF_A_POINT);
        self.add_parts(&place.transform.translate, PARTS_OF_A_POINT);
        self.add_parts(&place.transform.matrix, PARTS_OF_A_TURN);
        self.add_parts(&[place.opacity], 255.0);
        if let Some(rect) = place.clip_rect() {
            self.add_rect(rect);
        }
        self.add_store(&layer.quads, |digest, style| match style.kind() {
            QuadKind::Ramp { number } => {
                digest.add_parts(&style.radii().to_array(), PARTS_OF_A_POINT);
                ramps
                    .get(number)
                    .into_iter()
                    .for_each(|of| digest.add_gradient(of));
            }
            QuadKind::Image { .. } => {
                digest.add_parts(&style.radii().to_array(), PARTS_OF_A_POINT);
            }
            _ => digest.add_words(style),
        });
        self.add_store(&layer.pictures, |digest, style| {
            digest.add_words(&style.with_image(0));
        });
        self.add_store(&layer.glyphs, |digest, style| {
            let [_, _, wide, tall] = style.atlas;
            digest.add_color(style.color);
            digest.add((u64::from(wide) << 16) | u64::from(tall));
        });
    }
}

impl Scene {
    /// Returns a number that is another one if the scene shows something else at this time.
    #[doc(hidden)]
    pub fn digest(&self, now: Instant) -> u64 {
        let mut digest = Digest(0);
        for id in self.order() {
            digest.add_layer(&self[*id], &self.ramps, now);
        }
        digest.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Image, ImageStyle, LayerId, QuadStyle};

    const BOX: Rect = Rect::new(0.0, 0.0, 40.0, 40.0);
    const RED: Rgba = Rgba::new(255, 0, 0, 255);
    const GREEN: Rgba = Rgba::new(0, 255, 0, 255);
    const BLUE: Rgba = Rgba::new(0, 0, 255, 255);

    fn add_all(scene: &mut Scene, layer: LayerId, gradient: &Gradient) {
        let style = scene.gradient_style(gradient);
        assert!(style.is_ramp());
        scene[layer].quads.insert(BOX, style);
        let image = Image::new(2, 2, vec![255; 16]).expect("an image");
        let image = scene.images.insert(image);
        let style = ImageStyle::new(image.slot(), [0, 0, 2, 2]).radius(4.0);
        scene[layer].pictures.insert(BOX, style);
    }

    fn digest_with(gradient: &Gradient, prepare: impl FnOnce(&mut Scene)) -> u64 {
        let mut scene = Scene::new();
        prepare(&mut scene);
        let layer = scene.push_layer();
        add_all(&mut scene, layer, gradient);
        scene.digest(Instant::now())
    }

    #[test]
    fn the_numbers_of_images_and_gradients_say_nothing() {
        let gradient = Gradient::new([RED, GREEN, BLUE]);
        let other = Gradient::new([BLUE, GREEN, RED]);
        let first = digest_with(&gradient, |_| {});
        let later = digest_with(&gradient, |scene| {
            let layer = scene.push_layer();
            add_all(scene, layer, &other);
            scene.remove_layer(layer);
        });
        assert_eq!(first, later);
        assert_ne!(first, digest_with(&other, |_| {}));
        assert_ne!(first, digest_with(&gradient.angle(1.0), |_| {}));
    }

    #[test]
    fn what_shows_says_all() {
        let digest = |rect, style| {
            let mut scene = Scene::new();
            let layer = scene.push_layer();
            scene[layer].quads.insert(rect, style);
            scene.digest(Instant::now())
        };
        let red = digest(BOX, QuadStyle::fill(RED));
        assert_eq!(red, digest(BOX, QuadStyle::fill(RED)));
        assert_ne!(red, digest(BOX, QuadStyle::fill(GREEN)));
        assert_ne!(red, digest(BOX, QuadStyle::fill(RED).radius(2.0)));
        assert_ne!(
            red,
            digest(Rect::new(0.0, 0.5, 40.0, 40.0), QuadStyle::fill(RED))
        );
        let shifted = Rect::new(0.0, 0.0001, 40.0, 40.0);
        assert_eq!(
            red,
            digest(shifted, QuadStyle::fill(RED)),
            "less than can be seen"
        );
    }
}
