//! A walk through an app at random, by finger and by code, ends as the same app opened at its end:
//! screens are swiped back half way, sheets close as they open, and rows are dragged as others come.

mod pages;
mod tracks;

use std::fmt::Debug;
use std::sync::mpsc::{Receiver, Sender, channel};

use aratu_scene::Image;
use aratu_shell::{BackEdge, BackPreview, Preferences};

use self::pages::{App, Place};
use super::marks::{Look, left_over, marks, torn_mask};
use super::seeds;
use crate::host::{baking, testing, text_input};
use crate::{Appearance, Headless, Insets, Node, Rgba, clock, fling, untrack};

// Letters that are turned or scaled have another rim where they are at the edge of the atlas.
const SLACK: u8 = 24;
const FEW: usize = 40;
const FRAME_SECONDS: f64 = 1.0 / 120.0;
const FRAMES_UNTIL_THUMBS_ARE_GONE: u32 = 240;

struct Seen {
    looks: Vec<Look>,
    picture: Image,
}

struct Random(u32);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }
}

struct Walk {
    app: App,
    place: Place,
    phone: Headless,
    random: Random,
    next: u32,
    story: Vec<&'static str>,
    sleeps: bool,
}

impl Place {
    fn appearance(&self) -> Appearance {
        if self.is_dark {
            Appearance::Dark
        } else {
            Appearance::Light
        }
    }
}

impl Seen {
    fn of(phone: &mut Headless) -> Self {
        let looks = marks(phone.scene(), true).into_iter().map(|mark| mark.look);
        let mut looks: Vec<_> = looks.filter(|look| !is_ground(look)).collect();
        looks.sort_unstable();
        let picture = phone.picture();
        Self { looks, picture }
    }
}

// A screen over others has the color of the window behind it, or nothing that shows.
fn is_ground([kind, .., fill, _, _, line, _, _]: &Look) -> bool {
    let window = u32::from_le_bytes(Rgba::WHITE.0) as f32;
    let grounds = [0, (f64::from(window) * 32.0).round() as i64];
    (*kind, *line) == (0, 0) && grounds.contains(fill)
}

fn first_other_pixel(here: &Image, anew: &Image) -> Option<String> {
    let (one, other) = (here.pixels(), anew.pixels());
    let pixels = one.chunks_exact(4).zip(other.chunks_exact(4));
    let is_other = |(one, other): (&[u8], &[u8])| {
        let mut channels = one.iter().zip(other);
        channels.any(|(one, other)| one.abs_diff(*other) > SLACK)
    };
    let others: Vec<usize> = pixels
        .enumerate()
        .filter(|(_, pair)| is_other(*pair))
        .map(|(at, _)| at)
        .collect();
    let first = *others.get(..=FEW)?.first()?;
    let width = here.width() as usize;
    let color = |all: &[u8]| all[first * 4..][..4].to_vec();
    Some(format!(
        "{} pixels are others, the first at {:?}: {:?} here and {:?} anew",
        others.len(),
        [first % width, first / width],
        color(&one),
        color(&other),
    ))
}

fn open(place: &Place) -> (App, Headless) {
    let ([width, height], app) = (place.window, App::at(place));
    Headless::set_right_to_left(place.is_mirrored);
    Headless::set_preferences(place.preferences);
    let mut phone = Headless::new(width, height, place.scale, || app.root());
    phone.set_text_scale(place.letters);
    phone.set_safe_area(place.bars);
    phone.set_appearance(place.appearance());
    (app, phone)
}

fn come_to_rest(phone: &mut Headless) {
    text_input::leave_field();
    phone.settle();
    testing::rewind_fields();
    phone.advance(0.0);
    phone.settle();
    phone.advance(f64::from(FRAMES_UNTIL_THUMBS_ARE_GONE) * FRAME_SECONDS);
    phone.settle();
}

fn open_all(places: &Receiver<Place>, seen: &Sender<Seen>) {
    for place in places {
        let (app, mut phone) = open(&place);
        phone.settle();
        app.tab.set(place.tab);
        phone.settle();
        for (key, at) in &place.scrolled {
            app.position(*key).set(*at);
        }
        come_to_rest(&mut phone);
        if seen.send(Seen::of(&mut phone)).is_err() {
            break;
        }
    }
}

impl Walk {
    fn begin(seed: u32) -> Self {
        let place = Place::first(seed as usize % 4, seed % 3 == 1);
        let (app, phone) = open(&place);
        Self {
            app,
            place,
            phone,
            random: Random(seed),
            next: 2,
            story: Vec::new(),
            sleeps: seed % 8 >= 4,
        }
    }

    fn last(&self, count: usize) -> &[&'static str] {
        &self.story[self.story.len().saturating_sub(count)..]
    }

    // On a phone the app sleeps while the compositor plays what moves.
    fn pass(&mut self, frames: u32) {
        let seconds = f64::from(frames) * FRAME_SECONDS;
        if self.sleeps {
            self.phone.play(seconds);
        } else {
            self.phone.advance(seconds);
        }
    }

    fn note_where_it_is(&mut self) {
        let app = &self.app;
        let tab = app.tab.get_untracked();
        self.place.has_seen_both_tabs |= tab != self.place.tab;
        self.place.tab = tab;
        self.place.sheet = app.sheet.get_untracked();
        self.place.is_busy = app.is_busy.get_untracked();
        self.place.items = app.items.get_untracked();
        self.place.words = app.words.get_untracked();
        self.place.scrolled = app.scrolled();
        let depths = app.stacks.map(|stack| untrack(|| stack.depth()));
        for (open, depth) in self.place.open.iter_mut().zip(depths) {
            open.truncate(depth);
        }
    }

    fn point(&mut self) -> [f32; 2] {
        let [width, height] = self.place.window;
        let part = [0.05, 0.3, 0.5, 0.8].map(|part| part * width);
        [
            self.random.pick(&part),
            self.random.below(height as u32) as f32,
        ]
    }

    fn drag(&mut self) -> &'static str {
        let from = self.point();
        self.phone.press(from);
        let is_held = self.random.below(3) == 0;
        if is_held {
            self.phone.advance(0.6);
        }
        let is_across = self.random.below(2) == 0;
        let mut at = from;
        for _ in 0..=self.random.below(3) {
            let by = self.random.pick(&[-120.0, -30.0, 25.0, 90.0, 200.0]);
            at[usize::from(!is_across)] += by;
            let seconds = self.random.pick(&[0.02, 0.05, 0.2]);
            self.phone.move_finger(at, seconds);
        }
        if self.random.below(4) == 0 {
            self.act_by_code();
        }
        self.phone.lift();
        if is_held {
            "drag of what is held"
        } else {
            "drag"
        }
    }

    fn preview_back(&mut self) -> &'static str {
        let edges = [None, Some(BackEdge::Left), Some(BackEdge::Right)];
        self.phone
            .preview_back(BackPreview::Began(self.random.pick(&edges)));
        for _ in 0..self.random.below(4) {
            let progress = self.random.pick(&[0.0, 0.2, 0.6, 1.0]);
            self.phone
                .preview_back(BackPreview::Moved { progress, by: 0.0 });
            self.phone.advance(2.0 * FRAME_SECONDS);
        }
        if self.random.below(2) == 0 {
            self.phone.preview_back(BackPreview::Cancelled);
            return "back, and not";
        }
        self.phone.go_back();
        "back"
    }

    fn write(&mut self) -> &'static str {
        let at = self.point();
        self.phone.tap_at(at[0], at[1]);
        if text_input::text_input().is_some() {
            self.phone
                .type_text(self.random.pick(&["a", "crabs and more ", "\n"]));
            return "write";
        }
        "tap"
    }

    fn new_screen(&mut self) -> u32 {
        self.next += 1 + self.random.below(5);
        self.next
    }

    fn set_screens(&mut self) {
        let (tab, new) = (self.app.tab.get_untracked(), self.new_screen());
        let mut screens = self.place.open[tab].clone();
        match self.random.below(4) {
            0 => screens.reverse(),
            1 => screens.insert(self.random.below(screens.len() as u32 + 1) as usize, new),
            2 => drop(screens.remove(0)),
            _ => screens = vec![new],
        }
        if !screens.is_empty() {
            self.app.stacks[tab].set(screens.clone());
            self.place.open[tab] = screens;
        }
    }

    fn change_items(&mut self) {
        let mut items = self.app.items.get_untracked();
        let at = self.random.below(items.len() as u32 + 1) as usize;
        match self.random.below(4) {
            0 => items.truncate(at),
            1 => items.rotate_left(at),
            _ => items.insert(at, 100 + self.new_screen()),
        }
        self.app.items.set(items);
    }

    fn turn(&mut self) {
        let windows = [[300.0, 500.0], [300.0, 500.0], [500.0, 300.0]];
        self.place.window = self.random.pick(&windows);
        self.place.scale = self.random.pick(&[2.0, 2.0, 3.0]);
        self.place.letters = self.random.pick(&[1.0, 1.0, 2.0]);
        self.place.bars = Insets {
            top: self.random.pick(&[0.0, 30.0]),
            bottom: self.random.pick(&[0.0, 20.0]),
            ..Insets::default()
        };
        let [width, height] = self.place.window;
        self.phone.set_size(width, height);
        self.phone.set_display_scale(self.place.scale);
        self.phone.set_text_scale(self.place.letters);
        self.phone.set_safe_area(self.place.bars);
        self.place.is_dark = self.random.below(3) == 0;
        self.phone.set_appearance(self.place.appearance());
        self.place.is_mirrored ^= self.random.below(4) == 0;
        Headless::set_right_to_left(self.place.is_mirrored);
    }

    fn change_preferences(&mut self) {
        let mut asks = || self.random.below(2) == 0;
        let now = Preferences {
            reduced_motion: asks(),
            added_weight: if asks() { Preferences::BOLD_TEXT } else { 0 },
            ..Preferences::NONE
        };
        self.place.preferences = now;
        self.phone.set_reduced_motion(now.reduced_motion);
        self.phone.set_bold_text(now.added_weight != 0);
    }

    fn act_by_code(&mut self) -> &'static str {
        let tab = self.app.tab.get_untracked();
        let stack = self.app.stacks[tab];
        self.note_where_it_is();
        match self.random.below(15) {
            0..=2 => {
                let screen = self.new_screen();
                self.place.open[tab].push(screen);
                stack.push(screen);
                "push"
            }
            3 => {
                stack.pop();
                "pop"
            }
            4 => {
                stack.pop_to_root();
                "pop to the first"
            }
            5 => {
                self.set_screens();
                "set"
            }
            6 => {
                self.app.tab.set(1 - tab);
                "tab"
            }
            7 | 8 => {
                let sheets = [None, Some(1), Some(2)];
                self.app.sheet.set(self.random.pick(&sheets));
                "sheet"
            }
            9 => {
                self.app.is_busy.toggle();
                "busy"
            }
            10 => {
                self.change_items();
                "items"
            }
            11 => {
                self.turn();
                "turned"
            }
            12 => {
                self.change_preferences();
                "preferences"
            }
            _ => {
                let screen = self.place.open[tab].last().copied().unwrap_or(0);
                let position = self.app.position(screen);
                if self.random.below(2) == 0 {
                    let by = self.random.pick(&[-90.0, 40.0, 700.0]);
                    position.set(position.get_untracked() + by);
                    return "scroll";
                }
                fling(position, self.random.pick(&[-3_000.0, 800.0, 6_000.0]));
                "fling"
            }
        }
    }

    fn act(&mut self, when: &str) {
        let what = self.random.below(10);
        if (0..=3).contains(&what) {
            tracks::expect_to_take_back_what_shows(&mut self.phone, when);
        } else {
            baking::update_signals(clock::now());
        }
        let done = match what {
            0..=2 => self.drag(),
            3 => self.write(),
            4 => self.preview_back(),
            _ => self.act_by_code(),
        };
        self.phone.end_call();
        self.story.push(done);
    }
}

fn expect_the_same<T: Clone + Debug + PartialEq>(here: &[T], anew: &[T], when: &str) {
    if here == anew {
        return;
    }
    let (extra, missing) = (left_over(here, anew), left_over(anew, here));
    let counts = format!("{} here and {} anew", here.len(), anew.len());
    panic!("{when}: {counts}\nonly here: {extra:?}\nonly anew: {missing:?}");
}

fn walk(seed: u32, rounds: u32, places: &Sender<Place>, seen: &Receiver<Seen>) {
    let mut walk = Walk::begin(seed);
    for round in 0..rounds {
        for _ in 0..=walk.random.below(4) {
            let when = format!("seed {seed}, round {round}, after {:?}", walk.last(4));
            walk.act(&when);
            let frames = walk.random.pick(&[0, 0, 4, 12, 48]);
            walk.pass(frames);
            if walk.random.below(3) == 0 {
                let when = format!("seed {seed}, round {round}, after {:?}", walk.last(4));
                tracks::expect_to_play_as_drawn(&mut walk.phone, &when);
            }
            walk.note_where_it_is();
        }
        walk.pass(FRAMES_UNTIL_THUMBS_ARE_GONE);
        walk.phone.take_back();
        come_to_rest(&mut walk.phone);
        walk.note_where_it_is();
        places
            .send(walk.place.clone())
            .expect("the other thread is there");
        let anew = seen.recv().expect("it opened the app");
        let when = format!(
            "seed {seed}, round {round}, after {:?}, {:?}",
            walk.last(8),
            walk.place
        );
        let here = Seen::of(&mut walk.phone);
        if here.looks != anew.looks {
            let name = |node: Node| format!("{}", node.0.id() & u64::from(u32::MAX));
            println!("{}", testing::layers_of(walk.phone.scene(), name));
        }
        expect_the_same(&here.looks, &anew.looks, &when);
        let other = first_other_pixel(&here.picture, &anew.picture);
        assert!(other.is_none(), "{when}: {}", other.unwrap_or_default());
        let scene = walk.phone.scene();
        let out = testing::layer_out_of_its_scroll_view(scene);
        assert_eq!((out, torn_mask(scene)), (None, None), "{when}");
        assert!(!testing::is_anything_leaving(), "{when}");
    }
}

#[test]
fn a_walk_at_random_ends_as_an_app_that_opens_there() {
    let ((places, to_open), (opened, seen)) = (channel(), channel());
    let other = std::thread::spawn(move || open_all(&to_open, &opened));
    for seed in seeds(12) {
        walk(seed, 8, &places, &seen);
    }
    drop(places);
    other.join().expect("nothing failed there");
}
