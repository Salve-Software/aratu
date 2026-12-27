//! The least tree and the fewest steps that fail in the same way as those of a seed: what they fail
//! without goes, as a step, an element, or a part of its looks.

use std::thread::JoinHandle;
use std::time::Instant;

use aratu_layout::{Align, Length};

use super::plan::{Kind, Lines, Look, Plan, Stance};
use super::steps::Step;
use super::surroundings::Surroundings;
use super::{Reference, follow};
use crate::HitTest;

const MOST_SECONDS: u64 = 60;
const TRIED_AT_ONCE: usize = 4;

#[derive(Clone)]
pub(super) struct Story {
    pub(super) root: Plan,
    pub(super) steps: Vec<Step>,
}

struct Search {
    way: String,
    start: Instant,
}

type Attempt = JoinHandle<Result<usize, String>>;

// The words of the first line, and which of its first two numbers is larger.
fn way_to_fail(why: &str) -> String {
    let line = why.lines().next().unwrap_or_default();
    let numbers = line.split(|it: char| !it.is_ascii_digit());
    let mut numbers = numbers.filter_map(|number| number.parse::<u64>().ok());
    let order = numbers.next().zip(numbers.next());
    let order = order.map(|(one, other)| one.cmp(&other));
    let words = line.split(|it: char| !it.is_alphabetic());
    format!("{} {order:?}", words.collect::<String>())
}

fn end(attempt: Attempt) -> Option<String> {
    match attempt.join() {
        Ok(told) => told.err(),
        Err(panic) => {
            let words = panic.downcast_ref::<String>().map(String::as_str);
            let words = words.or(panic.downcast_ref::<&str>().copied());
            Some(format!("it panicked: {}", words.unwrap_or_default()))
        }
    }
}

const PLAINER_LOOKS: [fn(&mut Look); 36] = [
    |look| look.size[0] = None,
    |look| look.size[1] = None,
    |look| look.grow = 0.0,
    |look| look.padding = Length::Points(0.0),
    |look| look.margin = Length::Points(0.0),
    |look| look.gap = Length::Points(0.0),
    |look| look.is_reversed = false,
    |look| look.is_hidden = false,
    |look| look.align = Align::Stretch,
    |look| look.is_arranged = false,
    |look| look.place = None,
    |look| look.is_relative = false,
    |look| look.words = 0,
    |look| look.ink = 0,
    |look| look.tint = None,
    |look| look.background = None,
    |look| look.border = (0.0, 0),
    |look| look.radius = 0.0,
    |look| look.last_corner = None,
    |look| look.is_raised = false,
    |look| look.is_shaded = false,
    |look| look.is_cut = false,
    |look| look.is_tapped = false,
    |look| look.is_loud = false,
    |look| look.fit = 0,
    |look| look.source = 0,
    |look| look.lines = Lines::AsTheFont,
    |look| look.has_own_ink = true,
    |look| look.bars = 0.0,
    |look| (look.is_sideways, look.goes_both_ways) = (false, false),
    |look| (look.is_glass, look.clips) = (false, false),
    |look| look.spring = None,
    |look| look.is_disabled = false,
    |look| look.finds = HitTest::Boxes,
    |look| look.tells_size = false,
    |look| look.is_mirrored = None,
];

impl Look {
    fn plainer(&self) -> Vec<Self> {
        let plainer = PLAINER_LOOKS.iter().map(|change| {
            let mut look = self.clone();
            change(&mut look);
            look
        });
        plainer.filter(|look| look != self).collect()
    }
}

impl Stance {
    fn plainer(self) -> Vec<Self> {
        let Self {
            offset,
            opacity,
            scale,
            radians,
        } = Self::AT_REST;
        let plainer = [
            Self { offset, ..self },
            Self { opacity, ..self },
            Self { scale, ..self },
            Self { radians, ..self },
        ];
        plainer.into_iter().filter(|it| *it != self).collect()
    }
}

fn plainer_stances(stance: Option<Stance>) -> Vec<Option<Stance>> {
    let Some(stance) = stance else {
        return Vec::new();
    };
    let plainer = stance.plainer().into_iter().map(Some);
    std::iter::once(None).chain(plainer).collect()
}

impl Plan {
    fn less(&self) -> Vec<Self> {
        let mut all = Vec::new();
        for at in 0..self.children.len() {
            let mut without = self.clone();
            let child = without.children.remove(at);
            let mut raised = without.clone();
            all.push(without);
            if !child.children.is_empty() {
                raised.children.splice(at..at, child.children);
                all.push(raised);
            }
        }
        if let Some(mask) = &self.mask {
            let with = |mask| Self {
                mask,
                ..self.clone()
            };
            all.push(with(None));
            let less = mask.less().into_iter();
            all.extend(less.map(|mask| with(Some(Box::new(mask)))));
        }
        for (at, child) in self.children.iter().enumerate() {
            for child in child.less() {
                let mut other = self.clone();
                other.children[at] = child;
                all.push(other);
            }
        }
        let stances = plainer_stances(self.stance).into_iter();
        all.extend(stances.map(|stance| Self {
            stance,
            ..self.clone()
        }));
        let looks = self.look.plainer().into_iter();
        all.extend(looks.map(|look| Self {
            look,
            ..self.clone()
        }));
        if self.kind.takes_children() && self.kind != Kind::Column {
            all.push(Self {
                kind: Kind::Column,
                ..self.clone()
            });
        }
        all
    }
}

impl Step {
    fn less(&self) -> Vec<Self> {
        match self {
            Self::Put { child, into, at } => {
                let less = child.less().into_iter();
                less.map(|child| Self::Put {
                    child,
                    into: *into,
                    at: *at,
                })
                .collect()
            }
            Self::Mask(id, Some(mask)) => {
                let less = mask.less().into_iter();
                less.map(|mask| Self::Mask(*id, Some(mask))).collect()
            }
            Self::Pose(id, stance) => {
                let plainer = stance.plainer().into_iter();
                plainer.map(|stance| Self::Pose(*id, stance)).collect()
            }
            Self::LayOut(id, look) => {
                let plainer = look.plainer().into_iter();
                plainer.map(|look| Self::LayOut(*id, look)).collect()
            }
            Self::Describe(id, kind, look, stance) => {
                let looks = look.plainer().into_iter();
                let looks = looks.map(|look| Self::Describe(*id, *kind, look, *stance));
                let stances = plainer_stances(*stance).into_iter();
                let stances = stances.map(|it| Self::Describe(*id, *kind, look.clone(), it));
                stances.chain(looks).collect()
            }
            Self::Surround(around) => {
                let Surroundings {
                    window,
                    scale,
                    letters,
                    is_dark,
                    is_mirrored,
                    preferences,
                } = Surroundings::USUAL;
                let plainer = [
                    Surroundings { window, ..*around },
                    Surroundings { scale, ..*around },
                    Surroundings { letters, ..*around },
                    Surroundings { is_dark, ..*around },
                    Surroundings {
                        is_mirrored,
                        ..*around
                    },
                    Surroundings {
                        preferences,
                        ..*around
                    },
                ];
                let plainer = plainer.into_iter().filter(|it| it != around);
                plainer.map(Self::Surround).collect()
            }
            Self::Pass => vec![Self::Draw],
            _ => Vec::new(),
        }
    }
}

impl Story {
    fn begin(&self) -> Attempt {
        let Self { root, steps } = self.clone();
        std::thread::spawn(move || follow(&root, &steps, &Reference::new()))
    }

    pub(super) fn why_it_fails(&self) -> Option<String> {
        end(self.begin())
    }

    fn without_some_steps(&self, count: usize) -> Vec<Self> {
        let starts = (0..self.steps.len()).step_by(count);
        let without = starts.map(|start| {
            let end = (start + count).min(self.steps.len());
            Self {
                root: self.root.clone(),
                steps: [&self.steps[..start], &self.steps[end..]].concat(),
            }
        });
        without.collect()
    }

    fn with_less_at(&self, at: usize) -> Vec<Self> {
        let less = self.steps[at].less().into_iter();
        let with = |step| {
            let mut other = self.clone();
            other.steps[at] = step;
            other
        };
        less.map(with).collect()
    }

    fn with_plainer_root(&self) -> Vec<Self> {
        let window = self.root.look.size;
        let looks = self.root.look.plainer().into_iter();
        let looks = looks.filter(|look| look.size == window);
        let with = |look| {
            let mut other = self.clone();
            other.root.look = look;
            other
        };
        looks.map(with).collect()
    }
}

impl Search {
    fn first_that_fails(&self, tried: Vec<Story>) -> Option<Story> {
        for some in tried.chunks(TRIED_AT_ONCE) {
            if self.start.elapsed().as_secs() > MOST_SECONDS {
                return None;
            }
            let attempts: Vec<Attempt> = some.iter().map(Story::begin).collect();
            let told: Vec<Option<String>> = attempts.into_iter().map(end).collect();
            let is_same = |why: &Option<String>| {
                why.as_deref()
                    .is_some_and(|why| way_to_fail(why) == self.way)
            };
            if let Some(at) = told.iter().position(is_same) {
                return Some(some[at].clone());
            }
        }
        None
    }

    fn take_all(&self, story: &mut Story, less: impl Fn(&Story) -> Vec<Story>) -> bool {
        let mut has_shrunk = false;
        while let Some(next) = self.first_that_fails(less(story)) {
            *story = next;
            has_shrunk = true;
        }
        has_shrunk
    }

    fn shorten(&self, story: &mut Story) -> bool {
        let (mut count, mut has_shrunk) = (story.steps.len() / 2, false);
        while count > 0 {
            has_shrunk |= self.take_all(story, |story| story.without_some_steps(count));
            count /= 2;
        }
        has_shrunk
    }
}

pub(super) fn least(mut story: Story) -> Story {
    let Some(why) = story.why_it_fails() else {
        return story;
    };
    let search = Search {
        way: way_to_fail(&why),
        start: Instant::now(),
    };
    loop {
        let mut has_shrunk = search.shorten(&mut story);
        for at in 0..story.steps.len() {
            has_shrunk |= search.take_all(&mut story, |story| story.with_less_at(at));
        }
        has_shrunk |= search.take_all(&mut story, Story::with_plainer_root);
        if !has_shrunk {
            return story;
        }
    }
}
