//! The shapes of a layer at a moment. Styles and modifiers apply to all outlines before them, also to those in
//! groups. So all outlines are in one list, and a style has a range of it.

use std::borrow::Cow;
use std::ops::Range;

use aratu_vector::Affine;

use crate::bezier::Bezier;
use crate::model::{Merge, Movie, Repeater, Shape, Style, Trim};
use crate::modifiers::{cut, length_of, parts_left, round};
use crate::stage::Stage;

// One path, or several after a trim. The map leads to the group that is being read, and at last to the layer.
#[derive(Clone)]
pub(crate) struct Outline<'m> {
    path: Cow<'m, Bezier>,
    more: Vec<Bezier>,
    pub(crate) map: Affine,
}

#[derive(Clone)]
pub(crate) enum Drawn<'m> {
    Styled(Styled<'m>),
    Group(Vec<Self>, f32),
}

#[derive(Clone)]
pub(crate) struct Styled<'m> {
    pub(crate) style: &'m Style,
    pub(crate) outlines: Range<usize>,
    pub(crate) map: Affine,
    pub(crate) rule: Option<usize>,
    pub(crate) opacity: f32,
}

pub(crate) struct Shapes<'m> {
    stage: &'m Stage,
    movie: &'m Movie,
    time: f32,
    pub(crate) outlines: Vec<Outline<'m>>,
    merges: Vec<(Range<usize>, Merge)>,
    pub(crate) work_left: usize,
}

impl<'m> Outline<'m> {
    fn new(path: Cow<'m, Bezier>) -> Self {
        Self {
            path,
            more: Vec::new(),
            map: Affine::default(),
        }
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = &Bezier> {
        std::iter::once(&*self.path).chain(&self.more)
    }

    pub(crate) fn work(&self) -> usize {
        1 + self.paths().map(|path| path.corners.len()).sum::<usize>()
    }

    fn length(&self) -> f32 {
        self.paths().map(length_of).sum()
    }

    fn keep(&mut self, parts: &[[f32; 2]]) {
        let mut before = 0.0;
        let mut left = Vec::new();
        for path in self.paths() {
            let own: Vec<_> = parts
                .iter()
                .map(|ends| ends.map(|end| end - before))
                .collect();
            left.extend(cut(path, &own));
            before += length_of(path);
        }
        let mut left = left.into_iter();
        self.path = Cow::Owned(left.next().unwrap_or_default());
        self.more = left.collect();
    }
}

impl Drawn<'_> {
    fn work(&self) -> usize {
        match self {
            Self::Styled(_) => 1,
            Self::Group(inside, _) => 1 + inside.iter().map(Self::work).sum::<usize>(),
        }
    }

    fn go_through(&mut self, map: &Affine) {
        match self {
            Self::Styled(styled) => styled.map = map.after(&styled.map),
            Self::Group(inside, _) => inside.iter_mut().for_each(|drawn| drawn.go_through(map)),
        }
    }

    fn count_from(&mut self, more: usize) {
        match self {
            Self::Styled(styled) => {
                styled.outlines.start += more;
                styled.outlines.end += more;
            }
            Self::Group(inside, _) => inside.iter_mut().for_each(|drawn| drawn.count_from(more)),
        }
    }
}

fn faded(mut inside: Vec<Drawn<'_>>, opacity: f32) -> Option<Drawn<'_>> {
    if inside.is_empty() || opacity <= 0.0 {
        return None;
    }
    if let [Drawn::Styled(styled)] = &mut inside[..] {
        styled.opacity *= opacity;
        return inside.pop();
    }
    Some(Drawn::Group(inside, opacity))
}

impl<'m> Shapes<'m> {
    pub(crate) fn new(stage: &'m Stage, time: f32, work_left: usize) -> Self {
        Self {
            stage,
            movie: &stage.movie,
            time,
            outlines: Vec::new(),
            merges: Vec::new(),
            work_left,
        }
    }

    // Limits the work, as a few nested repeaters can ask for billions of shapes.
    fn may_do(&mut self, work: usize) -> bool {
        let left = self.work_left.checked_sub(work);
        self.work_left = left.unwrap_or_default();
        left.is_some()
    }

    fn work_from(&self, first: usize) -> usize {
        self.outlines[first..].iter().map(Outline::work).sum()
    }

    pub(crate) fn time(&self) -> f32 {
        self.time
    }

    pub(crate) fn merge_of(&self, outlines: &Range<usize>) -> Option<Merge> {
        let is_within = |own: &Range<usize>| outlines.start <= own.start && own.end <= outlines.end;
        let own = self.merges.iter().rfind(|(own, _)| is_within(own));
        own.map(|(_, merge)| *merge)
    }

    pub(crate) fn list(&mut self, shapes: usize, rule: Option<usize>) -> Vec<Drawn<'m>> {
        let first = self.outlines.len();
        let mut drawn = Vec::new();
        for shape in &self.movie.shapes[shapes] {
            let time = self.time;
            let outline = match shape {
                Shape::Path(path) => path.at(time),
                Shape::Ellipse(ellipse) => Cow::Owned(ellipse.outline(time)),
                Shape::Rectangle(rectangle) => Cow::Owned(rectangle.outline(time)),
                Shape::Star(star) => Cow::Owned(star.outline(time)),
                Shape::Group(group) => {
                    let from = self.outlines.len();
                    let rule = self.stage.rule_of([group.name, 0]).or(rule);
                    let mut inside = self.list(group.shapes, rule);
                    let motion = &self.movie.motions[group.motion];
                    let map = motion.map(time);
                    for outline in &mut self.outlines[from..] {
                        outline.map = map.after(&outline.map);
                    }
                    for drawn in &mut inside {
                        drawn.go_through(&map);
                    }
                    drawn.extend(faded(inside, motion.opacity.value(time)));
                    continue;
                }
                Shape::Style(style) => {
                    drawn.push(Drawn::Styled(Styled {
                        style,
                        outlines: first..self.outlines.len(),
                        map: Affine::default(),
                        rule: self.stage.rule_of(style.names).or(rule),
                        opacity: 1.0,
                    }));
                    continue;
                }
                Shape::Trim(trim) => {
                    self.trim(first, trim);
                    continue;
                }
                Shape::Round(radius) => {
                    self.round(first, radius.value(time));
                    continue;
                }
                Shape::Repeat(repeater) => {
                    drawn = self.repeat(first, drawn, repeater);
                    continue;
                }
                Shape::Merge(merge) => {
                    self.merges.push((first..self.outlines.len(), *merge));
                    continue;
                }
            };
            let outline = Outline::new(outline);
            if self.may_do(outline.work()) {
                self.outlines.push(outline);
            }
        }
        drawn
    }

    fn trim(&mut self, first: usize, trim: &Trim) {
        let ends = trim.ends.each_ref().map(|end| end.value(self.time));
        let shares = parts_left(ends, trim.offset.value(self.time));
        if shares == [[0.0, 1.0]] || !self.may_do(2 * self.work_from(first)) {
            return;
        }
        let outlines = &mut self.outlines[first..];
        let of_all: f32 = if trim.is_over_all {
            outlines.iter().map(Outline::length).sum()
        } else {
            0.0
        };
        let mut before = 0.0;
        for outline in outlines {
            let own = outline.length();
            let whole = if trim.is_over_all { of_all } else { own };
            let parts: Vec<_> = shares
                .iter()
                .map(|ends| ends.map(|end| end * whole - before))
                .collect();
            outline.keep(&parts);
            if trim.is_over_all {
                before += own;
            }
        }
    }

    fn round(&mut self, first: usize, radius: f32) {
        if radius <= 0.0 || !self.may_do(2 * self.work_from(first)) {
            return;
        }
        for outline in &mut self.outlines[first..] {
            outline.path = Cow::Owned(round(&outline.path, radius));
            for path in &mut outline.more {
                *path = round(path, radius);
            }
        }
    }

    fn repeat(
        &mut self,
        first: usize,
        drawn: Vec<Drawn<'m>>,
        repeater: &Repeater,
    ) -> Vec<Drawn<'m>> {
        let work = self.work_from(first) + drawn.iter().map(Drawn::work).sum::<usize>();
        let originals: Vec<_> = self.outlines.drain(first..).collect();
        let copies = repeater.copies.value(self.time).ceil().max(0.0) as usize;
        let copies = copies.min(self.work_left / work.max(1));
        self.work_left -= copies * work;
        let offset = repeater.offset.value(self.time);
        let [from, to] = repeater
            .opacities
            .each_ref()
            .map(|end| end.value(self.time));
        let mut all = Vec::with_capacity(copies);
        for copy in 0..copies {
            let map = repeater.motion.repeated(self.time, copy as f32 + offset);
            let more = self.outlines.len() - first;
            self.outlines
                .extend(originals.iter().map(|outline| Outline {
                    map: map.after(&outline.map),
                    ..outline.clone()
                }));
            let mut copied = drawn.clone();
            for drawn in &mut copied {
                drawn.go_through(&map);
                drawn.count_from(more);
            }
            let part = copy as f32 / (copies.max(2) - 1) as f32;
            all.extend(faded(copied, from + (to - from) * part));
        }
        if repeater.is_upward {
            all.reverse();
        }
        all
    }
}
