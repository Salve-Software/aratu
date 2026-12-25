//! The gradients that a style has no room for. Each has a number, and a row of an image with its
//! colors for the backends that sample them.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::gradient::Line;
use crate::{Along, Gradient, Image, ImageId, Images, QuadKind, QuadStyle, Rgba, TexelRegion};

const FIRST_ROOM: usize = 8;
const WIDTH: usize = 1024;
// The numbers of the line are in the rest of a row, one in each texel.
const COLORS: usize = WIDTH - 8;

/// The gradients of a scene that are more than two colors through a whole box, by number.
pub struct Ramps {
    all: Vec<Option<Ramp>>,
    by_hash: HashMap<u64, u16>,
    free: Vec<u16>,
    room: usize,
    versions: u32,
    not_painted: Vec<u16>,
    image: Option<ImageId>,
}

struct Ramp {
    gradient: Gradient,
    style: QuadStyle,
}

impl Default for Ramps {
    fn default() -> Self {
        Self {
            all: Vec::new(),
            by_hash: HashMap::new(),
            free: Vec::new(),
            room: FIRST_ROOM,
            versions: 0,
            not_painted: Vec::new(),
            image: None,
        }
    }
}

fn hash_of(gradient: &Gradient) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytemuck::bytes_of(&gradient.line()).hash(&mut hasher);
    for (place, color) in gradient.stops() {
        (place.to_bits(), color).hash(&mut hasher);
    }
    hasher.finish()
}

impl Ramps {
    /// The most at once, which is how tall an image may be.
    pub const MOST: usize = 4096;

    pub fn get(&self, number: u16) -> Option<&Gradient> {
        Some(&self.all.get(usize::from(number))?.as_ref()?.gradient)
    }

    /// Returns how many gradients there are.
    pub fn len(&self) -> usize {
        self.all.len() - self.free.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(crate) fn is_full(&self) -> bool {
        self.free.is_empty() && self.all.len() >= self.room
    }

    pub(crate) fn find(&self, gradient: &Gradient) -> Option<QuadStyle> {
        let number = self.by_hash.get(&hash_of(gradient))?;
        let ramp = self.all[usize::from(*number)].as_ref()?;
        (ramp.gradient == *gradient).then_some(ramp.style)
    }

    pub(crate) fn add(&mut self, gradient: &Gradient) -> Option<QuadStyle> {
        let number = match self.free.pop() {
            Some(number) => number,
            None if self.all.len() < Self::MOST => {
                self.all.push(None);
                self.all.len() as u16 - 1
            }
            None => return None,
        };
        self.versions = self.versions.wrapping_add(1);
        let style = QuadStyle::ramp(number, self.versions, gradient);
        self.all[usize::from(number)] = Some(Ramp {
            gradient: gradient.clone(),
            style,
        });
        self.by_hash.insert(hash_of(gradient), number);
        self.not_painted.push(number);
        Some(style)
    }

    pub(crate) fn keep_those_in<'a>(&mut self, styles: impl Iterator<Item = &'a QuadStyle>) {
        let mut is_used = vec![false; self.all.len()];
        for style in styles {
            if let QuadKind::Ramp { number } = style.kind()
                && let Some(is_used) = is_used.get_mut(usize::from(number))
            {
                *is_used = true;
            }
        }
        let numbers = 0..self.all.len() as u16;
        for number in numbers.filter(|number| !is_used[usize::from(*number)]) {
            if self.all[usize::from(number)].take().is_some() {
                self.free.push(number);
            }
        }
        let all = &self.all;
        (self.by_hash).retain(|_, number| all[usize::from(*number)].is_some());
        (self.not_painted).retain(|number| all[usize::from(*number)].is_some());
        if self.free.len() < self.room / 2 {
            self.room = (2 * self.room).min(Self::MOST);
        }
    }

    pub(crate) fn paint(&mut self, images: &mut Images) -> Option<u32> {
        let rows = self.image.and_then(|id| images.get(id)).map(Image::height);
        if self.all.len() > rows.unwrap_or(0) as usize {
            let pixels = vec![0; self.room * WIDTH * 4];
            let image = Image::new(WIDTH as u32, self.room as u32, pixels)?;
            if let Some(old) = self.image.replace(images.insert(image)) {
                images.remove(old);
            }
            let shown = 0..self.all.len() as u16;
            self.not_painted = shown.filter(|at| self.get(*at).is_some()).collect();
        }
        let id = self.image?;
        for number in std::mem::take(&mut self.not_painted) {
            let Some(gradient) = self.get(number) else {
                continue;
            };
            let region = TexelRegion {
                x: 0,
                y: number.into(),
                width: WIDTH as u32,
                height: 1,
            };
            images.update(id, region, [&row_of(gradient)[..]]);
        }
        Some(id.slot())
    }
}

/// A gradient in the image that `Scene::paint_ramps` paints.
#[derive(Clone, Copy)]
pub struct RampRow<'a>(&'a [u8]);

impl<'a> RampRow<'a> {
    pub fn of(image: &'a Image, number: u16) -> Option<Self> {
        let row = TexelRegion {
            x: 0,
            y: number.into(),
            width: WIDTH as u32,
            height: 1,
        };
        image.rows(row)?.next().map(Self)
    }

    /// Returns its colors from the first to the last, premultiplied and in four bytes each.
    pub fn colors(&self) -> &'a [u8] {
        &self.0[..COLORS * 4]
    }

    pub fn is_opaque(&self) -> bool {
        self.colors()
            .chunks_exact(4)
            .all(|color| color[3] == u8::MAX)
    }

    /// Returns how far along it the points of a box of this size are.
    pub fn along(&self, size: [f32; 2]) -> Along {
        let line = &self.0[COLORS * 4..][..size_of::<Line>()];
        bytemuck::pod_read_unaligned::<Line>(line).along(size)
    }
}

fn premultiplied(Rgba([red, green, blue, alpha]): Rgba) -> [f32; 4] {
    let part = f32::from(alpha) / 255.0;
    let [red, green, blue] = [red, green, blue].map(|channel| f32::from(channel) * part);
    [red, green, blue, alpha.into()]
}

fn row_of(gradient: &Gradient) -> Vec<u8> {
    let mut row = Vec::with_capacity(WIDTH * 4);
    let stops = gradient.stops();
    let mut stops = stops.map(|(place, color)| (place, premultiplied(color)));
    let mut to = stops.next().unwrap_or_default();
    let (mut from, mut next) = (to, stops.next());
    for texel in 0..COLORS {
        let along = texel as f32 / (COLORS - 1) as f32;
        while along >= to.0
            && let Some(after) = next
        {
            (from, to, next) = (to, after, stops.next());
        }
        let length = to.0 - from.0;
        let part = if length > 0.0 {
            ((along - from.0) / length).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let mixed = |channel: usize| from.1[channel] + (to.1[channel] - from.1[channel]) * part;
        row.extend([0, 1, 2, 3].map(|channel| (mixed(channel) + 0.5) as u8));
    }
    row.extend_from_slice(bytemuck::bytes_of(&gradient.line()));
    row.resize(WIDTH * 4, 0);
    row
}

#[cfg(test)]
mod tests {
    use crate::{QuadId, Rect, Scene};

    use super::*;

    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);
    const BOX: Rect = Rect::new(0.0, 0.0, 10.0, 10.0);

    fn number(style: QuadStyle) -> u16 {
        match style.kind() {
            QuadKind::Ramp { number } => number,
            other => panic!("{other:?}"),
        }
    }

    fn fading(green: u8) -> Gradient {
        Gradient::new([RED, Rgba::rgb(0, green, 0), BLUE])
    }

    #[test]
    fn a_gradient_that_fits_in_a_style_takes_no_number() {
        let mut scene = Scene::new();
        let two = Gradient::new([RED, BLUE]);
        assert_eq!(scene.gradient_style(&two), two.style());
        assert!(scene.ramps.is_empty());
    }

    #[test]
    fn equal_gradients_have_one_number() {
        let mut scene = Scene::new();
        let [one, other, turned] = [fading(9), fading(9), fading(9).angle(1.0)]
            .map(|gradient| number(scene.gradient_style(&gradient)));
        assert_eq!(one, other);
        assert_ne!(one, turned);
        assert_eq!(scene.ramps.len(), 2);
        assert_eq!(scene.ramps.get(one), Some(&fading(9)));
    }

    #[test]
    fn a_style_tells_what_a_gradient_hides() {
        let mut scene = Scene::new();
        let opaque = scene.gradient_style(&fading(9));
        assert_eq!(opaque.opaque_rect(BOX), Some(BOX));
        let edges = Gradient::new([Rgba::TRANSPARENT, RED, Rgba::TRANSPARENT]);
        let fades = scene.gradient_style(&edges).radius(4.0);
        assert!(fades.opaque_rect(BOX).is_none() && !fades.is_transparent());
        assert_eq!(fades.fill, RED);
        assert_eq!(fades.radii().largest(), 4.0);
        let clear = scene.gradient_style(&Gradient::new([Rgba::TRANSPARENT; 3]));
        assert!(clear.is_transparent());
    }

    #[test]
    fn a_gradient_that_changes_in_each_frame_takes_no_more_room() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let show = |scene: &mut Scene, green: u8, quad: Option<QuadId>| {
            let style = scene.gradient_style(&fading(green));
            let quads = &mut scene[layer].quads;
            let quad = quad.unwrap_or_else(|| quads.insert(BOX, style));
            quads.set_style(quad, style);
            quad
        };
        let still = show(&mut scene, 255, None);
        let quad = show(&mut scene, 0, None);
        let mut styles = Vec::new();
        for frame in 1..200 {
            show(&mut scene, frame, Some(quad));
            styles.extend(scene[layer].quads.style(quad));
        }
        assert!(scene.ramps.len() <= FIRST_ROOM, "{}", scene.ramps.len());
        let still = scene[layer].quads.style(still).expect("it stayed");
        assert_eq!(scene.ramps.get(number(still)), Some(&fading(255)));
        let is_alone = |at: usize| !styles[at + 1..].contains(&styles[at]);
        assert!(
            (0..styles.len()).all(is_alone),
            "a style is of one gradient"
        );
    }

    #[test]
    fn there_is_room_for_many_and_past_the_most_two_colors_stand_for_all() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let mut last = QuadStyle::default();
        for at in 0..=Ramps::MOST {
            let place = (at + 1) as f32 / 1e4;
            let gradient = Gradient::new([(0.0, RED), (place, BLUE), (1.0, RED)]);
            last = scene.gradient_style(&gradient);
            scene[layer].quads.insert(BOX, last);
        }
        assert_eq!(scene.ramps.len(), Ramps::MOST);
        assert!(matches!(last.kind(), QuadKind::Gradient { .. }), "{last:?}");
    }

    fn texel(scene: &Scene, slot: u32, [x, y]: [u32; 2]) -> [u8; 4] {
        let (_, image) = scene.images.slot(slot).expect("the image of the gradients");
        let region = TexelRegion {
            x,
            y,
            width: 1,
            height: 1,
        };
        let mut rows = image.rows(region).expect("pixels of its own");
        rows.next().expect("a row").try_into().expect("one texel")
    }

    #[test]
    fn the_colors_of_a_gradient_are_in_its_row() {
        let mut scene = Scene::new();
        assert_eq!(scene.paint_ramps(), None);
        let half = Rgba::new(0, 0, 255, 128);
        let stops = [
            (0.25, RED),
            (0.5, half),
            (0.5, BLUE),
            (1.0, Rgba::TRANSPARENT),
        ];
        scene.gradient_style(&fading(200));
        let row = number(scene.gradient_style(&Gradient::new(stops))).into();
        let slot = scene.paint_ramps().expect("an image");

        let last = COLORS as u32 - 1;
        let assert_at = |place: f32, expected: [u8; 4], what: &str| {
            let shown = texel(&scene, slot, [(place * last as f32) as u32, row]);
            let mut off = shown.iter().zip(expected).map(|(a, b)| a.abs_diff(b));
            assert!(
                off.all(|off| off <= 1),
                "{what}: {shown:?} for {expected:?}"
            );
        };
        assert_at(0.0, RED.0, "before the first");
        assert_at(0.25, RED.0, "at it");
        assert_at(0.4999, [0, 0, 128, 128], "premultiplied");
        assert_at(0.501, BLUE.0, "with no color in between");
        assert_at(0.75, [0, 0, 128, 128], "as blue as before");
        assert_at(1.0, [0; 4], "at the end");
        assert_eq!(texel(&scene, slot, [last, 0]), BLUE.0, "the other one");
    }

    #[test]
    fn a_row_tells_the_line_of_its_gradient() {
        let mut scene = Scene::new();
        let lines = [
            fading(1).angle(2.0),
            fading(1).between([0.1, 0.2], [0.9, 0.4]),
            fading(1).stretched_between([1.0, 0.0], [0.0, 1.0]),
        ];
        let numbers = lines
            .each_ref()
            .map(|line| number(scene.gradient_style(line)));
        let slot = scene.paint_ramps().expect("an image");
        let (_, image) = scene.images.slot(slot).expect("the image");
        for (number, gradient) in numbers.into_iter().zip(&lines) {
            let row = RampRow::of(image, number).expect("a row");
            assert_eq!(row.along([70.0, 30.0]), gradient.along([70.0, 30.0]));
            assert_eq!(row.colors()[..4], RED.0);
            assert_eq!(row.colors().len(), COLORS * 4);
        }
        assert!(RampRow::of(image, 90).is_none());
    }

    #[test]
    fn an_image_with_no_room_gives_way_to_a_taller_one() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let show = |scene: &mut Scene, green: u8| {
            let style = scene.gradient_style(&fading(green));
            scene[layer].quads.insert(BOX, style);
            number(style)
        };
        let first = show(&mut scene, 100);
        let small = scene.paint_ramps().expect("an image");
        assert_eq!(scene.images.len(), 1);
        let last = (0..FIRST_ROOM as u8)
            .map(|green| show(&mut scene, green))
            .last();
        let taller = scene.paint_ramps().expect("another");
        assert_eq!(scene.images.len(), 1, "{small} and {taller}");
        let middle = COLORS as u32 / 2;
        for (number, green) in [(Some(first), 100), (last, FIRST_ROOM as u8 - 1)] {
            let row = number.expect("a number").into();
            let [_, shown, _, _] = texel(&scene, taller, [middle, row]);
            assert!(shown.abs_diff(green) <= 1, "{shown} for {green}");
        }
        assert!(
            scene
                .images
                .take_updates()
                .iter()
                .all(|(slot, _)| *slot == taller)
        );
    }
}
