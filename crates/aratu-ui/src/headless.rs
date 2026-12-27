//! An app with no window, touched, typed into and read as a person would, for tests.

pub(crate) mod device;
mod launch;
mod phone;
mod pictures;

use std::cell::RefCell;
use std::time::{Duration, Instant};

use aratu_raster::Raster;
use aratu_scene::{Rgba, Scene};
use aratu_shell::{
    Access, AccessAction, AppState, Appearance, BackPreview, Config, Insets, Key, Modifiers,
    Pointer, Role, chosen_appearance, set_appearance,
};

use crate::host::pictures::decoded::is_any_decoding;
use crate::host::{
    access, baking, environment, flush, gestures, keyboard, look_ahead, mounting, rest, scrolling,
    text_input,
};
use crate::root::Root;
use crate::screen::forget_app;
use crate::{Element, animation, back, background, clock, link, net, task, timer};
use phone::Phone;

const FRAME_SECONDS: f64 = 1.0 / 120.0;
const HOLD_SECONDS: f64 = 0.6;
const TOUCH: Pointer = Pointer::Touch(0);
const MAX_SETTLE_SECONDS: f64 = 20.0;

thread_local! {
    static MOUNTED: RefCell<Option<(Instant, Root)>> = const { RefCell::new(None) };
}

/// An app without a window, with a clock moved by its methods, for tests. There is one per thread.
pub struct Headless {
    scene: Scene,
    size: (f32, f32, f32),
    clock: f64,
    epoch: Instant,
    appearance: Appearance,
    largest_text: f32,
    raster: Raster,
    finger: [f32; 2],
    tapped: Option<u64>,
    phone: Phone,
}

impl Headless {
    /// Mounts `root` in a view of this size, replacing what the thread had mounted.
    pub fn new(width: f32, height: f32, scale: f32, root: impl FnOnce() -> Element) -> Self {
        let mut app = Self::begin((width, height, scale));
        app.mount(root);
        app
    }

    fn begin(size: (f32, f32, f32)) -> Self {
        if let Some((_, previous)) = MOUNTED.take() {
            previous.dispose();
        }
        let epoch = Instant::now();
        clock::set_override(Some(epoch));
        device::wipe();
        device::count_launch();
        device::set_phone(false);
        net::forget_unanswered();
        set_appearance(None);
        mounting::reset();
        animation::reset();
        environment::set_window_size([size.0, size.1]);
        environment::set_appearance(Appearance::Light);
        environment::set_text_scale(1.0);
        environment::set_display_scale(size.2);
        environment::set_colors(&Config::default());
        environment::set_safe_area(Insets::default());
        environment::set_bottom_bar(0.0);
        Self {
            scene: Scene::new(),
            size,
            clock: 0.0,
            epoch,
            appearance: Appearance::Light,
            largest_text: f32::INFINITY,
            raster: Raster::default(),
            finger: [0.0; 2],
            tapped: None,
            phone: Phone::default(),
        }
    }

    fn mount(&mut self, root: impl FnOnce() -> Element) {
        MOUNTED.set(Some((self.epoch, Root::mount(&mut self.scene, root))));
        self.flush();
    }

    fn close(&mut self) {
        let mounted = MOUNTED.take().filter(|(epoch, _)| *epoch == self.epoch);
        let (_, root) = mounted.expect("an app that another did not replace");
        root.unmount(&mut self.scene);
        forget_app();
    }

    /// Returns whether this thread has an app without a window.
    pub fn is_running() -> bool {
        clock::is_overridden()
    }

    /// Opens the app of this thread with a link, as the system does. Before `new`, the app starts
    /// with it.
    pub fn open_link(link: &str) {
        link::open(link);
    }

    /// Mounts `root` again with the values that `saved` signals and stacks had, as when the system
    /// ends the app in the background and the user comes back to it.
    pub fn restart(&mut self, root: impl FnOnce() -> Element + 'static) {
        if let Err(panic) = self.replace_root(root) {
            panic!("{panic}");
        }
    }

    pub(crate) fn replace_root(
        &mut self,
        root: impl FnOnce() -> Element + 'static,
    ) -> Result<(), String> {
        let mounted = MOUNTED.take().filter(|(epoch, _)| *epoch == self.epoch);
        let (epoch, mut current) = mounted.expect("an app that another did not replace");
        let result = current.replace(&mut self.scene, Box::new(root));
        MOUNTED.set(Some((epoch, current)));
        self.flush();
        result
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Changes the color behind the app, which is white, as `Config::background` does.
    pub fn set_background(&mut self, color: Rgba) {
        environment::set_window_color(color);
        self.flush();
    }

    /// Changes the size of the window, as when a phone is turned.
    pub fn set_size(&mut self, width: f32, height: f32) {
        self.size = (width, height, self.size.2);
        environment::set_window_size([width, height]);
        self.flush();
    }

    /// Takes the app out of sight, or brings it back.
    pub fn set_app_state(&mut self, state: AppState) {
        environment::set_app_state(&mut self.scene, state);
        self.flush();
    }

    /// Changes the system to light or dark mode.
    pub fn set_appearance(&mut self, appearance: Appearance) {
        self.appearance = appearance;
        self.flush();
    }

    /// Changes the text scale the user chose in the system.
    pub fn set_text_scale(&mut self, scale: f32) {
        environment::set_text_scale(scale.min(self.largest_text));
        self.flush();
    }

    /// Changes how much of each side the bars of the system cover, which is nothing at first.
    pub fn set_safe_area(&mut self, bars: Insets) {
        self.phone.bars = bars;
        environment::set_bottom_bar(bars.bottom);
        self.flush();
    }

    /// Changes how far past the window, across and down, a backend draws what may come in sight.
    pub fn set_drawn_ahead(&mut self, distance: [f32; 2]) {
        look_ahead::set_distance(distance);
        self.flush();
    }

    /// Returns the visible elements in reading order, as an assistive technology gets them.
    pub fn elements(&self) -> Vec<Access> {
        let mut elements = access::elements();
        elements.retain(|element| element.scroll.is_none());
        elements
    }

    /// Returns the visible texts and labels, in reading order.
    pub fn read(&self) -> Vec<String> {
        let elements = self.elements().into_iter();
        let own = elements.filter(|element| !matches!(element.role, Role::NativeView(_)));
        own.map(|element| element.label).collect()
    }

    /// Returns what `announce` or a toast had a screen reader say since this was last called.
    pub fn announced(&mut self) -> Vec<String> {
        access::take_announced()
    }

    /// Returns the first visible element whose label is `label`, or else contains it. An empty field
    /// is also found by its placeholder.
    pub fn find(&self, label: &str) -> Option<Access> {
        let mut elements = self.elements();
        let is_it = |element: &Access| element.label == label || element.hint == label;
        let has_it =
            |element: &Access| element.label.contains(label) || element.hint.contains(label);
        let exact = elements.iter().position(is_it);
        let at = exact.or_else(|| elements.iter().position(has_it))?;
        Some(elements.swap_remove(at))
    }

    fn center_of(&self, label: &str) -> [f32; 2] {
        self.place_to_touch(label, self.found(label).frame)
    }

    fn found(&self, label: &str) -> Access {
        let found = self.find(label);
        found.unwrap_or_else(|| panic!("no {label:?} among {:?}", self.read()))
    }

    /// Taps the element with this label.
    pub fn tap(&mut self, label: &str) {
        let Access { id, frame, .. } = self.found(label);
        let [x, y] = self.place_to_touch(label, frame);
        if self.tapped.replace(id) != Some(id) {
            gestures::end_streak();
        }
        self.tap_at(x, y);
    }

    pub fn tap_at(&mut self, x: f32, y: f32) {
        gestures::finger_down(&mut self.scene, TOUCH, [x, y], self.clock);
        self.flush();
        self.advance(0.05);
        self.finger = [x, y];
        self.lift();
    }

    /// Does what the element with this label offers by a name to assistive technologies.
    pub fn act(&mut self, label: &str, action: &str) {
        let found = self.find(label).unwrap_or_else(|| {
            panic!("no {label:?} among {:?}", self.read());
        });
        let index = found.actions.iter().position(|name| name == action);
        let Some(index) = index else {
            panic!("no {action:?} among {:?}", found.actions);
        };
        access::perform(found.id, AccessAction::Perform(index));
        self.flush();
    }

    /// Long presses the element with this label.
    pub fn hold(&mut self, label: &str) {
        let place = self.center_of(label);
        self.press(place);
        self.advance(HOLD_SECONDS);
        self.lift();
    }

    /// Drags a finger from one point to another in `seconds`, and lifts it.
    pub fn drag(&mut self, from: [f32; 2], to: [f32; 2], seconds: f32) {
        self.press(from);
        self.move_finger(to, seconds);
        self.lift();
    }

    /// Like `drag`, with the finger held where it goes down for as long as a long press takes.
    pub fn drag_held(&mut self, from: [f32; 2], to: [f32; 2], seconds: f32) {
        self.press(from);
        self.advance(HOLD_SECONDS);
        self.move_finger(to, seconds);
        self.lift();
    }

    /// Puts a finger down, which stays there until `lift`.
    pub fn press(&mut self, at: [f32; 2]) {
        self.finger = at;
        gestures::finger_down(&mut self.scene, TOUCH, at, self.clock);
        self.flush();
    }

    /// Moves the finger that is down to another point, in `seconds`.
    pub fn move_finger(&mut self, to: [f32; 2], seconds: f32) {
        let steps = (f64::from(seconds) / FRAME_SECONDS).ceil().max(2.0) as u32;
        let from = self.finger;
        for step in 1..=steps {
            self.advance(FRAME_SECONDS);
            let part = step as f32 / steps as f32;
            self.finger = [0, 1].map(|at| from[at] + (to[at] - from[at]) * part);
            gestures::finger_move(TOUCH, self.finger, self.clock);
            self.flush();
        }
    }

    /// Lifts the finger that is down.
    pub fn lift(&mut self) {
        let lifted = gestures::finger_up(&self.scene, TOUCH, self.finger, self.clock);
        if lifted.focuses_field {
            keyboard::show_keyboard();
        }
        self.flush();
    }

    /// Pinches with two fingers around a point: `apart` is their distance before and after, `turn`
    /// the rotation in radians.
    pub fn pinch(&mut self, about: [f32; 2], apart: [f32; 2], turn: f32, seconds: f32) {
        let steps = (f64::from(seconds) / FRAME_SECONDS).ceil().max(2.0) as u32;
        let at = |part: f32, side: f32| {
            let reach = side * (apart[0] + (apart[1] - apart[0]) * part) / 2.0;
            let (down, across) = (turn * part).sin_cos();
            [about[0] + reach * across, about[1] + reach * down]
        };
        let fingers = [(TOUCH, -1.0), (Pointer::Touch(1), 1.0)];
        for (finger, side) in fingers {
            gestures::finger_down(&mut self.scene, finger, at(0.0, side), self.clock);
        }
        for step in 1..=steps {
            self.advance(FRAME_SECONDS);
            for (finger, side) in fingers {
                gestures::finger_move(finger, at(step as f32 / steps as f32, side), self.clock);
            }
            self.flush();
        }
        for (finger, side) in fingers {
            gestures::finger_up(&self.scene, finger, at(1.0, side), self.clock);
        }
        self.flush();
    }

    /// Returns the selected text, if any.
    pub fn selected(&self) -> Option<String> {
        let state = text_input::text_input()?.state;
        let ends = [state.anchor, state.cursor];
        let [from, to] = [ends[0].min(ends[1]), ends[0].max(ends[1])];
        Some(state.text.get(from..to)?.to_owned())
    }

    /// Returns whether a phone would show its soft keyboard now.
    pub fn is_keyboard_shown(&self) -> bool {
        keyboard::is_wanted()
    }

    /// Writes `text` in the focused field as the input method of a phone, which may still change it
    /// with the next `compose`. It is there for good once something else happens.
    pub fn compose(&mut self, text: &str) {
        let Some(input) = text_input::text_input() else {
            return;
        };
        let mut state = input.state;
        let selected = state.anchor.min(state.cursor)..state.anchor.max(state.cursor);
        let over = state.composing.take().unwrap_or(selected);
        let written = over.start..over.start + text.len();
        state.text.replace_range(over, text);
        state.anchor = written.end;
        state.cursor = written.end;
        state.composing = Some(written);
        text_input::restore(state);
        self.flush();
    }

    /// Types into the focused field.
    pub fn type_text(&mut self, text: &str) {
        text_input::type_text(text);
        self.flush();
    }

    pub fn press_key(&mut self, key: Key, modifiers: Modifiers) {
        text_input::key(key, modifiers);
        self.flush();
    }

    /// Goes back. Returns `false` when the app would be left.
    pub fn go_back(&mut self) -> bool {
        let inside = back::go_back();
        self.flush();
        inside
    }

    /// Does a step of the system's back gesture, which `go_back` completes.
    pub fn preview_back(&mut self, step: BackPreview) {
        back::preview(step);
        self.flush();
    }

    /// Returns whether the app has to draw each frame of what moves now. What only moves, fades or
    /// turns is played by the compositor, and the app sleeps until its end.
    pub fn needs_frames(&mut self) -> bool {
        baking::bake_at_once(&mut self.scene);
        let needs_frames = baking::needs_frames();
        baking::unbake();
        self.lay_out();
        needs_frames
    }

    /// Advances the clock: animations, scrolling, long presses and timers follow it.
    pub fn advance(&mut self, seconds: f64) {
        let end = self.clock + seconds;
        while self.clock < end {
            let dt = FRAME_SECONDS.min(end - self.clock);
            self.step(dt);
        }
    }

    /// Advances the clock until only repeated animations move and no work is pending on other threads.
    /// Timers do not run.
    pub fn settle(&mut self) {
        let (end, began) = (self.clock + MAX_SETTLE_SECONDS, Instant::now());
        loop {
            while self.step(FRAME_SECONDS) || task::is_any_ready() || net::has_unanswered() {
                assert!(
                    self.clock < end,
                    "still moving after {MAX_SETTLE_SECONDS} seconds"
                );
            }
            let is_waiting = background::is_any_pending() || is_any_decoding();
            if task::is_any_ready() {
                continue;
            }
            if !is_waiting {
                return gestures::end_streak();
            }
            let waited = began.elapsed().as_secs_f64();
            assert!(
                waited < MAX_SETTLE_SECONDS,
                "still at work after {MAX_SETTLE_SECONDS} seconds"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn step(&mut self, dt: f64) -> bool {
        self.clock += dt;
        clock::set_override(Some(self.epoch + Duration::from_secs_f64(self.clock)));
        net::answer_all();
        gestures::fire_long_presses(self.clock);
        timer::run_due(clock::now());
        let coasting = scrolling::advance_inertia(dt as f32, None);
        animation::advance_by(dt as f32);
        self.flush();
        coasting || animation::is_any_ending() || rest::has_work_left()
    }

    fn flush(&mut self) {
        task::run_ready();
        environment::set_appearance(chosen_appearance().unwrap_or(self.appearance));
        self.lay_out();
        self.cover_app();
    }

    fn lay_out(&mut self) {
        let (width, height, scale) = self.size;
        flush::flush(&mut self.scene, width, height, scale);
    }
}

impl Drop for Headless {
    fn drop(&mut self) {
        let is_mounted = |(epoch, _): &mut (Instant, Root)| *epoch == self.epoch;
        let mounted = MOUNTED.with_borrow_mut(|mounted| mounted.take_if(is_mounted));
        if let Some((_, root)) = mounted.filter(|_| !std::thread::panicking()) {
            root.unmount(&mut self.scene);
            clock::set_override(None);
            device::wipe();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{
        Role, Signal, after, animate, column, hide_keyboard, list, listen, now, on_link, row,
        signal, text, text_input, work_guard,
    };

    #[test]
    fn what_only_moves_needs_no_frame_of_the_app() {
        let mut places = [false, true].map(|asks| {
            let by = signal(0.0);
            let moved = move || text("mark").offset(move || [100.0 * by.get(), 0.0]);
            let mut app = Headless::new(400.0, 100.0, 1.0, moved);
            assert!(!app.needs_frames(), "nothing moves");
            animate(by, 1.0, 0.25);
            let mut places = Vec::new();
            for _ in 0..40 {
                assert!(!asks || !app.needs_frames(), "the compositor plays it");
                app.advance(1.0 / 120.0);
                places.push(app.find("mark").map(|mark| mark.frame[0]));
            }
            places
        });
        assert_eq!(places[0], places[1], "to ask changes nothing");
        assert_eq!(places[1].pop(), Some(Some(100.0)));

        let count = signal(0.0);
        let counter = move || text(move || format!("{:.0}", count.get()));
        let mut app = Headless::new(400.0, 100.0, 1.0, counter);
        animate(count, 100.0, 0.25);
        assert!(app.needs_frames(), "a text is written again in each one");
        app.settle();
        assert!(!app.needs_frames());
    }

    #[test]
    fn the_keyboard_shows_for_a_field_until_it_is_hidden_or_left() {
        let is_focused = signal(false);
        let mut app = Headless::new(400.0, 100.0, 1.0, move || {
            let field = text_input(signal(String::new())).focused(is_focused);
            let hide = row().size(60.0, 30.0).on_tap(hide_keyboard);
            let field = field.placeholder("Name").size(200.0, 40.0);
            column().child(field).child(hide.child(text("Hide")))
        });
        assert!(!app.is_keyboard_shown());
        app.tap("Name");
        assert!(app.is_keyboard_shown());
        app.tap("Hide");
        assert!(!app.is_keyboard_shown() && is_focused.get());
        app.tap("Name");
        assert!(app.is_keyboard_shown());
        is_focused.set(false);
        app.settle();
        assert!(!app.is_keyboard_shown());
        is_focused.set(true);
        app.settle();
        assert!(app.is_keyboard_shown());
    }

    #[test]
    fn settling_waits_for_the_work_of_other_threads() {
        let answer = signal(None);
        let mut app = Headless::new(100.0, 100.0, 1.0, || text("App"));
        let sender = listen(move |value| answer.set(Some(value)));
        let guard = work_guard();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            sender.send(7);
            drop(guard);
        });
        app.settle();
        assert_eq!(answer.get(), Some(7));
        thread.join().expect("the other thread");
    }

    #[test]
    fn a_closed_app_does_not_react_anymore() {
        let count = signal(0);
        let runs = signal(0);
        let open = || {
            Headless::new(100.0, 100.0, 1.0, move || {
                text(move || {
                    runs.update(|runs| *runs += 1);
                    format!("{} taps", count.get())
                })
            })
        };
        drop(open());
        count.set(1);
        assert_eq!(runs.get(), 1);
        let first = open();
        let second = open();
        count.set(2);
        assert_eq!(runs.get(), 4);
        drop(first);
        assert!(Headless::is_running());
        assert_eq!(second.read(), ["2 taps"]);
        drop(second);
        assert!(!Headless::is_running());
    }

    #[test]
    fn a_label_is_found_tapped_and_read_again() {
        let taps = signal(0);
        let mut app = Headless::new(400.0, 800.0, 2.0, move || {
            column()
                .fill()
                .child(text(move || format!("{} taps", taps.get())))
                .child(
                    row()
                        .padding(10.0)
                        .on_tap(move || taps.update(|taps| *taps += 1))
                        .child(text("Tap me")),
                )
        });
        assert_eq!(app.read(), ["0 taps", "Tap me"]);

        app.tap("Tap");
        app.tap("Tap");

        assert_eq!(app.read(), ["2 taps", "Tap me"]);
        assert_eq!(
            app.find("Tap me").map(|found| found.role),
            Some(Role::Button)
        );
        assert!(app.find("Nothing").is_none());
    }

    #[test]
    fn time_passes_only_when_it_is_told_to() {
        let shown = signal(0.0_f32);
        let said = signal(String::from("waiting"));
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            after(Duration::from_secs(5), move || said.set("done".into()));
            column()
                .fill()
                .child(text(move || said.get()))
                .child(row().size(10.0, 10.0).opacity(move || shown.get()))
        });
        animate(shown, 1.0, 1.0);

        app.advance(0.5);
        assert!((0.5..1.0).contains(&shown.get()), "{}", shown.get());
        app.settle();
        assert_eq!(shown.get(), 1.0);
        assert_eq!(app.read(), ["waiting"], "it is not motion");
        app.advance(4.5);
        assert_eq!(app.read(), ["done"]);
    }

    #[test]
    fn a_timer_asked_for_by_another_waits_its_own_time() {
        let steps = signal(0);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let second = Duration::from_secs(1);
            after(second, move || {
                steps.set(1);
                after(second, move || steps.set(2));
            });
            column()
        });
        app.advance(1.5);
        assert_eq!(steps.get(), 1);
        app.advance(1.0);
        assert_eq!(steps.get(), 2);
    }

    #[test]
    fn a_finger_scrolls_a_list_and_the_list_coasts() {
        let mut app = Headless::new(400.0, 800.0, 1.0, || {
            let row = |index: Signal<usize>| text(move || format!("Row {}", index.get()));
            list(1_000, 50.0, row).fill()
        });
        assert_eq!(app.read()[0], "Row 0");

        app.drag([200.0, 700.0], [200.0, 200.0], 0.1);
        app.settle();

        let first = &app.read()[0];
        let row: usize = first["Row ".len()..].parse().expect("a number");
        assert!(
            row > 15,
            "ten rows under the finger and more after it: {first}"
        );
    }

    #[test]
    fn what_is_timed_with_the_clock_of_the_app_goes_on_with_it() {
        let taken = signal(None);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let began = now();
            after(Duration::from_secs(3), move || {
                taken.set(Some(now() - began));
            });
            column()
        });
        app.advance(4.0);
        let taken = taken.get().expect("three seconds passed").as_secs_f32();
        assert!((3.0..3.02).contains(&taken), "{taken}");
    }

    #[test]
    fn a_link_opens_the_app_or_comes_while_it_runs() {
        let opened = signal(Vec::new());
        let app = move || {
            on_link(move |link| opened.update(|links| links.push(link.to_owned())));
            column()
        };
        Headless::open_link("mail:1");
        let _app = Headless::new(400.0, 800.0, 1.0, app);
        assert_eq!(opened.get(), ["mail:1"]);
        Headless::open_link("mail:2");
        assert_eq!(opened.get(), ["mail:1", "mail:2"]);
    }

    #[test]
    fn a_field_takes_what_is_typed() {
        let name = signal(String::new());
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            column()
                .fill()
                .child(text_input(name).placeholder("Your name").padding(8.0))
        });
        app.tap("Your name");
        app.type_text("Aratu");
        app.press_key(Key::Backspace, Modifiers::default());
        assert_eq!(name.get(), "Arat");
    }
}
