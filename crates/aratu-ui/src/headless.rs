//! An app with no window, touched, typed into and read as a person would, for tests.

pub(crate) mod device;
mod elsewhere;
pub(crate) mod filling;
mod launch;
pub(crate) mod live;
mod out_of_sight;
mod phone;
mod pictures;
mod reading;
pub(crate) mod replay;
mod settings;
#[cfg(test)]
mod sleeping;
pub(crate) mod story;
mod touch;
mod typing;

use std::cell::RefCell;
use std::panic::Location;
use std::time::{Duration, Instant};

use aratu_raster::Raster;
use aratu_scene::Scene;
use aratu_shell::{
    AppState, Appearance, BackPreview, Config, Insets, Preferences, chosen_appearance,
    set_appearance,
};

use crate::element::source::Source;
use crate::host::pictures::decoded::is_any_decoding;
use crate::host::{baking, environment, flush, gestures, mounting, rest, scrolling, text_input};
use crate::net::{network, server};
use crate::root::Root;
use crate::screen::{forget_app, forget_unowned};
use crate::{
    Element, animation, app_state, back, background, clock, link, locale, settled, task, timer,
    untrack, work,
};
use phone::Phone;

const FRAME_SECONDS: f64 = 1.0 / 120.0;
const MAX_SETTLE_SECONDS: f64 = 20.0;

thread_local! {
    static MOUNTED: RefCell<Option<(Instant, Root)>> = const { RefCell::new(None) };
}

/// An app without a window, for tests: one per thread, with a clock that its methods move. What answers
/// for servers, other apps and the user is in `net`, `system`, `camera`, `notifications` and `auth`.
pub struct Headless {
    scene: Scene,
    size: (f32, f32, f32),
    clock: f64,
    frame: f64,
    epoch: Instant,
    appearance: Appearance,
    preferences: Preferences,
    config: Option<Config>,
    raster: Raster,
    finger: [f32; 2],
    tapped: Option<u64>,
    phone: Phone,
    has_ended: bool,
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
            timer::run_at_end();
            forget_unowned();
        }
        let epoch = Instant::now();
        clock::set_override(Some(epoch));
        locale::start_clock_of_test();
        elsewhere::go_along();
        device::wipe();
        device::begin_new_phone();
        device::count_launch();
        device::set_phone(false);
        server::forget_unanswered();
        network::set_in_test(true);
        set_appearance(None);
        mounting::reset();
        animation::reset();
        work::forget();
        environment::set_window_size([size.0, size.1]);
        environment::set_appearance(Appearance::Light);
        environment::set_text_scale(1.0);
        let preferences = settings::preferences_at_first();
        environment::set_preferences(preferences);
        environment::set_display_scale(size.2);
        environment::set_colors(&Config::default());
        environment::set_safe_area(Insets::default());
        environment::set_bottom_bar(0.0);
        Self {
            scene: Scene::new(),
            size,
            clock: 0.0,
            frame: FRAME_SECONDS,
            epoch,
            appearance: Appearance::Light,
            preferences,
            config: None,
            raster: Raster::default(),
            finger: [0.0; 2],
            tapped: None,
            phone: Phone::default(),
            has_ended: false,
        }
    }

    fn mount(&mut self, root: impl FnOnce() -> Element) {
        MOUNTED.set(Some((self.epoch, Root::mount(&mut self.scene, root))));
        self.set_app_state(AppState::Active);
    }

    fn end_process(&mut self) {
        let mounted = MOUNTED.take().filter(|(epoch, _)| *epoch == self.epoch);
        let (_, root) = mounted.expect("an app that another did not replace");
        root.abandon(&mut self.scene);
        forget_app();
    }

    /// Ends the app as the system does, which calls nothing of it, and deletes its folder.
    #[doc(hidden)]
    pub fn kill(&mut self) {
        let is_open = MOUNTED.with_borrow(|mounted| {
            let mut epochs = mounted.iter().map(|(epoch, _)| *epoch);
            epochs.any(|epoch| epoch == self.epoch)
        });
        if is_open {
            self.end_process();
        }
        device::wipe();
    }

    /// Returns whether this thread has an app without a window.
    pub fn is_running() -> bool {
        clock::is_overridden()
    }

    /// Returns whether a test answers for the phone, and not the tape of an app that is played again.
    #[doc(hidden)]
    pub fn is_asked() -> bool {
        clock::is_of_test()
    }

    /// Opens the app of this thread with a link, as the system does. Before `new`, the app starts
    /// with it.
    pub fn open_link(link: &str) {
        link::open(link);
    }

    /// Replaces the root element as `aratu run` does with a new version of the code.
    #[doc(hidden)]
    pub fn reload(&mut self, root: impl FnOnce() -> Element + 'static) {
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

    /// Lends the scene to what shows it, which marks its changes as seen.
    #[doc(hidden)]
    pub fn lend_scene(&mut self, show: impl FnOnce(&mut Scene)) {
        show(&mut self.scene);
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
            let dt = self.frame.min(end - self.clock);
            self.step(dt);
        }
    }

    /// Advances the clock until only repeated animations move, servers have answered and no work is
    /// pending on other threads. It does not wait for timers.
    #[track_caller]
    pub fn settle(&mut self) {
        self.come_to_rest(server::has_unanswered);
    }

    #[track_caller]
    fn come_to_rest(&mut self, waits_for_server: fn() -> bool) {
        if let Err(why) = self.try_to_rest(waits_for_server) {
            panic!("{why}");
        }
    }

    // What other threads do takes no time of the app: how much it would be is up to the machine.
    fn try_to_rest(&mut self, waits_for_server: fn() -> bool) -> Result<(), String> {
        let (end, began) = (self.clock + MAX_SETTLE_SECONDS, Instant::now());
        let mut by = self.frame;
        loop {
            let is_moving = self.step(by);
            let waits = waits_for_server();
            if is_moving || waits {
                if self.clock >= end {
                    let what = if waits {
                        "waiting for a server, whose answer `advance` goes on to,"
                    } else {
                        "moving"
                    };
                    return Err(format!("still {what} after {MAX_SETTLE_SECONDS} seconds"));
                }
                by = self.frame;
                continue;
            }
            by = 0.0;
            let is_waiting = background::is_any_pending() || is_any_decoding();
            if !task::is_any_ready() {
                if !is_waiting {
                    if untrack(app_state) == AppState::Active && settled::tell() {
                        continue;
                    }
                    gestures::end_streak();
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            if began.elapsed().as_secs_f64() >= MAX_SETTLE_SECONDS {
                return Err(format!("still at work after {MAX_SETTLE_SECONDS} seconds"));
            }
        }
    }

    /// Returns where each `repeat` was begun that a `canvas` or an effect reads, and that goes on.
    #[doc(hidden)]
    pub fn unknown_loops(&self) -> Vec<&'static Location<'static>> {
        let loops = animation::less::unknown_loops().into_iter();
        loops.filter_map(Source::place).collect()
    }

    /// Returns whether something is on its way to where it stays.
    #[doc(hidden)]
    pub fn is_moving(&self) -> bool {
        scrolling::needs_inertia_frames() || animation::is_any_ending() || rest::has_work_left()
    }

    fn step(&mut self, dt: f64) -> bool {
        self.clock += dt;
        clock::set_override(Some(self.epoch + Duration::from_secs_f64(self.clock)));
        server::answer_due();
        gestures::fire_long_presses(self.clock);
        timer::run_due(clock::now());
        let coasting = scrolling::advance_inertia(dt as f32, None);
        animation::advance_by(dt as f32);
        self.flush();
        coasting || animation::is_any_ending() || rest::has_work_left()
    }

    fn flush(&mut self) {
        task::run_ready();
        environment::set_appearance(self.shown_appearance());
        self.lay_out();
        self.cover_app();
        filling::hear(text_input::take_form_events());
    }

    fn forget_the_phone() {
        Self::give_nothing();
        clock::set_override(None);
        device::wipe();
    }

    fn shown_appearance(&self) -> Appearance {
        match &self.config {
            Some(config) => config.appearance_in(self.appearance),
            None => chosen_appearance().unwrap_or(self.appearance),
        }
    }

    fn lay_out(&mut self) {
        let (width, height, scale) = self.size;
        flush::flush(&mut self.scene, width, height, scale);
    }
}

impl Drop for Headless {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let is_mounted = |(epoch, _): &mut (Instant, Root)| *epoch == self.epoch;
        let mounted = MOUNTED.with_borrow_mut(|mounted| mounted.take_if(is_mounted));
        if let Some((_, root)) = mounted {
            root.unmount(&mut self.scene);
            timer::run_at_end();
            forget_unowned();
            Self::forget_the_phone();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{after, animate, column, listen, now, on_link, row, signal, text, work_guard};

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
    fn the_work_of_other_threads_takes_no_time_of_the_app() {
        let (is_late, answer) = (signal(false), signal(0));
        let mut app = Headless::new(100.0, 100.0, 1.0, || text("App"));
        after(Duration::from_millis(500), move || is_late.set(true));
        crate::spawn(async move {
            for _ in 0..3 {
                let slow = || std::thread::sleep(Duration::from_millis(50));
                crate::background(slow).await;
                answer.update(|answer| *answer += 1);
            }
        });
        let before = app.clock;
        app.settle();
        assert_eq!((answer.get(), is_late.get()), (3, false));
        assert!(app.clock - before < 2.0 * FRAME_SECONDS, "{}", app.clock);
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
    fn a_timer_that_a_tap_began_ends_with_its_app() {
        let count = signal(0);
        let open = move || {
            let later = move || after(Duration::from_secs(1), move || count.update(|it| *it += 1));
            let mut app = Headless::new(100.0, 100.0, 1.0, move || text("Send").on_tap(later));
            app.tap("Send");
            app
        };
        let another = || Headless::new(100.0, 100.0, 1.0, || text("Another app"));
        drop(open());
        another().advance(2.0);
        assert_eq!(count.get(), 0, "the app was closed");
        let _replaced = open();
        another().advance(2.0);
        assert_eq!(count.get(), 0, "another took its place");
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
}
