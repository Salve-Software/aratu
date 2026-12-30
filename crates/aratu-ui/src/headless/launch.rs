//! An app opened as its user does it, by its `run` function, closed and opened again.

use std::cell::Cell;
use std::rc::Rc;

use aratu_shell::{AppState, Error, Insets};

use super::{FRAME_SECONDS, Headless, device};
use crate::host::environment;
use crate::net::server;
use crate::screen::forget_app;
use crate::{root, saved, spawn, unseen};

const SIZE: [f32; 2] = [390.0, 844.0];
const SCALE: f32 = 3.0;
const LONG_FRAME_SECONDS: f64 = 1.0 / 20.0;
const BARS: Insets = Insets {
    left: 0.0,
    top: 59.0,
    right: 0.0,
    bottom: 34.0,
};

const KEYBOARD: f32 = 336.0;
const LONGEST_UNSEEN_SECONDS: f64 = 25.0;

impl Headless {
    /// Opens the app by its `run` function on a phone of 390 by 844 points, whose bars cover 59 at the
    /// top and 34 at the bottom, and its keyboard 336. Nothing of the app is on its disk.
    pub fn launch(run: impl FnOnce() -> Result<(), Error>) -> Self {
        Self::launch_with(SCALE, FRAME_SECONDS, run)
    }

    /// As `launch`, in less time, for what opens an app a thousand times: a point has one pixel, and an
    /// animation 20 frames a second. A finger moves as finely as on a phone.
    #[doc(hidden)]
    pub fn launch_coarsely(run: impl FnOnce() -> Result<(), Error>) -> Self {
        Self::launch_with(1.0, LONG_FRAME_SECONDS, run)
    }

    fn launch_with(scale: f32, frame: f64, run: impl FnOnce() -> Result<(), Error>) -> Self {
        let mut app = Self::begin((SIZE[0], SIZE[1], scale));
        app.frame = frame;
        app.phone.has_marks = true;
        device::set_phone(true);
        app.phone.keyboard = KEYBOARD;
        app.set_safe_area(BARS);
        app.open(run);
        app
    }

    /// Closes the app as its user does, and opens it again. What is `persisted`, in a database or in
    /// a file is still there. All the rest begins anew.
    #[track_caller]
    pub fn relaunch(&mut self, run: impl FnOnce() -> Result<(), Error>) {
        self.close();
        device::count_launch();
        self.open(run);
    }

    fn close(&mut self) {
        if !std::mem::take(&mut self.has_ended) {
            self.hide();
            self.end_process();
        }
    }

    /// Closes the app, and has it do what the system wakes it for: what `run` does before it opens anything,
    /// and what `work` returns. `relaunch` opens it again.
    #[doc(hidden)]
    #[track_caller]
    pub fn work_unseen<F: Future<Output = ()> + 'static>(
        &mut self,
        run: impl FnOnce() -> Result<(), Error>,
        work: impl FnOnce() -> Option<F>,
    ) {
        self.close();
        device::count_launch();
        unseen::as_unseen(|| {
            let run = || run().unwrap_or_else(|error| panic!("{error}"));
            root::stop_before_opening(run);
            if let Some(work) = work() {
                self.wait_for(work);
            }
            forget_app();
        });
        self.has_ended = true;
    }

    #[track_caller]
    fn wait_for(&mut self, work: impl Future<Output = ()> + 'static) {
        let is_done = Rc::new(Cell::new(false));
        let done = Rc::clone(&is_done);
        spawn(async move {
            work.await;
            done.set(true);
        });
        let end = self.clock + LONGEST_UNSEEN_SECONDS;
        self.come_to_rest(server::has_unanswered);
        while !is_done.get() {
            let message = "the system ends work that nobody sees after 25 seconds";
            assert!(self.clock < end, "{message}");
            self.advance(self.frame);
            self.come_to_rest(server::has_unanswered);
        }
    }

    /// Ends the app in the background, as the system does to free memory, and opens it again. `saved`
    /// signals and stacks have their values, and what `relaunch` keeps is there too.
    #[track_caller]
    pub fn restart(&mut self, run: impl FnOnce() -> Result<(), Error>) {
        self.hide();
        let kept = saved::save();
        self.end_process();
        device::count_launch();
        saved::restore(&kept);
        self.open(run);
    }

    #[track_caller]
    fn hide(&mut self) {
        for state in [AppState::Inactive, AppState::Hidden] {
            self.set_app_state(state);
            self.come_to_rest(|| false);
        }
    }

    fn open(&mut self, run: impl FnOnce() -> Result<(), Error>) {
        let (config, build) = root::opened_by(run).unwrap_or_else(|error| panic!("{error}"));
        environment::set_font(config.font);
        self.config = Some(config);
        self.mount(build);
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::Rgba;
    use aratu_shell::{Appearance, Config};

    use super::*;
    use crate::{
        Stack, appearance, column, net, row, run, safe_area, saved, scroll, set_appearance, signal,
        stack, system_bars, text, text_scale,
    };

    const NIGHT: Rgba = Rgba::hex(0x0b1220);

    fn tide() -> Result<(), Error> {
        let config = Config {
            dark_background: Some(NIGHT),
            largest_text: 1.5,
            ..Config::default()
        };
        run(config, || {
            let level = saved("level", 0);
            let shown = move || format!("Tide {}, in letters of {}", level.get(), text_scale());
            column()
                .fill()
                .padding_edges(safe_area)
                .child(text(shown).on_tap(move || level.update(|level| *level += 1)))
        })
    }

    fn corner(app: &mut Headless) -> [u8; 3] {
        let pixels = app.picture();
        [0, 1, 2].map(|channel| pixels.pixels()[channel])
    }

    #[test]
    fn an_app_opens_with_the_colors_and_the_bars_of_a_phone() {
        let mut app = Headless::launch(tide);
        assert_eq!(corner(&mut app), [255; 3]);
        app.set_appearance(Appearance::Dark);
        assert_eq!(corner(&mut app), [0x0b, 0x12, 0x20]);

        let [_, top, ..] = app.find("Tide").expect("the text").frame;
        assert_eq!((top, system_bars().bottom), (59.0, 34.0));
        app.set_text_scale(3.0);
        assert!(app.find("in letters of 1.5").is_some());
    }

    #[test]
    fn an_app_with_no_colors_for_the_dark_stays_light_as_on_a_phone() {
        let shown = || text(|| format!("{:?}", appearance()));
        let mut app = Headless::launch(move || run(Config::default(), shown));
        app.set_appearance(Appearance::Dark);
        assert_eq!(app.read(), ["Light"]);
        set_appearance(Some(Appearance::Dark));
        app.settle();
        assert_eq!(app.read(), ["Dark"], "the app itself chose it");
    }

    #[test]
    fn an_app_opens_with_the_usual_letters_after_one_with_large_ones() {
        let mut app = Headless::launch(tide);
        app.set_text_scale(1.5);
        let app = Headless::launch(tide);
        assert!(app.find("in letters of 1").is_some());
    }

    #[test]
    fn an_app_opens_on_an_iphone() {
        let app = || {
            let screens = Stack::new(0);
            let page = move |number| {
                let title = text(format!("Screen {number}")).height(50.0);
                let rows = (0..number * 40).map(|_| row().height(50.0));
                let page = scroll().child(title.on_tap(move || screens.push(1)));
                page.children(rows)
            };
            stack(screens, page)
        };
        let mut app = Headless::launch(|| run(Config::default(), app));
        app.tap("Screen 0");
        app.settle();
        app.press([200.0, 200.0]);
        app.move_finger([200.0, 400.0], 0.2);
        let [_, y, ..] = app.find("Screen 1").expect("the title").frame;
        assert!(y > 50.0, "a list goes on past its end: {y}");
        app.lift();
        app.settle();
        app.drag([5.0, 400.0], [350.0, 400.0], 0.2);
        app.settle();
        assert_eq!(app.read(), ["Screen 0"], "a finger from the edge goes back");
    }

    #[test]
    fn an_app_that_was_closed_begins_anew() {
        let mut app = Headless::launch(tide);
        app.tap("Tide 0");
        assert!(app.find("Tide 1").is_some());
        app.relaunch(tide);
        assert!(app.find("Tide 0").is_some());
        app.tap("Tide 0");
        assert!(app.find("Tide 1").is_some());
    }

    #[test]
    fn an_app_that_the_system_ended_goes_on_where_it_was() {
        let app = || {
            let screens = Stack::saved("screens", 0);
            let page = move |number: usize| {
                let next = move || screens.push(number + 1);
                text(format!("Screen {number}")).padding(60.0).on_tap(next)
            };
            stack(screens, page)
        };
        let run = move || run(Config::default(), app);
        let mut app = Headless::launch(run);
        app.tap("Screen 0");
        app.settle();
        app.restart(run);
        assert_eq!(app.read(), ["Screen 1"]);
        app.restart(run);
        assert_eq!(app.read(), ["Screen 1"], "also the second time");
        app.relaunch(run);
        assert_eq!(app.read(), ["Screen 0"], "its user closed it");
    }

    #[test]
    fn what_changes_as_an_app_is_hidden_is_saved_too() {
        let run = || {
            run(Config::default(), || {
                let left = saved("left", 0);
                crate::effect(move || {
                    if crate::app_state() == AppState::Hidden {
                        left.update(|left| *left += 1);
                    }
                });
                text(move || format!("Left {} times", left.get()))
            })
        };
        let mut app = Headless::launch(run);
        app.restart(run);
        app.restart(run);
        assert_eq!(app.read(), ["Left 2 times"]);
    }

    #[test]
    fn nothing_is_called_as_the_process_of_an_app_ends() {
        let cleaned = signal(0);
        let run = move || {
            run(Config::default(), move || {
                crate::on_cleanup(move || cleaned.update(|times| *times += 1));
                text("Tide")
            })
        };
        let mut app = Headless::launch(run);
        app.relaunch(run);
        app.restart(run);
        assert_eq!(cleaned.get(), 0, "a phone has no time for it");
        drop(app);
        assert_eq!(cleaned.get(), 1);
    }

    #[test]
    fn an_app_that_is_opened_coarsely_ends_where_the_other_one_does() {
        let run = || {
            run(Config::default(), || {
                let (list, by) = (scroll().fill(), signal(0.0));
                let mark = text("Mark").offset(move || [by.get(), 0.0]);
                let open = move || crate::animate(by, 80.0, 0.4);
                let first = column().child(mark).child(text("Line 0").on_tap(open));
                let lines = (1..90).map(|line| text(format!("Line {line}")));
                list.child(first).children(lines)
            })
        };
        let read = |mut app: Headless| {
            app.settle();
            app.tap("Line 0");
            app.settle();
            let moved = app.find("Mark").map(|mark| mark.frame[0]);
            app.drag([200.0, 700.0], [200.0, 300.0], 0.1);
            app.settle();
            (moved, app.read())
        };
        let finely = read(Headless::launch(run));
        assert_eq!(finely.0, Some(80.0));
        assert_eq!(read(Headless::launch_coarsely(run)), finely);
    }

    #[test]
    fn an_app_that_is_killed_is_called_no_more_and_leaves_nothing() {
        let cleaned = signal(0);
        let run = move || {
            run(Config::default(), move || {
                crate::on_cleanup(move || cleaned.update(|times| *times += 1));
                text("Tide")
            })
        };
        let mut app = Headless::launch(run);
        let folder = Headless::directory();
        std::fs::create_dir_all(&folder).expect("a folder");
        app.kill();
        app.kill();
        drop(app);
        assert_eq!(cleaned.get(), 0);
        assert!(!folder.exists());
        assert_eq!(Headless::launch(run).read(), ["Tide"]);
    }

    #[test]
    fn a_timer_ends_with_the_app_that_the_system_ended() {
        let count = signal(0);
        let run = move || {
            let later = || std::time::Duration::from_secs(1);
            let tap = move || crate::after(later(), move || count.update(|count| *count += 1));
            run(Config::default(), move || {
                text("Send").padding(60.0).on_tap(tap)
            })
        };
        let mut app = Headless::launch(run);
        app.tap("Send");
        app.restart(run);
        app.advance(2.0);
        assert_eq!(count.get(), 0);
    }

    #[test]
    fn an_app_that_ends_before_a_server_answers_does_not_hear_it() {
        let [received, answered] = [signal(0), signal(0)];
        net::respond_after(std::time::Duration::from_secs(30), move |_| {
            received.update(|times| *times += 1);
            Ok(net::Response::default())
        });
        let run = move || {
            let send = move || async move {
                let _sent = net::fetch("https://tide.example/today").await;
                answered.update(|times| *times += 1);
            };
            run(Config::default(), move || {
                let tap = move || crate::spawn(send());
                text("Send").padding(60.0).on_tap(tap)
            })
        };
        let mut app = Headless::launch(run);
        app.tap("Send");
        app.relaunch(run);
        app.tap("Send");
        app.restart(run);
        app.settle();
        assert_eq!((received.get(), answered.get()), (2, 0));
    }

    #[test]
    fn an_app_hears_that_it_is_opened_and_closed() {
        let life = signal(Vec::new());
        let run = move || {
            run(Config::default(), move || {
                crate::effect(move || life.update(|life| life.push(crate::app_state())));
                text("Tide")
            })
        };
        let mut app = Headless::launch(run);
        app.relaunch(run);
        drop(app);
        let expected = [
            AppState::Inactive,
            AppState::Active,
            AppState::Inactive,
            AppState::Hidden,
            AppState::Inactive,
            AppState::Active,
        ];
        assert_eq!(life.get_untracked(), expected);
    }

    #[test]
    fn each_app_has_a_folder_that_goes_with_it() {
        let app = Headless::launch(tide);
        let first = Headless::directory();
        std::fs::create_dir_all(first.join("data")).expect("a folder");
        assert_eq!(Headless::directory(), first);
        drop(app);
        assert!(!first.exists());
        let _other = Headless::launch(tide);
        assert_ne!(Headless::directory(), first);
    }
}
