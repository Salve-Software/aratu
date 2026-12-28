//! The color that is seen at a place, for what the system draws over an app.

use std::time::Instant;

use crate::{Gradient, Image, ImageStyle, Placement, QuadKind, QuadStyle, Rect, Rgba, Scene};

const TEXELS_ACROSS: u32 = 4;
const TEXELS_DOWN: u32 = 2;

fn color_along(stops: impl Iterator<Item = (f32, Rgba)>, at: f32) -> Rgba {
    let mut before: Option<(f32, Rgba)> = None;
    for (place, color) in stops {
        if place >= at {
            return before.map_or(color, |(from, other)| {
                other.mix(color, (at - from) / (place - from).max(f32::EPSILON))
            });
        }
        before = Some((place, color));
    }
    before.map_or(Rgba::TRANSPARENT, |(_, last)| last)
}

fn parts_of(rect: Rect, [x, y]: [f32; 2]) -> [f32; 2] {
    [(x - rect.x) / rect.w, (y - rect.y) / rect.h]
}

fn straight_mean(texels: impl Iterator<Item = [u8; 4]>) -> Rgba {
    let (mut sums, mut count) = ([0; 4], 0);
    for texel in texels {
        for (sum, channel) in sums.iter_mut().zip(texel) {
            *sum += u32::from(channel);
        }
        count += 1;
    }
    let [red, green, blue, alpha] = sums;
    if alpha == 0 {
        return Rgba::TRANSPARENT;
    }
    let straight = |sum: u32| (sum * 255 / alpha).min(255) as u8;
    let alpha = (alpha / count) as u8;
    Rgba::new(straight(red), straight(green), straight(blue), alpha)
}

fn middles_of_parts(
    start: f32,
    length: f32,
    count: u32,
    size: u32,
) -> impl Iterator<Item = u32> + Clone {
    let part = length / count as f32;
    let middle = move |at: u32| start + (at as f32 + 0.5) * part;
    (0..count).map(move |at| (middle(at).max(0.0) as u32).min(size - 1))
}

impl Image {
    fn mean_in(&self, [x, y, width, height]: [f32; 4]) -> Rgba {
        let across = middles_of_parts(x, width, TEXELS_ACROSS, self.width());
        let down = middles_of_parts(y, height, TEXELS_DOWN, self.height());
        let texels = down.flat_map(|y| across.clone().map(move |x| [x, y]));
        straight_mean(texels.filter_map(|at| self.texel(at)))
    }
}

impl Scene {
    /// Returns the color that is seen in the middle of a region over `below`, letters left out. `None` under a
    /// view of the system, unless its box has a color.
    pub fn color_in(&self, region: Rect, now: Instant, below: Rgba) -> Option<Rgba> {
        let middle = [region.x + region.w / 2.0, region.y + region.h / 2.0];
        let (mut seen, has_masks) = (Rgba::TRANSPARENT, self.has_masks());
        for id in self.order().iter().rev() {
            let layer = &self[*id];
            let place = layer.placement_at(now);
            let is_cut = |clip: crate::Clip| !clip.contains(middle[0], middle[1]);
            if place.opacity <= 0.0
                || place.clip.is_some_and(is_cut)
                || has_masks && self.is_hidden_by_its_mask(*id, now)
            {
                continue;
            }
            let Some([x, y]) = place.transform.invert(middle) else {
                continue;
            };
            let at = [x - place.offset[0], y - place.offset[1]];
            let view = layer.native_view();
            if let Some(view) = view.filter(|view| view.rect.contains(at[0], at[1])) {
                let has_color = view.style.fill.0[3] == u8::MAX;
                return has_color.then(|| seen.over(view.style.fill));
            }
            let own = Rect::new(
                at[0] - region.w / 2.0,
                at[1] - region.h / 2.0,
                region.w,
                region.h,
            );
            let pictures = layer.pictures.shown_at(at, place.stretch);
            let pictures =
                pictures.map(|(rect, style)| self.color_of_picture(rect, style, own, &place));
            let quads = layer.quads.shown_at(at, place.stretch);
            let quads = quads.map(|(rect, style)| self.color_of_quad(rect, style, own));
            for color in pictures.chain(quads) {
                let opacity = f32::from(color.0[3]) / 255.0 * place.opacity;
                seen = seen.over(color.with_opacity(opacity));
                if seen.0[3] == u8::MAX {
                    return Some(seen);
                }
            }
        }
        Some(seen.over(below))
    }

    fn color_of_quad(&self, rect: Rect, style: QuadStyle, region: Rect) -> Rgba {
        let middle = [region.x + region.w / 2.0, region.y + region.h / 2.0];
        let of_gradient = |gradient: &Gradient| {
            let along = gradient.along([rect.w, rect.h]);
            color_along(gradient.stops(), along.at(parts_of(rect, middle)))
        };
        match style.kind() {
            QuadKind::Box => style.fill,
            QuadKind::Gradient { radians } => {
                of_gradient(&Gradient::new([style.fill, style.border_color]).angle(radians))
            }
            QuadKind::Ramp { number } => self
                .ramps
                .get(number)
                .map_or(Rgba::TRANSPARENT, of_gradient),
            QuadKind::Image { slot } => {
                let image = self.images.slot(slot.into());
                image.map_or(Rgba::TRANSPARENT, |(_, image)| {
                    let whole = [0.0, 0.0, image.width() as f32, image.height() as f32];
                    image.mean_in(texels_shown_in(whole, rect, region))
                })
            }
            QuadKind::Shadow { .. } | QuadKind::InnerShadow { .. } => Rgba::TRANSPARENT,
        }
    }

    fn color_of_picture(
        &self,
        rect: Rect,
        style: ImageStyle,
        region: Rect,
        place: &Placement,
    ) -> Rgba {
        let image = self.images.slot(style.image());
        image.map_or(Rgba::TRANSPARENT, |(_, image)| {
            let size = [image.width(), image.height()];
            let source = style.source_in([rect.w, rect.h], place.stretch, size);
            image.mean_in(texels_shown_in(source, rect, region))
        })
    }
}

fn texels_shown_in([x, y, width, height]: [f32; 4], rect: Rect, region: Rect) -> [f32; 4] {
    let seen = region.intersection(rect).unwrap_or(rect);
    let [left, top] = parts_of(rect, [seen.x, seen.y]);
    let (across, down) = (seen.w / rect.w, seen.h / rect.h);
    [
        x + left * width,
        y + top * height,
        across * width,
        down * height,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LayerId, SharedPixels, Transform};

    const BAR: Rect = Rect::new(10.0, 0.0, 40.0, 20.0);
    const RED: Rgba = Rgba::rgb(200, 0, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 200);

    fn screen(quads: &[(Rect, QuadStyle)]) -> (Scene, LayerId) {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        for (rect, style) in quads {
            scene[layer].quads.insert(*rect, *style);
        }
        (scene, layer)
    }

    fn seen(scene: &Scene) -> Option<Rgba> {
        scene.color_in(BAR, Instant::now(), Rgba::WHITE)
    }

    fn page(color: Rgba) -> (Rect, QuadStyle) {
        (Rect::new(0.0, 0.0, 100.0, 200.0), QuadStyle::fill(color))
    }

    #[test]
    fn the_topmost_color_is_seen_and_what_shines_through_it() {
        let (scene, _) = screen(&[]);
        assert_eq!(seen(&scene), Some(Rgba::WHITE), "nothing is there");
        let header = Rect::new(0.0, 0.0, 100.0, 40.0);
        let (scene, _) = screen(&[page(BLUE), (header, QuadStyle::fill(RED))]);
        assert_eq!(seen(&scene), Some(RED));
        let veil = QuadStyle::fill(Rgba::BLACK.with_opacity(0.5));
        let shadow = QuadStyle::shadow(Rgba::BLACK, 12.0);
        let (mut scene, layer) = screen(&[page(RED), (header, veil), (header, shadow)]);
        assert_eq!(seen(&scene), Some(Rgba::rgb(100, 0, 0)));
        scene[layer].set_opacity(0.5);
        let [red, green, _, alpha] = seen(&scene).expect("a color").0;
        assert!(
            (150..=180).contains(&red) && (50..=130).contains(&green),
            "{red}, {green}"
        );
        assert_eq!(alpha, 255);
    }

    #[test]
    fn a_layer_is_seen_where_it_went() {
        let (mut scene, layer) = screen(&[page(RED)]);
        scene[layer].set_offset([0.0, 60.0]);
        assert_eq!(seen(&scene), Some(Rgba::WHITE), "it has scrolled away");
        scene[layer].set_offset([0.0, 0.0]);
        scene[layer].set_transform(Transform {
            translate: [200.0, 0.0],
            ..Transform::IDENTITY
        });
        assert_eq!(seen(&scene), Some(Rgba::WHITE), "and to the side");
    }

    #[test]
    fn a_gradient_has_its_color_at_the_place() {
        let down = QuadStyle::gradient(Rgba::BLACK, Rgba::WHITE, std::f32::consts::PI);
        let (scene, _) = screen(&[(Rect::new(0.0, 0.0, 100.0, 40.0), down)]);
        let [gray, ..] = seen(&scene).expect("a color").0;
        assert!((60..=68).contains(&gray), "{gray} at a quarter of it");
        let many = Gradient::new([(0.0, RED), (0.2, RED), (0.3, BLUE), (1.0, Rgba::WHITE)]);
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let style = scene.gradient_style(&many.angle(std::f32::consts::PI));
        scene[layer]
            .quads
            .insert(Rect::new(0.0, 0.0, 100.0, 100.0), style);
        assert_eq!(seen(&scene), Some(RED));
    }

    fn sky_over_sea() -> Vec<u8> {
        let row = |color: Rgba| color.0.repeat(8);
        [row(BLUE), row(BLUE), row(RED), row(RED)].concat()
    }

    #[test]
    fn a_photo_has_the_color_of_the_part_that_is_there() {
        let mut scene = Scene::new();
        let (layer, photo) = (scene.push_layer(), Image::new(8, 4, sky_over_sea()));
        let id = scene.images.insert(photo.expect("a photo"));
        let whole = Rect::new(0.0, 0.0, 80.0, 80.0);
        let style = ImageStyle::new(id.slot(), [0, 0, 8, 4]);
        let picture = scene[layer].pictures.insert(whole, style);
        assert_eq!(seen(&scene), Some(BLUE));
        scene[layer].set_offset([0.0, -60.0]);
        assert_eq!(seen(&scene), Some(RED), "its lower part after a scroll");
        scene[layer].pictures.remove(picture);
        scene[layer].set_offset([0.0, 0.0]);
        let style = scene.images.show_in_quads(id);
        scene[layer].quads.insert(whole, style);
        assert_eq!(seen(&scene), Some(BLUE), "in a quad too");
    }

    #[test]
    fn a_photo_that_the_system_holds_is_read_a_texel_at_a_time() {
        struct Elsewhere;
        impl SharedPixels for Elsewhere {
            fn copy(&self) -> Vec<u8> {
                panic!("it may have millions of them")
            }

            fn texel(&self, _at: [u32; 2]) -> Option<[u8; 4]> {
                Some(RED.0)
            }
        }
        let mut scene = Scene::new();
        let photo = Image::shared(4_000, 3_000, std::sync::Arc::new(Elsewhere));
        let (layer, id) = (scene.push_layer(), scene.images.insert(photo));
        let style = ImageStyle::new(id.slot(), [0, 0, 4_000, 3_000]);
        scene[layer]
            .pictures
            .insert(Rect::new(0.0, 0.0, 100.0, 100.0), style);
        assert_eq!(seen(&scene), Some(RED));
    }

    #[test]
    fn a_view_of_the_system_is_not_known() {
        let (mut scene, layer) = screen(&[page(BLUE)]);
        let film = scene[layer]
            .quads
            .insert(Rect::new(0.0, 0.0, 100.0, 50.0), QuadStyle::default());
        scene[layer].set_native_view(Some((7, film)));
        assert_eq!(seen(&scene), None);
        scene[layer]
            .quads
            .set_style(film, QuadStyle::fill(Rgba::BLACK));
        assert_eq!(seen(&scene), Some(Rgba::BLACK), "as a film has it");
    }
}
