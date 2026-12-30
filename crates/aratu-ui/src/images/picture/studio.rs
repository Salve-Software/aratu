//! The app of its own that a picture is made in, on the thread that calls it.

use std::any::Any;
use std::thread;
use std::time::{Duration, Instant};

use aratu_reactive::untrack;
use aratu_scene::{Rect, Rgba, Scene};
use aratu_shell::{Appearance, Preferences};

use super::sheet::Sheet;
use super::{Carried, carried};
use crate::host::environment::{self, WindowColors};
use crate::host::pictures::decoded::is_any_awaited;
use crate::host::{flush, rest};
use crate::root::Root;
use crate::screen::forget_app;
use crate::{
    Align, Element, ElementRef, animation, background, clock, column, element_ref, language, row,
    task, timer, unowned,
};

const FRAME_SECONDS: f32 = 1.0 / 60.0;
const MOST_FRAMES: usize = 1_200;
const LONGEST_WAIT: Duration = Duration::from_secs(20);
const FIRST_HEIGHT: f32 = 2_048.0;
const MOST_PIXELS: f32 = 24_000_000.0;
// Sides are rounded to pixels, which come out a little other at each scale.
const SLACK: f32 = 1.02;

pub(super) struct Look {
    width: f32,
    pub(super) pixels_per_point: f32,
    pub(super) text_scale: f32,
    pub(super) appearance: Appearance,
    preferences: Preferences,
    colors: WindowColors,
    pub(super) background: Option<Rgba>,
    carried: Vec<Carried>,
}

impl Look {
    pub(super) fn of_app(width: f32) -> Self {
        Self {
            width,
            pixels_per_point: untrack(crate::display_scale),
            text_scale: untrack(crate::text_scale),
            appearance: untrack(crate::appearance),
            preferences: untrack(environment::preferences),
            colors: environment::window_colors(),
            background: None,
            carried: carried(),
        }
    }

    fn put_on(&mut self) -> Vec<Box<dyn Any>> {
        forget_app();
        environment::set_font(environment::font_of_app());
        environment::put_on_window_colors(self.colors);
        environment::set_appearance(self.appearance);
        environment::set_text_scale(self.text_scale);
        environment::set_preferences(Preferences {
            reduced_motion: true,
            reduced_transparency: true,
            ..self.preferences
        });
        environment::set_display_scale(self.pixels_per_point);
        environment::set_window_size([self.width, FIRST_HEIGHT]);
        language::tell_direction();
        self.carried.drain(..).map(|put_on| put_on()).collect()
    }

    pub(super) fn show<R>(
        mut self,
        element: impl FnOnce() -> Element,
        take: impl FnOnce(Sheet) -> R,
    ) -> R {
        let carried = self.put_on();
        let mut scene = Scene::new();
        let (width, drawn) = (self.width, unowned(element_ref));
        let root = Root::mount(&mut scene, || {
            let picture = column().width(width).shrink(0.0).reference(drawn);
            row().align(Align::Start).child(picture.child(element()))
        });
        let (frame, scale) = self.come_to_rest(&mut scene, drawn);
        let background = self.background.unwrap_or_else(environment::window_color);
        let taken = take(Sheet::new(&mut scene, (frame, scale), background));
        root.unmount(&mut scene);
        timer::run_at_end();
        forget_app();
        drop(carried);
        taken
    }

    // It is laid out again as it turns out higher than it was given room, or too large for the memory.
    fn come_to_rest(&self, scene: &mut Scene, drawn: ElementRef) -> (Rect, f32) {
        let (mut height, mut scale) = (FIRST_HEIGHT, self.pixels_per_point);
        let mut patience = Patience::new(LONGEST_WAIT);
        loop {
            take_a_turn(scene, [self.width, height], scale);
            let frame = drawn.frame().unwrap_or_default();
            let fitting = (MOST_PIXELS / (frame.w * frame.h).max(1.0)).sqrt();
            if frame.h > height || scale > fitting * SLACK {
                height = height.max(frame.h.ceil());
                scale = scale.min(fitting);
            } else if patience.has_waited_enough() {
                return (frame, scale);
            }
        }
    }
}

pub(crate) fn take_a_turn(scene: &mut Scene, [width, height]: [f32; 2], scale: f32) {
    task::run_ready();
    timer::run_due(clock::now());
    animation::advance_by(FRAME_SECONDS);
    flush::flush(scene, width, height, scale);
}

pub(crate) struct Patience {
    frames: usize,
    end: Instant,
}

impl Patience {
    pub(crate) fn new(longest: Duration) -> Self {
        Self {
            frames: 0,
            end: Instant::now() + longest,
        }
    }

    pub(crate) fn has_waited_enough(&mut self) -> bool {
        self.frames += 1;
        let is_moving = animation::is_any_ending() || task::is_any_ready() || rest::has_work_left();
        if is_moving && self.frames < MOST_FRAMES {
            return false;
        }
        let is_waiting = is_any_awaited() || background::is_any_pending();
        if is_waiting && Instant::now() < self.end {
            thread::sleep(Duration::from_millis(1));
            return false;
        }
        true
    }
}
