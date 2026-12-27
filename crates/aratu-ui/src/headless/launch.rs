//! An app opened as its user does it, by its `run` function, closed and opened again.

use aratu_shell::{AppState, Error, Insets};

use super::{Headless, device};
use crate::host::environment;
use crate::root;

const PHONE: (f32, f32, f32) = (390.0, 844.0, 3.0);
const BARS: Insets = Insets {
    left: 0.0,
    top: 59.0,
    right: 0.0,
    bottom: 34.0,
};

const KEYBOARD: f32 = 336.0;

impl Headless {
    /// Opens the app by its `run` function on a phone of 390 by 844 points, whose bars cover 59 at the
    /// top and 34 at the bottom, and its keyboard 336. Nothing of the app is on its disk.
    pub fn launch(run: impl FnOnce() -> Result<(), Error>) -> Self {
        let mut app = Self::begin(PHONE);
        app.phone.has_marks = true;
        device::set_phone(true);
        app.phone.keyboard = KEYBOARD;
        app.set_safe_area(BARS);
        app.open(run);
        app
    }

    /// Closes the app as its user does, and opens it again. What is `persisted`, in a database or in
    /// a file is still there. All the rest begins anew.
    pub fn relaunch(&mut self, run: impl FnOnce() -> Result<(), Error>) {
        for state in [AppState::Inactive, AppState::Hidden] {
            self.set_app_state(state);
            self.settle();
        }
        self.close();
        device::count_launch();
        self.open(run);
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
        Stack, appearance, column, row, run, safe_area, saved, scroll, set_appearance, signal,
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
    fn an_app_hears_that_it_is_closed() {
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
            AppState::Active,
            AppState::Inactive,
            AppState::Hidden,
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
