//! Where two drawings differ, in boxes as small as the steps of their paths tell.

use crate::bounds::{Bounds, EVERYWHERE, intersection, pixels, union, without};
use crate::drawing::bounds_of;
use crate::{Affine, Drawing, Gradient, Group, Item, Paint, PathCommand, Point, Shape, Texels};

const PIXELS_BETWEEN_NEAR_ONES: f32 = 256.0;
const MOST_STEPS_CHANGED_AT_THE_START: usize = 8;

struct Changes<'a> {
    gradients: [&'a [Gradient]; 2],
    map: Affine,
    last: Option<Bounds>,
    tell: &'a mut dyn FnMut(Bounds),
}

#[derive(Clone, Copy, Default)]
struct Pen {
    start: Point,
    at: Point,
}

impl Drawing {
    pub(crate) fn changes_from(&self, before: &Self, map: &Affine, tell: &mut dyn FnMut(Bounds)) {
        let mut changes = Changes {
            gradients: [&before.gradients, &self.gradients],
            map: *map,
            last: None,
            tell,
        };
        changes.between(&before.items, &self.items, EVERYWHERE);
        if let Some(last) = changes.last {
            tell(last);
        }
    }
}

impl Changes<'_> {
    fn between(&mut self, before: &[Item], now: &[Item], area: Bounds) {
        for at in 0..before.len().max(now.len()) {
            match (before.get(at), now.get(at)) {
                (Some(Item::Group(before)), Some(Item::Group(now)))
                    if are_painted_alike(before, now) =>
                {
                    self.between_groups(before, now, area);
                }
                (Some(one), Some(other))
                    if one == other
                        && self
                            .equal_ones_have_equal_gradients(&before[at..=at], &now[at..=at]) => {}
                (Some(Item::Shape(before)), Some(Item::Shape(now)))
                    if self.is_same_style(before, now) =>
                {
                    self.between_shapes(before, now, area);
                }
                (before, now) => {
                    for item in [before, now].into_iter().flatten() {
                        self.add(item.bounds(&self.map), area);
                    }
                }
            }
        }
    }

    fn add(&mut self, bounds: Option<Bounds>, area: Bounds) {
        let Some(bounds) = bounds.and_then(|bounds| part_or_line_within(bounds, area)) else {
            return;
        };
        let Some(last) = self.last else {
            self.last = Some(bounds);
            return;
        };
        let both = union(last, bounds);
        if pixels(both) <= pixels(last) + pixels(bounds) + PIXELS_BETWEEN_NEAR_ONES {
            self.last = Some(both);
        } else {
            self.last = Some(bounds);
            (self.tell)(last);
        }
    }

    fn between_groups(&mut self, before: &Group, now: &Group, area: Bounds) {
        let [one, other] = [before, now].map(|group| group.area_in(&self.map, area));
        if let Some(both) = one
            .zip(other)
            .and_then(|(one, other)| intersection(one, other))
        {
            self.between(&before.items, &now.items, both);
            for (before, now) in before.stencils.iter().zip(&now.stencils) {
                self.between(&before.items, &now.items, both);
            }
        }
        for (group, own, other) in [(before, one, other), (now, other, one)] {
            for part in own.into_iter().flat_map(|own| without(own, other)) {
                self.add(bounds_of(&group.items, &self.map), part);
            }
        }
    }

    fn between_shapes(&mut self, before: &Shape, now: &Shape, area: Bounds) {
        let map = self.map;
        now.changed_steps(before, &mut |points| {
            self.add(now.reached(points, &map), area);
        });
    }

    fn equal_ones_have_equal_gradients(&self, before: &[Item], now: &[Item]) -> bool {
        self.gradients[0] == self.gradients[1]
            || before.iter().zip(now).all(|items| match items {
                (Item::Shape(before), Item::Shape(now)) => {
                    self.is_same_paint(before.paint, now.paint)
                }
                (Item::Bitmap(before), Item::Bitmap(now)) => match (&before.texels, &now.texels) {
                    (
                        Texels::Coverage { paint: before, .. },
                        Texels::Coverage { paint: now, .. },
                    ) => self.is_same_paint(*before, *now),
                    _ => true,
                },
                (Item::Group(before), Item::Group(now)) => {
                    let mut stencils = before.stencils.iter().zip(&now.stencils);
                    self.equal_ones_have_equal_gradients(&before.items, &now.items)
                        && stencils.all(|(before, now)| {
                            self.equal_ones_have_equal_gradients(&before.items, &now.items)
                        })
                }
                _ => true,
            })
    }

    fn is_same_paint(&self, before: Paint, now: Paint) -> bool {
        match (before, now) {
            (Paint::Gradient(before), Paint::Gradient(now)) => {
                let [ones, others] = self.gradients;
                ones.get(usize::from(before)) == others.get(usize::from(now))
            }
            _ => before == now,
        }
    }

    fn is_same_style(&self, before: &Shape, now: &Shape) -> bool {
        let is_solid = |shape: &Shape| {
            let line = shape.stroke.as_ref();
            line.is_none_or(|line| line.dashes.is_empty())
        };
        let goes_over_the_shape = match now.paint {
            Paint::Gradient(at) => {
                let gradient = self.gradients[1].get(usize::from(at));
                gradient.is_some_and(|gradient| gradient.of_box)
            }
            Paint::Ink | Paint::Color(_) => false,
        };
        before.stroke == now.stroke
            && before.map == now.map
            && before.even_odd == now.even_odd
            && before.opacity == now.opacity
            && self.is_same_paint(before.paint, now.paint)
            && is_solid(now)
            && !goes_over_the_shape
    }
}

fn are_painted_alike(before: &Group, now: &Group) -> bool {
    let kinds = |group: &Group| group.stencils.len();
    let mut stencils = before.stencils.iter().zip(&now.stencils);
    before.filter.is_none()
        && now.filter.is_none()
        && before.opacity == now.opacity
        && kinds(before) == kinds(now)
        && stencils.all(|(before, now)| before.kind == now.kind)
}

fn part_or_line_within(bounds: Bounds, area: Bounds) -> Option<Bounds> {
    let low = [0, 1].map(|side| bounds[0][side].max(area[0][side]));
    let high = [0, 1].map(|side| bounds[1][side].min(area[1][side]));
    (low[0] <= high[0] && low[1] <= high[1]).then_some([low, high])
}

impl Shape {
    // What two paths cover differs only between each step of one and its counterpart in the other.
    fn changed_steps(&self, before: &Self, tell: &mut dyn FnMut(&mut dyn Iterator<Item = Point>)) {
        let is_filled = self.stroke.is_none();
        let mut pens = [Pen::default(); 2];
        let mut paths = [before, self].map(|shape| &shape.steps[..]);
        if !is_filled && let Some(firsts) = first_alike(paths) {
            let starts = [0, 1].map(|of| &paths[of][..firsts[of]]);
            let points = starts.into_iter().flatten().flat_map(PathCommand::points);
            tell(&mut points.copied());
            let at = end_of(starts[0]).unwrap_or_default();
            pens = [Pen { start: at, at }; 2];
            paths = [0, 1].map(|of| &paths[of][firsts[of]..]);
        }
        let mut alike = 0;
        for steps in paths[0].iter().zip(paths[1]) {
            let from = pens.map(|pen| pen.at);
            match steps {
                (PathCommand::Move(one), PathCommand::Move(other)) => {
                    if is_filled {
                        tell_line(from, pens.map(|pen| pen.start), tell);
                    }
                    pens = [*one, *other].map(|at| Pen { start: at, at });
                }
                (PathCommand::Line(one), PathCommand::Line(other)) => {
                    tell_line(from, [*one, *other], tell);
                    (pens[0].at, pens[1].at) = (*one, *other);
                }
                (PathCommand::Close, PathCommand::Close) => {
                    tell_line(from, pens.map(|pen| pen.start), tell);
                    pens = pens.map(|Pen { start, .. }| Pen { start, at: start });
                }
                (PathCommand::Quad(_), PathCommand::Quad(_))
                | (PathCommand::Cubic(_), PathCommand::Cubic(_)) => {
                    let [one, other] = [steps.0, steps.1].map(PathCommand::points);
                    if from[0] != from[1] || one != other {
                        let points = one.iter().chain(other).copied();
                        tell(&mut from.into_iter().chain(points));
                    }
                    (pens[0].at, pens[1].at) = (one[one.len() - 1], other[other.len() - 1]);
                }
                _ => break,
            }
            alike += 1;
        }
        let rests = paths.map(|path| &path[alike..]);
        if rests.iter().all(|rest| rest.is_empty()) {
            if is_filled {
                tell_line(pens.map(|pen| pen.at), pens.map(|pen| pen.start), tell);
            }
            return;
        }
        let ends = [0, 1].into_iter().flat_map(|of| {
            let goes_back = is_filled || close_their_first_line(rests[of]);
            [Some(pens[of].at), goes_back.then_some(pens[of].start)]
        });
        let rest = rests.into_iter().flatten().flat_map(PathCommand::points);
        tell(&mut ends.flatten().chain(rest.copied()));
    }
}

fn end_of(steps: &[PathCommand]) -> Option<Point> {
    steps.last()?.points().last().copied()
}

// A line that closes goes back to its start, so another start changes its end as well.
fn first_alike(paths: [&[PathCommand]; 2]) -> Option<[usize; 2]> {
    let goes_on_alike = |[one, other]: [usize; 2]| {
        let [before, now] = paths;
        let is_same = one < before.len() && before.get(one) == now.get(other);
        is_same && end_of(&before[..one]) == end_of(&now[..other])
    };
    let is_closed = |path: &[PathCommand]| path.contains(&PathCommand::Close);
    if goes_on_alike([0; 2]) || paths.into_iter().any(is_closed) {
        return None;
    }
    let both = 1..=2 * MOST_STEPS_CHANGED_AT_THE_START;
    let mut places = both.flat_map(|both| (0..=both).map(move |one| [one, both - one]));
    places.find(|place| goes_on_alike(*place))
}

fn close_their_first_line(steps: &[PathCommand]) -> bool {
    let of_line = steps
        .iter()
        .take_while(|step| !matches!(step, PathCommand::Move(_)));
    of_line.into_iter().any(|step| *step == PathCommand::Close)
}

fn tell_line(
    from: [Point; 2],
    to: [Point; 2],
    tell: &mut dyn FnMut(&mut dyn Iterator<Item = Point>),
) {
    if from[0] == from[1] && to[0] == to[1] {
        return;
    }
    let points = [from[0], from[1], to[0], to[1]];
    let only_goes_on_along = |side: usize| points.iter().all(|point| point[side] == from[0][side]);
    if only_goes_on_along(0) || only_goes_on_along(1) {
        for ends in [from, to] {
            if ends[0] != ends[1] {
                tell(&mut ends.into_iter());
            }
        }
    } else {
        tell(&mut points.into_iter());
    }
}
