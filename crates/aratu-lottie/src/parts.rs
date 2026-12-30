//! A movie that is ready to play: its sprites, and when those that change do so.

use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use aratu_vector::bounds::intersection;
use aratu_vector::{Affine, Item};

use crate::model::Movie;
use crate::paint::Painter;
use crate::pictures::{Look, Pictures};
use crate::span::Span;
use crate::split::split;
use crate::sprite::Sprite;
use crate::stage::Stage;
use crate::ways::Rule;

const MOST_STEPS: usize = 512;
const MOMENTS: u16 = 48;
const FROM_THE_LAST_MOMENT_TO_THE_END: f32 = 0.01;
const TO_STAND_AT: &str = "reducedmotion";

#[derive(Debug)]
pub(crate) struct Parts {
    pub(crate) stage: Stage,
    pub(crate) sprites: Vec<Sprite>,
    pub(crate) played: [f32; 2],
    runs: Vec<Vec<Run>>,
    stands_at: OnceLock<f32>,
    painted: Mutex<Vec<Weak<Pictures>>>,
}

// What a sprite shows during one step of the timeline. Steps with the same number look the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Run {
    Changes,
    Unseen,
    Same(u32),
}

impl Run {
    pub(crate) fn looks_as(self, shown: Self) -> bool {
        self == Self::Unseen || (self != Self::Changes && self == shown)
    }
}

impl Sprite {
    fn run(&self, stage: &Stage, span: &Span, before: Option<Run>, newest: &mut u32) -> Run {
        let mut seen = self.nodes.iter().filter(|node| span.is_ever_there(node));
        let mut seen = seen.by_ref().peekable();
        if seen.peek().is_none() {
            return Run::Unseen;
        }
        let stays = seen.all(|node| {
            let is_shown_the_same = || span.is_shown_the_same(stage, node);
            span.is_still(stage, node, self.space) && (self.veil.is_some() || is_shown_the_same())
        });
        match before {
            _ if !stays => Run::Changes,
            Some(Run::Same(number)) => Run::Same(number),
            _ => {
                *newest += 1;
                Run::Same(*newest)
            }
        }
    }
}

fn runs_of(stage: &Stage, sprites: &[Sprite]) -> Vec<Vec<Run>> {
    let mut runs = vec![Vec::new(); sprites.len()];
    if sprites.iter().all(|sprite| sprite.is_still) {
        return runs;
    }
    let [from, to] = stage.passes;
    let count = ((to - from).ceil() as usize).clamp(1, MOST_STEPS);
    let time = |step: usize| from + (to - from) * step as f32 / count as f32;
    let mut newest = 0;
    for step in 0..count {
        let span = stage.span([time(step), time(step + 1)]);
        let all = sprites.iter().zip(&mut runs);
        for (sprite, runs) in all.filter(|(sprite, _)| !sprite.is_still) {
            let before = runs.last().copied();
            runs.push(sprite.run(stage, &span, before, &mut newest));
        }
    }
    runs
}

fn moments([from, to]: [f32; 2]) -> impl Iterator<Item = f32> {
    (0..=MOMENTS).map(move |at| from + (to - from) * f32::from(at) / f32::from(MOMENTS))
}

fn opacity_of(item: &Item) -> f32 {
    match item {
        Item::Shape(shape) => shape.opacity,
        Item::Group(group) => group.opacity,
        Item::Bitmap(_) => 1.0,
    }
}

impl Parts {
    pub(crate) fn new(movie: Arc<Movie>, played: [f32; 2], rules: Vec<Rule>) -> Self {
        let [first, end] = played;
        let last = (end - FROM_THE_LAST_MOMENT_TO_THE_END).max(first);
        let (mut stage, nodes) = Stage::new(movie, [first, last], rules);
        let sprites = split(&mut stage, nodes);
        Self {
            played,
            stands_at: OnceLock::new(),
            painted: Mutex::default(),
            runs: runs_of(&stage, &sprites),
            sprites,
            stage,
        }
    }

    pub(crate) fn pictures_that_others_show(
        &self,
        look: &Look,
        time: Option<f32>,
    ) -> Option<Arc<Pictures>> {
        let painted = self.painted.lock().unwrap_or_else(PoisonError::into_inner);
        let mut alive = painted.iter().filter_map(Weak::upgrade);
        alive.find(|pictures| pictures.are(look, time))
    }

    pub(crate) fn share(&self, pictures: Pictures) -> Arc<Pictures> {
        let pictures = Arc::new(pictures);
        let mut painted = self.painted.lock().unwrap_or_else(PoisonError::into_inner);
        painted.retain(|known| known.strong_count() > 0);
        painted.push(Arc::downgrade(&pictures));
        pictures
    }

    pub(crate) fn run_at(&self, sprite: usize, time: f32) -> Run {
        let (runs, [from, to]) = (&self.runs[sprite], self.stage.passes);
        let step = (time - from) / (to - from).max(f32::EPSILON) * runs.len() as f32;
        let step = (step as usize).min(runs.len().saturating_sub(1));
        runs.get(step).copied().unwrap_or(Run::Changes)
    }

    // For reduced motion: the marker with that name, or the moment that covers the largest area.
    pub(crate) fn moment_to_stand_at(&self) -> f32 {
        let [first, last] = self.stage.passes;
        let is_for_that = |name: &str| {
            let letters = name.chars().filter(|letter| letter.is_alphabetic());
            letters.flat_map(char::to_lowercase).eq(TO_STAND_AT.chars())
        };
        *self.stands_at.get_or_init(|| {
            let mut marks = self.stage.movie.marks.iter();
            let mark = marks.find(|mark| is_for_that(&mark.name));
            let marked = mark.map(|mark| mark.frames[0].clamp(first, last));
            marked.unwrap_or_else(|| self.fullest_moment())
        })
    }

    fn fullest_moment(&self) -> f32 {
        let view = [[0.0; 2], self.stage.movie.size];
        let covered = |time: f32| {
            let moment = self.stage.at(time);
            let mut painter = Painter::new(&self.stage, &moment, &[]);
            let map = Affine::default();
            let items = painter.all(&self.sprites, map).into_iter();
            let shares = items.filter_map(|item| {
                let [low, high] = intersection(item.bounds(&map)?, view)?;
                Some((high[0] - low[0]) * (high[1] - low[1]) * opacity_of(&item))
            });
            shares.sum::<f32>()
        };
        let all = moments(self.stage.passes).map(|time| (time, covered(time)));
        let fullest = all.reduce(|best, next| if next.1 > best.1 { next } else { best });
        fullest.map_or(self.stage.passes[0], |(time, _)| time)
    }
}
