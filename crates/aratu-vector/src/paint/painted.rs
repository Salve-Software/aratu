//! A drawing in pixels: only the part that it covers, and later only what changes in it.

use super::areas::Areas;
use super::canvas::Canvas;
use crate::bounds::{Bounds, contains, intersection, whole_pixels};
use crate::drawing::{bounds_of, steps_of};
use crate::{Affine, Drawing, Rasterizer};

const LEAST_GROWTH: f32 = 64.0;
// What another area costs, in pixels: the lines that go through it are cut once more.
const PIXELS_FOR_AN_AREA: f32 = 1_024.0;
const PIXELS_FOR_A_STEP: f32 = 2.0;

/// The part of a drawing's view that it covers, painted at a scale.
#[derive(Clone, Debug)]
pub struct Painted {
    canvas: Canvas,
    scale: f32,
    changed: Vec<Bounds>,
}

impl Painted {
    /// Returns `None` when the drawing covers nothing of its view.
    pub fn new(drawing: &Drawing, scale: f32, rasterizer: &mut Rasterizer) -> Option<Self> {
        let map = drawing.map_at(scale);
        let area = drawing.covered(&map)?;
        let mut canvas = Canvas::new(area);
        drawing.paint_in(&[area], &map, &mut canvas, rasterizer);
        Some(Self {
            canvas,
            scale,
            changed: vec![area],
        })
    }

    /// Paints what is not the same in another drawing. `before` is the one that was painted. The
    /// part stays as large as it was, or grows by more than it has to, for the next time.
    pub fn update(
        self,
        before: &Drawing,
        now: &Drawing,
        rasterizer: &mut Rasterizer,
    ) -> Option<Self> {
        let has_pixels = self.canvas.texels().len() == self.canvas.width * self.canvas.height;
        if !has_pixels || before.size != now.size || before.origin != now.origin {
            return Self::new(now, self.scale, rasterizer);
        }
        let map = now.map_at(self.scale);
        let (area, covered) = (self.canvas.bounds(), now.covered(&map)?);
        let is_enough = contains(area, covered, 0.0);
        let area = if is_enough {
            area
        } else {
            intersection(grown(area, covered), now.pixels_of_view(&map))?
        };
        let (mut canvas, mut changed) = (self.canvas.moved_to(area), self.changed);
        let mut areas = Areas::new(area);
        now.changes_from(before, &map, &mut |bounds| areas.add(bounds));
        let steps = steps_of(&now.items) as f32;
        areas.join_into(PIXELS_FOR_AN_AREA + PIXELS_FOR_A_STEP * steps, &mut changed);
        for area in &changed {
            canvas.clear_in(*area);
        }
        now.paint_in(&changed, &map, &mut canvas, rasterizer);
        if !is_enough {
            changed.clear();
            changed.push(area);
        }
        Some(Self {
            canvas,
            changed,
            scale: self.scale,
        })
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Returns where it is in the view, in pixels.
    pub fn corner(&self) -> [u32; 2] {
        self.canvas.corner.map(|side| side as u32)
    }

    pub fn size(&self) -> [u32; 2] {
        [self.canvas.width, self.canvas.height].map(|side| side as u32)
    }

    /// Iterates over the parts that were painted last, each in pixels from its corner, and its size.
    pub fn changed(&self) -> impl Iterator<Item = [[u32; 2]; 2]> {
        self.changed.iter().map(|[low, high]| {
            let corner = [0, 1].map(|side| low[side] as u32 - self.corner()[side]);
            [corner, [0, 1].map(|side| (high[side] - low[side]) as u32)]
        })
    }

    /// Returns premultiplied RGBA rows.
    pub fn bytes(&self) -> &[u8] {
        &self.canvas.bytes
    }

    /// Takes the pixels out for something that shows them, until `take_back`. Without them, `update`
    /// paints all of it.
    pub fn lend(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.canvas.bytes)
    }

    /// Takes back what `lend` gave, to change it.
    pub fn take_back(&mut self, bytes: Vec<u8>) {
        self.canvas.bytes = bytes;
    }

    /// Iterates over the rows of a part, given as `changed` gives them.
    pub fn rows(&self, [corner, size]: [[u32; 2]; 2]) -> impl Iterator<Item = &[u8]> {
        let [left, top] = corner.map(|side| side as usize);
        let [width, height] = size.map(|side| side as usize);
        let rows = self.canvas.bytes.chunks_exact(4 * self.canvas.width);
        let rows = rows.skip(top).take(height);
        rows.map(move |row| &row[4 * left..4 * (left + width)])
    }
}

impl Drawing {
    fn map_at(&self, scale: f32) -> Affine {
        let to_corner = Affine::translate(self.origin.map(|side| -side));
        Affine::scale(scale).after(&to_corner)
    }

    fn pixels_of_view(&self, map: &Affine) -> Bounds {
        self.view(map).map(|corner| corner.map(f32::round))
    }

    fn covered(&self, map: &Affine) -> Option<Bounds> {
        let bounds = whole_pixels(bounds_of(&self.items, map)?);
        intersection(bounds, self.pixels_of_view(map))
    }
}

// By half of itself where it has to, so that a line that goes on seldom asks for more.
fn grown(area: Bounds, covered: Bounds) -> Bounds {
    let [mut low, mut high] = area;
    for side in 0..2 {
        let half = ((high[side] - low[side]) / 2.0).round();
        let more = half.max(LEAST_GROWTH);
        if covered[0][side] < area[0][side] {
            low[side] = covered[0][side] - more;
        }
        if covered[1][side] > area[1][side] {
            high[side] = covered[1][side] + more;
        }
    }
    [low, high]
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{
        Bitmap, ColorStops, Combine, Filter, Gradient, Group, Item, Paint, PathCommand, Shader,
        Shape, Source, Spread, Stencil, StencilKind, Step, Stroke, Texels, parse_path,
    };

    struct Dice(u32);

    impl Dice {
        fn below(&mut self, count: u32) -> u32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) % count
        }

        fn point(&mut self) -> [f32; 2] {
            [0, 1].map(|_| self.below(700) as f32 / 10.0 - 5.0)
        }

        fn shape(&mut self) -> Shape {
            let steps = vec![
                PathCommand::Move(self.point()),
                PathCommand::Line(self.point()),
                PathCommand::Cubic([self.point(), self.point(), self.point()]),
            ];
            let line = Stroke::new(1.0 + self.below(5) as f32).rounded();
            Shape {
                steps,
                map: Affine::default(),
                stroke: (self.below(2) == 0).then_some(line),
                even_odd: false,
                paint: match self.below(6) {
                    gradient @ (0 | 1) => Paint::Gradient(gradient as u16),
                    _ => Paint::Color([0, 1, 2].map(|_| self.below(256) as u8)),
                },
                opacity: [1.0, 0.4][self.below(2) as usize],
            }
        }

        fn towers(&mut self) -> Shape {
            let count = 1 + self.below(9);
            let towers = (0..count).flat_map(|at| {
                let [left, top] = [at as f32 * 6.3 + 0.4, self.point()[1]];
                let round = [
                    [left, top - 2.0],
                    [left + 4.0, top - 2.0],
                    [left + 4.0, top],
                ];
                let ends = [PathCommand::Line([left + 4.0, 33.0]), PathCommand::Close];
                let start = [[left, 33.0], [left, top]];
                let start = [PathCommand::Move(start[0]), PathCommand::Line(start[1])];
                start
                    .into_iter()
                    .chain([PathCommand::Cubic(round)])
                    .chain(ends)
            });
            Shape {
                steps: towers.collect(),
                map: [Affine::default(), Affine([0.9, 0.3, -0.3, 0.9, 4.0, -2.0])]
                    [self.below(2) as usize],
                ..self.shape()
            }
        }

        // Another point for some steps, beside or over where it was, or anywhere.
        fn nudge(&mut self, shape: &mut Shape) {
            let way = self.below(3);
            for step in &mut shape.steps {
                if self.below(3) > 0 {
                    continue;
                }
                let to = self.point();
                let moved = |[x, y]: [f32; 2]| match way {
                    0 => [x, to[1]],
                    1 => [to[0], y],
                    _ => to,
                };
                match step {
                    PathCommand::Move(at) | PathCommand::Line(at) => *at = moved(*at),
                    PathCommand::Quad([.., at]) | PathCommand::Cubic([.., at]) => *at = moved(*at),
                    PathCommand::Close => {}
                }
            }
        }

        fn change_group(&mut self, group: &mut Group) {
            let [one, other] = [self.point(), self.point()];
            let whole = |point: [f32; 2]| point.map(|side| (side * 2.0).round() / 2.0);
            let area = [0, 1].map(|end| {
                let of = |side: usize| match end {
                    0 => one[side].min(other[side]),
                    _ => one[side].max(other[side]) + 1.0,
                };
                [of(0), of(1)]
            });
            match self.below(6) {
                0 => group.area = None,
                1 => group.area = Some(area),
                2 => group.area = Some(area.map(whole)),
                3 => match &mut group.stencils[..] {
                    [stencil, ..] => self.change(&mut stencil.items),
                    [] => group.opacity = 1.6 - group.opacity,
                },
                _ => self.change(&mut group.items),
            }
        }

        fn restyle(&mut self, shape: &mut Shape) {
            let other = self.shape();
            match self.below(5) {
                0 => shape.opacity = 1.4 - shape.opacity,
                1 => shape.stroke = other.stroke,
                2 => shape.stroke = other.stroke.map(|line| line.dashed([3.0, 5.0])),
                3 => shape.map = Affine::translate([1.0, 0.0]),
                _ => shape.paint = other.paint,
            }
        }

        fn bitmap(&mut self) -> Bitmap {
            let size = [0, 1].map(|_| 1 + self.below(30));
            let count = (size[0] * size[1]) as usize;
            let texels = if self.below(2) == 0 {
                Texels::Colors(Arc::new([0, 90, 40, 120].repeat(count)))
            } else {
                let Shape { paint, opacity, .. } = self.shape();
                Texels::Coverage {
                    levels: Arc::new((0..count).map(|_| self.below(256) as u8).collect()),
                    paint,
                    opacity,
                }
            };
            Bitmap {
                at: self.point(),
                size,
                texels,
                text: None,
            }
        }

        fn filter(&mut self) -> Filter {
            let deviations = [0, 1].map(|_| self.below(40) as f32 / 10.0);
            let shadow = [
                Step::Blur(
                    [Source::Shape, Source::Picture][self.below(2) as usize],
                    deviations,
                ),
                Step::Move(Source::Step(0), self.point().map(|side| side / 9.0)),
                Step::Grow(Source::Step(1), self.point().map(|side| side / 20.0)),
                Step::Combine(Combine::OVER, [Source::Picture, Source::Step(2)]),
            ];
            Filter {
                area: [[0.0; 2], self.point().map(|side| side + 20.0)],
                steps: shadow.into(),
                shown: Source::Step(3),
                mixes_light: self.below(2) == 0,
            }
        }

        fn item(&mut self) -> Item {
            match self.below(6) {
                0 => return Item::Bitmap(self.bitmap()),
                1 => {}
                _ => return Item::Shape(self.shape()),
            }
            let stencil = Stencil {
                items: vec![Item::Shape(self.shape())],
                kind: StencilKind::Alpha,
                is_inverted: self.below(3) == 0,
            };
            let shapes = vec![Item::Shape(self.shape()), Item::Shape(self.shape())];
            Item::Group(Group {
                filter: (self.below(3) == 0).then(|| Box::new(self.filter())),
                stencils: [vec![], vec![stencil]][self.below(2) as usize].clone(),
                opacity: 0.6,
                ..Group::new(shapes)
            })
        }

        fn step(&mut self) -> PathCommand {
            match self.below(5) {
                0 => PathCommand::Move(self.point()),
                1 => PathCommand::Close,
                2 => PathCommand::Quad([self.point(), self.point()]),
                _ => PathCommand::Line(self.point()),
            }
        }

        fn change(&mut self, items: &mut Vec<Item>) {
            let item = match self.below(4) {
                0 => Item::Shape(self.towers()),
                _ => self.item(),
            };
            match (self.below(14), items.last_mut()) {
                (8.., Some(Item::Shape(shape))) => return self.nudge(shape),
                (5.., Some(Item::Group(group))) => return self.change_group(group),
                (0, Some(Item::Shape(line))) => {
                    line.steps.pop();
                    line.steps.push(self.step());
                    return;
                }
                (1 | 2, Some(Item::Shape(line))) => {
                    line.steps.push(self.step());
                    return;
                }
                (3 | 4, Some(Item::Shape(shape))) => return self.restyle(shape),
                _ => {}
            }
            match self.below(4) {
                0 if !items.is_empty() => {
                    items.remove(self.below(items.len() as u32) as usize);
                }
                1 if !items.is_empty() => {
                    let at = self.below(items.len() as u32) as usize;
                    items[at] = item;
                }
                _ => items.push(item),
            }
        }
    }

    fn drawing() -> Drawing {
        let stops = vec![(0.0, [0.9, 0.1, 0.0, 1.0]), (1.0, [0.0, 0.2, 0.3, 0.4])];
        let line = ColorStops {
            stops,
            spread: Spread::Pad,
        };
        let over_view = Shader::linear([0.0; 2], [50.0, 40.0], line.clone());
        let over_shape = Shader::linear([0.0; 2], [1.0, 1.0], line);
        let gradients = [(over_view, false), (over_shape, true)];
        let gradients = gradients.map(|(shader, of_box)| Gradient {
            shader: shader.expect("two points"),
            map: Affine::default(),
            of_box,
        });
        Drawing {
            origin: [0.0; 2],
            size: [60.0, 40.0],
            items: Vec::new(),
            gradients: gradients.into(),
        }
    }

    const VIEW: [usize; 2] = [120, 80];

    fn whole(painted: Option<&Painted>) -> Vec<[u8; 4]> {
        whole_in(VIEW, painted)
    }

    fn whole_in(view: [usize; 2], painted: Option<&Painted>) -> Vec<[u8; 4]> {
        let mut texels = vec![[0; 4]; view[0] * view[1]];
        let Some(painted) = painted else {
            return texels;
        };
        let [left, top] = painted.corner().map(|side| side as usize);
        let rows = texels.chunks_exact_mut(view[0]).skip(top);
        let width = painted.canvas.width.min(view[0] - left);
        for (row, painted) in rows.zip(painted.canvas.texels().chunks_exact(painted.canvas.width)) {
            row[left..left + width].copy_from_slice(&painted[..width]);
        }
        texels
    }

    fn signature(points: usize) -> Drawing {
        let point = |at: usize| {
            let along = at as f32 / 20.0;
            [4.0 + along * 3.0, 20.0 + 12.0 * along.sin()]
        };
        let lines = (1..points).map(|at| PathCommand::Line(point(at)));
        let line = Shape {
            steps: [PathCommand::Move(point(0))]
                .into_iter()
                .chain(lines)
                .collect(),
            map: Affine::default(),
            stroke: Some(Stroke::new(2.0).rounded()),
            even_odd: false,
            paint: Paint::Ink,
            opacity: 1.0,
        };
        Drawing {
            items: vec![Item::Shape(line)],
            ..drawing()
        }
    }

    #[test]
    fn a_line_that_grows_is_painted_only_around_its_end() {
        let mut rasterizer = Rasterizer::default();
        let mut before = signature(100);
        let mut painted = Painted::new(&before, 2.0, &mut rasterizer).expect("a line");
        for points in 101..200 {
            let now = signature(points);
            let place = (painted.corner(), painted.size());
            painted = painted
                .update(&before, &now, &mut rasterizer)
                .expect("a line");
            let [_, [width, height]] = painted.changed().next().expect("its end");
            if place == (painted.corner(), painted.size()) {
                assert!(width * height < 200, "{width} by {height} pixels");
            } else {
                assert_eq!([width, height], painted.size(), "all of it is new");
            }
            before = now;
        }
        let anew = Painted::new(&before, 2.0, &mut rasterizer);
        assert_eq!(whole(Some(&painted)), whole(anew.as_ref()));
    }

    #[test]
    fn a_line_that_moves_along_its_way_is_painted_only_around_its_ends() {
        let part = |from: usize, to: usize| {
            let mut whole = signature(to);
            let Some(Item::Shape(line)) = whole.items.first_mut() else {
                unreachable!("a line");
            };
            line.steps.drain(..from);
            if let Some(PathCommand::Line(start)) = line.steps.first().copied() {
                line.steps[0] = PathCommand::Move(start);
            }
            whole
        };
        let mut rasterizer = Rasterizer::default();
        let mut before = part(20, 200);
        let mut painted = Painted::new(&before, 8.0, &mut rasterizer).expect("a line");
        for (from, to) in [
            (23, 196),
            (21, 199),
            (28, 199),
            (24, 191),
            (24, 192),
            (25, 192),
        ] {
            let now = part(from, to);
            painted = (painted.update(&before, &now, &mut rasterizer)).expect("a line");
            let pixels = |[_, [width, height]]: [[u32; 2]; 2]| width * height;
            let changed: u32 = painted.changed().map(pixels).sum();
            let all: u32 = painted.size().iter().product();
            assert!(changed < all / 8, "{changed} of {all} pixels");
            let anew = Painted::new(&now, 8.0, &mut rasterizer);
            let both = [Some(&painted), anew.as_ref()].map(|own| whole_in([480, 320], own));
            assert!(both[0] == both[1], "{from} to {to}");
            before = now;
        }
    }

    fn dots(size: [f32; 2], places: impl IntoIterator<Item = [f32; 2]>) -> Drawing {
        let dot = |[x, y]: [f32; 2]| {
            let corners = [[x + 4.0, y], [x, y + 4.0]].map(PathCommand::Line);
            Item::Shape(Shape {
                steps: [PathCommand::Move([x, y])]
                    .into_iter()
                    .chain(corners)
                    .collect(),
                map: Affine::default(),
                stroke: None,
                even_odd: false,
                paint: Paint::Ink,
                opacity: 1.0,
            })
        };
        Drawing {
            size,
            items: places.into_iter().map(dot).collect(),
            ..drawing()
        }
    }

    fn changes_to(before: &Drawing, now: &Drawing, scale: f32) -> Vec<[[u32; 2]; 2]> {
        let mut rasterizer = Rasterizer::default();
        let painted = Painted::new(before, scale, &mut rasterizer).expect("dots");
        let painted = painted.update(before, now, &mut rasterizer);
        let painted = painted.expect("dots");
        let anew = Painted::new(now, scale, &mut rasterizer);
        assert_eq!(whole(Some(&painted)), whole(anew.as_ref()));
        painted.changed().collect()
    }

    #[test]
    fn what_changes_far_apart_is_painted_apart() {
        let dots = |places: [[f32; 2]; 4]| dots([60.0, 40.0], places);
        let corners = [[0.0, 0.0], [10.0, 0.0], [30.0, 20.0], [50.0, 34.0]];
        let moved = |by: [f32; 4]| [0, 1, 2, 3].map(|at| [corners[at][0] + by[at], corners[at][1]]);
        let changes = |by: [f32; 4]| changes_to(&dots(corners), &dots(moved(by)), 2.0);
        assert!(changes([0.0; 4]).is_empty());
        assert_eq!(changes([1.0, 1.0, 0.0, 0.0]), [[[0, 0], [30, 8]]]);
        let far = [[[20, 0], [10, 8]], [[98, 68], [10, 8]]];
        assert_eq!(changes([0.0, 1.0, 0.0, -1.0]), far);
    }

    #[test]
    fn a_long_path_is_followed_once_for_what_changes_beside_it() {
        let drawing = |steps: usize, by: f32| {
            let places = [[0.0; 2], [196.0, 96.0], [10.0 + by, 0.0], [180.0 + by, 0.0]];
            let mut drawing = dots([200.0, 100.0], places);
            drawing.items.extend(signature(steps).items);
            drawing
        };
        let areas = |steps| changes_to(&drawing(steps, 0.0), &drawing(steps, 1.0), 4.0).len();
        assert_eq!([areas(20), areas(20_000)], [2, 1]);
    }

    #[test]
    fn many_changes_are_painted_in_a_few_areas() {
        let places = |by: f32| {
            let moved = (0..60).map(move |at| [(at % 12) as f32 * 80.0 + by, at as f32 * 6.0]);
            [[0.0; 2], [990.0, 390.0]].into_iter().chain(moved)
        };
        let [before, now] = [1.0, 2.0].map(|by| dots([1_000.0, 400.0], places(by)));
        let changes = changes_to(&before, &now, 1.0);
        assert!((2..=16).contains(&changes.len()), "{changes:?}");
    }

    #[test]
    fn a_line_across_a_wide_view_seldom_needs_a_larger_picture() {
        let mut rasterizer = Rasterizer::default();
        let line = |points| Drawing {
            size: [1_000.0, 40.0],
            ..signature(points)
        };
        let mut before = line(2);
        let mut painted = Painted::new(&before, 2.0, &mut rasterizer).expect("a line");
        let mut sizes = vec![painted.size()];
        for points in (12..6_000).step_by(10) {
            let now = line(points);
            painted = painted
                .update(&before, &now, &mut rasterizer)
                .expect("a line");
            sizes.push(painted.size());
            before = now;
        }
        sizes.dedup();
        let reached = sizes.last().map(|[width, _]| *width);
        assert!(reached > Some(1_990), "the line goes to the end");
        assert!(sizes.len() <= 12, "{sizes:?}");
    }

    fn seeds(count: u32) -> std::ops::Range<u32> {
        let asked = |name| std::env::var(name).ok()?.parse().ok();
        let first = asked("FIRST_SEED").unwrap_or(0);
        first..first + asked("SEEDS").unwrap_or(count)
    }

    #[test]
    fn a_drawing_that_changes_ends_as_if_it_were_painted_anew() {
        let mut rasterizer = Rasterizer::default();
        for seed in seeds(120) {
            let mut dice = Dice(seed * 977 + 5);
            let mut before = drawing();
            let mut painted: Option<Painted> = None;
            for step in 0..16 {
                let mut now = before.clone();
                if dice.below(12) == 0 {
                    now.gradients.rotate_left(1);
                } else {
                    dice.change(&mut now.items);
                }
                painted = match painted {
                    Some(painted) => painted.update(&before, &now, &mut rasterizer),
                    None => Painted::new(&now, 2.0, &mut rasterizer),
                };
                let anew = Painted::new(&now, 2.0, &mut rasterizer);
                let (updated, anew) = (whole(painted.as_ref()), whole(anew.as_ref()));
                let pairs = updated.as_flattened().iter().zip(anew.as_flattened());
                let most = pairs.map(|(one, other)| one.abs_diff(*other)).max();
                assert!(most <= Some(1), "seed {seed}, step {step}: off by {most:?}");
                before = now;
            }
        }
    }

    #[test]
    fn only_the_part_that_is_covered_is_painted() {
        let filled = |data, paint| {
            let mut steps = Vec::new();
            parse_path(data, &mut steps);
            Item::Shape(Shape {
                steps,
                map: Affine::default(),
                stroke: None,
                even_odd: false,
                paint,
                opacity: 1.0,
            })
        };
        let red = filled("M10 5h8v4h-8z", Paint::Color([255, 0, 0]));
        let mut drawing = Drawing {
            size: [40.0, 30.0],
            items: vec![red, filled("M35 28h20v20h-20z", Paint::Ink)],
            ..Drawing::default()
        };
        let mut rasterizer = Rasterizer::default();
        let mut paint = |drawing: &Drawing| Painted::new(drawing, 2.0, &mut rasterizer);
        let both = paint(&drawing).expect("two boxes");
        let place = (both.corner(), both.size());
        assert_eq!(place, ([20, 10], [60, 50]), "cut at the view");
        drawing.items.pop();
        let one = paint(&drawing).expect("a box");
        assert_eq!((one.corner(), one.size()), ([20, 10], [16, 8]));
        assert_eq!(one.bytes(), [255, 0, 0, 255].repeat(16 * 8));
        drawing.items.clear();
        assert!(paint(&drawing).is_none());
    }
}
