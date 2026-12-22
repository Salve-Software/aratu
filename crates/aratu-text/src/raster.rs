//! Draws outlines: how much of each pixel is inside, from what every edge covers to its right.

use skrifa::color::Transform;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::types::GlyphId;
use skrifa::{FontRef, MetadataProvider};

/// How far the lines that stand for a curve may be from it, in pixels.
const TOLERANCE: f32 = 0.02;
/// The most lines a curve is made of.
const MOST_LINES: f32 = 64.0;

type Point = [f32; 2];

/// The map `(x, y)` to `(a x + c y + e, b x + d y + f)`, as `[a, b, c, d, e, f]`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Affine(pub [f32; 6]);

impl Default for Affine {
    fn default() -> Self {
        Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    }
}

impl Affine {
    pub fn apply(&self, x: f32, y: f32) -> Point {
        let [a, b, c, d, e, f] = self.0;
        [a * x + c * y + e, b * x + d * y + f]
    }

    /// `inner` first, then `self`.
    pub fn after(&self, inner: &Transform) -> Self {
        let [a, b, c, d, ..] = self.0;
        let [ia, ib, ic, id] = [inner.xx, inner.yx, inner.xy, inner.yy];
        let [x, y] = self.apply(inner.dx, inner.dy);
        Self([
            a * ia + c * ib,
            b * ia + d * ib,
            a * ic + c * id,
            b * ic + d * id,
            x,
            y,
        ])
    }

    pub fn inverse(&self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0;
        let determinant = a * d - b * c;
        if determinant.abs() <= f32::EPSILON {
            return None;
        }
        let [ia, ib, ic, id] = [d, -b, -c, a].map(|value| value / determinant);
        Some(Self([
            ia,
            ib,
            ic,
            id,
            -(ia * e + ic * f),
            -(ib * e + id * f),
        ]))
    }
}

/// How much of each pixel of a box an outline covers, row after row down from its corner.
#[derive(Debug, PartialEq)]
pub(crate) struct Mask<'a> {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub texels: &'a [u8],
}

/// Takes one outline after the other, in pixels with rows going down, in memory it keeps.
#[derive(Default)]
pub(crate) struct Rasterizer {
    map: Affine,
    start: Point,
    at: Point,
    edges: Vec<[Point; 2]>,
    changes: Vec<f32>,
    texels: Vec<u8>,
}

impl Rasterizer {
    /// Starts over, for an outline whose points `map` takes to pixels.
    pub fn begin(&mut self, map: Affine) -> &mut Self {
        self.map = map;
        self.edges.clear();
        self
    }

    /// The lowest and the highest ends of the outline; `None` when there is nothing in it.
    pub fn bounds(&self) -> Option<[Point; 2]> {
        let first = self.edges.first()?[0];
        let ends = self.edges.iter().flatten();
        Some(ends.fold([first; 2], |[low, high], [x, y]| {
            [
                [low[0].min(*x), low[1].min(*y)],
                [high[0].max(*x), high[1].max(*y)],
            ]
        }))
    }

    /// What the outline covers; `None` when that is nothing, or a side is longer than `longest`.
    pub fn mask(&mut self, longest: u32) -> Option<Mask<'_>> {
        let [low, high] = self.bounds()?;
        let [left, top] = low.map(f32::floor);
        let (width, height) = (high[0].ceil() - left, high[1].ceil() - top);
        let sides = 1.0..=longest as f32;
        if !sides.contains(&width) || !sides.contains(&height) {
            return None;
        }
        let columns = width as usize;
        let stride = columns + 2;
        self.changes.clear();
        self.changes.resize(stride * height as usize, 0.0);
        for edge in &self.edges {
            let [from, to] = edge.map(|[x, y]| [x - left, y - top]);
            cover(&mut self.changes, stride, from, to);
        }
        self.texels.clear();
        self.texels.reserve(columns * height as usize);
        for row in self.changes.chunks_exact(stride) {
            let mut covered = 0.0_f32;
            self.texels.extend(row[..columns].iter().map(|change| {
                covered += change;
                (covered.abs().min(1.0) * 255.0 + 0.5) as u8
            }));
        }
        Some(Mask {
            left: left as i32,
            top: top as i32,
            width: width as u32,
            height: height as u32,
            texels: &self.texels,
        })
    }

    fn line(&mut self, to: Point) {
        let from = std::mem::replace(&mut self.at, to);
        if from[1] != to[1] {
            self.edges.push([from, to]);
        }
    }
}

impl OutlinePen for Rasterizer {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.start = self.map.apply(x, y);
        self.at = self.start;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.line(self.map.apply(x, y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (from, control, to) = (self.at, self.map.apply(cx, cy), self.map.apply(x, y));
        let bend = bend(from, control, to);
        let lines = lines(bend[0].hypot(bend[1]) / 4.0);
        for step in 1..lines as u32 {
            let part = step as f32 / lines;
            self.line([0, 1].map(|side| {
                let along = 2.0 * (control[side] - from[side]);
                from[side] + part * (along + part * bend[side])
            }));
        }
        self.line(to);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (from, to) = (self.at, self.map.apply(x, y));
        let controls = [self.map.apply(cx0, cy0), self.map.apply(cx1, cy1)];
        let bends = [
            bend(from, controls[0], controls[1]),
            bend(controls[0], controls[1], to),
        ];
        let most = bends.map(|bend| bend[0].hypot(bend[1]));
        let lines = lines(most[0].max(most[1]) * 0.75);
        for step in 1..lines as u32 {
            let part = step as f32 / lines;
            self.line([0, 1].map(|side| {
                let along = 3.0 * (controls[0][side] - from[side]);
                let turn = bends[1][side] - bends[0][side];
                from[side] + part * (along + part * (3.0 * bends[0][side] + part * turn))
            }));
        }
        self.line(to);
    }

    fn close(&mut self) {
        self.line(self.start);
    }
}

/// Draws the outline of a glyph as the font has it at a place along its axes, not fit to pixels.
pub(crate) fn outline(
    font: &FontRef,
    place: LocationRef,
    glyph: GlyphId,
    size: Size,
    pen: &mut Rasterizer,
) -> Option<()> {
    let outline = font.outline_glyphs().get(glyph)?;
    let settings = DrawSettings::unhinted(size, place);
    outline.draw(settings, pen).ok().map(|_| ())
}

/// How much a point between two others pulls away from the middle of them.
fn bend(from: Point, control: Point, to: Point) -> Point {
    [0, 1].map(|side| from[side] - 2.0 * control[side] + to[side])
}

/// How many lines stand for a curve that one alone would be so far from.
fn lines(away: f32) -> f32 {
    (away / TOLERANCE).sqrt().ceil().clamp(1.0, MOST_LINES)
}

/// Adds an edge to every row it goes through; one that goes up takes away what is to its right.
fn cover(changes: &mut [f32], stride: usize, from: Point, to: Point) {
    let (sign, [x, y], end) = match from[1] < to[1] {
        true => (1.0, from, to),
        false => (-1.0, to, from),
    };
    let slope = (end[0] - x) / (end[1] - y);
    let mut at = x;
    for row in y as usize..end[1].ceil() as usize {
        let (top, bottom) = (y.max(row as f32), end[1].min((row + 1) as f32));
        let next = x + (bottom - y) * slope;
        let row = &mut changes[row * stride..][..stride];
        cover_row(row, at, next, sign * (bottom - top));
        at = next;
    }
}

/// Adds a piece of an edge in a row: how much more is covered in each pixel than in the last one.
fn cover_row(row: &mut [f32], from: f32, to: f32, height: f32) {
    let (low, high) = (from.min(to), from.max(to));
    let (first, last) = (low as usize, high as usize);
    if first == last {
        let past = height * ((low + high) * 0.5 - first as f32);
        row[first] += height - past;
        row[first + 1] += past;
        return;
    }
    let slope = height / (high - low);
    let mut at = low;
    for column in first..=last {
        let next = high.min((column + 1) as f32);
        let height = slope * (next - at);
        let past = height * ((at + next) * 0.5 - column as f32);
        row[column] += height - past;
        row[column + 1] += past;
        at = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONGEST: u32 = 4096;

    fn contour(rasterizer: &mut Rasterizer, points: &[Point]) {
        for (at, [x, y]) in points.iter().enumerate() {
            match at {
                0 => rasterizer.move_to(*x, *y),
                _ => rasterizer.line_to(*x, *y),
            }
        }
        rasterizer.close();
    }

    fn square(low: f32, high: f32) -> [Point; 4] {
        [[low, low], [high, low], [high, high], [low, high]]
    }

    fn total(mask: &Mask) -> f32 {
        let texels = mask.texels.iter();
        texels.map(|texel| f32::from(*texel)).sum::<f32>() / 255.0
    }

    #[test]
    fn a_square_covers_the_part_of_each_pixel_that_it_is_in() {
        let mut rasterizer = Rasterizer::default();
        contour(rasterizer.begin(Affine::default()), &square(1.5, 3.25));
        let mask = rasterizer.mask(LONGEST).expect("a square");
        assert_eq!((mask.left, mask.top), (1, 1));
        assert_eq!((mask.width, mask.height), (3, 3));
        assert_eq!(mask.texels, [64, 128, 32, 128, 255, 64, 32, 64, 16]);
    }

    #[test]
    fn it_does_not_matter_which_way_an_outline_goes_around() {
        let mut rasterizer = Rasterizer::default();
        let points = [[0.3, 0.2], [9.1, 2.7], [5.5, 11.9], [1.8, 7.7]];
        contour(rasterizer.begin(Affine::default()), &points);
        let around = rasterizer.mask(LONGEST).map(|mask| mask.texels.to_vec());
        let back: Vec<_> = points.into_iter().rev().collect();
        contour(rasterizer.begin(Affine::default()), &back);
        let back = rasterizer.mask(LONGEST).map(|mask| mask.texels.to_vec());
        assert_eq!(around, back);
    }

    #[test]
    fn contours_the_same_way_join_and_the_other_way_cut_a_hole() {
        let mut rasterizer = Rasterizer::default();
        rasterizer.begin(Affine::default());
        contour(&mut rasterizer, &square(0.0, 8.0));
        contour(&mut rasterizer, &square(2.0, 6.0));
        let whole = rasterizer.mask(LONGEST).expect("squares");
        assert_eq!(whole.texels, [255; 64], "one in the other");

        rasterizer.begin(Affine::default());
        contour(&mut rasterizer, &square(0.0, 8.0));
        let mut hole = square(2.0, 6.0);
        hole.reverse();
        contour(&mut rasterizer, &hole);
        let mask = rasterizer.mask(LONGEST).expect("a frame");
        assert_eq!(total(&mask), 48.0);
        assert_eq!((mask.texels[0], mask.texels[3 * 8 + 3]), (255, 0));
    }

    #[test]
    fn slanted_edges_cover_their_area_whatever_they_cross() {
        let mut rasterizer = Rasterizer::default();
        for step in 0..200_u32 {
            let part = step as f32 / 200.0;
            let points = [
                [part, 3.0 * part],
                [40.0 - 7.0 * part, 0.5 + part],
                [17.0 * part, 25.0 + part],
            ];
            contour(rasterizer.begin(Affine::default()), &points);
            let mask = rasterizer.mask(LONGEST).expect("a triangle");
            let [a, b, c] = points;
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            let off = (total(&mask) - area / 2.0).abs();
            assert!(off < 0.3, "step {step}: off by {off} of {area}");
        }
    }

    #[test]
    fn a_circle_of_curves_has_its_area_and_is_even() {
        const BEND: f32 = 0.552_285;
        for radius in [3.0_f32, 11.0, 60.0] {
            let mut rasterizer = Rasterizer::default();
            let middle = radius.ceil();
            let pen = rasterizer.begin(Affine([radius, 0.0, 0.0, radius, middle, middle]));
            pen.move_to(1.0, 0.0);
            pen.curve_to(1.0, BEND, BEND, 1.0, 0.0, 1.0);
            pen.curve_to(-BEND, 1.0, -1.0, BEND, -1.0, 0.0);
            pen.curve_to(-1.0, -BEND, -BEND, -1.0, 0.0, -1.0);
            pen.curve_to(BEND, -1.0, 1.0, -BEND, 1.0, 0.0);
            pen.close();
            let mask = rasterizer.mask(LONGEST).expect("a circle");
            let area = std::f32::consts::PI * radius * radius;
            assert!((total(&mask) / area - 1.0).abs() < 0.01, "radius {radius}");
            let across = mask.width as usize;
            for row in mask.texels.chunks_exact(across) {
                let mirrored = row.iter().rev();
                let even = row.iter().zip(mirrored).all(|(a, b)| a.abs_diff(*b) <= 1);
                assert!(even, "radius {radius}: {row:?}");
            }
        }
    }

    #[test]
    fn what_has_no_area_or_too_long_a_side_has_no_mask() {
        let mut rasterizer = Rasterizer::default();
        assert_eq!(rasterizer.mask(LONGEST), None);
        rasterizer.begin(Affine::default()).move_to(3.0, 3.0);
        rasterizer.close();
        assert_eq!(rasterizer.mask(LONGEST), None, "a point");
        contour(rasterizer.begin(Affine::default()), &square(0.0, 65.0));
        assert_eq!(rasterizer.mask(64), None);
        assert!(rasterizer.mask(65).is_some());
        let far = [[0.0, 0.0], [f32::INFINITY, 1.0], [f32::NAN, 9.0]];
        contour(rasterizer.begin(Affine::default()), &far);
        assert_eq!(rasterizer.mask(LONGEST), None);
    }

    #[test]
    fn a_map_undoes_its_inverse() {
        let map = Affine([2.0, 0.5, -1.0, 3.0, 7.0, -4.0]);
        let back = map.inverse().expect("it does not flatten");
        let [x, y] = map.apply(5.0, -2.0);
        let [x, y] = back.apply(x, y);
        assert!((x - 5.0).abs() < 1e-4 && (y + 2.0).abs() < 1e-4, "{x}, {y}");
        assert!(Affine([1.0, 2.0, 2.0, 4.0, 0.0, 0.0]).inverse().is_none());
    }
}
