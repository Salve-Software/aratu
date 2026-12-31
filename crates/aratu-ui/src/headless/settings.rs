//! What the user and the phone set around an app, which the app hears of.

use std::cell::Cell;

use aratu_scene::Rgba;
use aratu_shell::{AppState, Appearance, Insets, Locale, Preferences};

use super::Headless;
use crate::host::{access, environment, look_ahead};
use crate::language::{self, user};
use crate::net::network;
use crate::{Date, Time, clocks, locale, today};

thread_local! {
    static AT_FIRST: Cell<Preferences> = const { Cell::new(Preferences::NONE) };
}

pub(super) fn preferences_at_first() -> Preferences {
    AT_FIRST.get()
}

impl Headless {
    /// Sets the language and the region of the user, as `Headless::set_locale("pt-BR")`, for the apps
    /// that this thread opens from then on.
    pub fn set_locale(locale: impl Into<Locale>) {
        user::set_in_test(locale.into());
    }

    /// Mirrors the apps that this thread opens from then on, or not, whatever their language is: to see one
    /// that has no words in Arabic yet as it will be.
    pub fn set_right_to_left(is_mirrored: bool) {
        language::set_direction_in_test(is_mirrored);
    }

    /// Sets what the user asked of all apps, as `Preferences { reduced_motion: true,
    /// ..Preferences::NONE }`, for the apps that this thread opens from then on.
    pub fn set_preferences(preferences: Preferences) {
        AT_FIRST.set(preferences);
    }

    /// Changes the clock of the user, which goes on from there with `advance`: to tomorrow, to see what
    /// the app shows then.
    pub fn set_local_time(&mut self, day: Date, time: Time) {
        locale::set_local_time_of_test(day, time);
        today::look_at_the_clock();
        self.flush();
    }

    /// Takes the phone to another time zone, whose clocks are so many hours ahead of UTC, as
    /// `("America/Sao_Paulo", -3.0)`. It is in `UTC` at first.
    pub fn set_time_zone(&mut self, name: &str, hours: f32) {
        locale::set_time_zone_of_test(name, (hours * 3_600.0).round() as i32);
        clocks::look_again();
        self.flush();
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

    /// Changes how many pixels a point has, which is 3 on the phone of `launch`. With 1 a test that takes
    /// many pictures, or draws much on a `canvas`, is faster.
    pub fn set_display_scale(&mut self, scale: f32) {
        self.size.2 = scale;
        environment::set_display_scale(scale);
        self.flush();
    }

    /// Takes the app out of sight, or brings it back.
    pub fn set_app_state(&mut self, state: AppState) {
        environment::set_app_state(&mut self.scene, state);
        self.flush();
    }

    /// Takes the network away, or gives it back, also for the next launch. Without one every request,
    /// socket and image fails, and what is on its way is lost.
    pub fn set_online(&mut self, is_online: bool) {
        network::set_in_test(is_online);
        self.flush();
    }

    /// Turns a screen reader on or off, for `is_screen_reader_on`. `read` and `find` need none.
    pub fn set_screen_reader(&mut self, is_on: bool) {
        access::set_screen_reader_in_test(is_on);
        self.flush();
    }

    /// Changes the system to light or dark mode.
    pub fn set_appearance(&mut self, appearance: Appearance) {
        self.appearance = appearance;
        self.flush();
    }

    /// Changes the text scale the user chose in the system.
    pub fn set_text_scale(&mut self, scale: f32) {
        let most = self.config.as_ref();
        environment::set_text_scale(most.map_or(scale, |config| config.text_scale_in(scale)));
        self.flush();
    }

    fn ask(&mut self, preferences: Preferences) {
        self.preferences = preferences;
        environment::set_preferences(preferences);
        self.flush();
    }

    /// Changes whether the user asked for less motion, as in the settings of the phone.
    pub fn set_reduced_motion(&mut self, is_reduced: bool) {
        self.ask(Preferences {
            reduced_motion: is_reduced,
            ..self.preferences
        });
    }

    /// Changes whether the user asked for bold letters. A label may be cut only with them.
    pub fn set_bold_text(&mut self, is_bold: bool) {
        self.ask(Preferences {
            added_weight: if is_bold { Preferences::BOLD_TEXT } else { 0 },
            ..self.preferences
        });
    }

    /// Changes whether the user asked for more contrast.
    pub fn set_more_contrast(&mut self, is_more: bool) {
        self.ask(Preferences {
            more_contrast: is_more,
            ..self.preferences
        });
    }

    /// Changes whether the user asked for nothing to shine through.
    pub fn set_reduced_transparency(&mut self, is_reduced: bool) {
        self.ask(Preferences {
            reduced_transparency: is_reduced,
            ..self.preferences
        });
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
}

#[cfg(test)]
mod tests {
    use crate::{
        Date, Headless, Locale, Moment, Time, column, display_scale, is_screen_reader_on,
        local_time, locale, row, signal, text,
    };

    #[test]
    fn a_display_with_fewer_pixels_has_smaller_pictures() {
        let mut app = Headless::new(40.0, 30.0, 3.0, || row().fill());
        assert_eq!(app.picture().width(), 120);
        app.set_display_scale(1.0);
        assert_eq!((app.picture().width(), display_scale()), (40, 1.0));
    }

    #[test]
    fn a_new_phone_has_no_screen_reader_on() {
        let mut app = Headless::new(40.0, 30.0, 1.0, || row().fill());
        assert!(!is_screen_reader_on());
        app.set_screen_reader(true);
        assert!(is_screen_reader_on());
        let _another_phone = Headless::new(40.0, 30.0, 1.0, || row().fill());
        assert!(!is_screen_reader_on());
    }

    #[test]
    fn the_clock_of_a_test_goes_on_from_where_it_is_set() {
        let shown = || (Date::today().to_string(), Time::now().to_string());
        let mut app = Headless::new(40.0, 30.0, 1.0, || row().fill());
        assert_eq!(shown(), ("2026-01-15".into(), "10:00".into()));
        app.advance(59.0);
        assert_eq!((Time::now().minute(), local_time().second), (0, 59));
        app.advance(1.5);
        assert_eq!(shown().1, "10:01");

        let night = Time::new(23, 59).expect("a time of the day");
        app.set_local_time(Date::today().add_days(16), night);
        assert_eq!(shown(), ("2026-01-31".into(), "23:59".into()));
        app.advance(60.0);
        assert_eq!(shown(), ("2026-02-01".into(), "00:00".into()));

        let _another_phone = Headless::new(40.0, 30.0, 1.0, || row().fill());
        assert_eq!(shown(), ("2026-01-15".into(), "10:00".into()));
    }

    #[test]
    fn what_is_made_before_the_app_of_a_test_is_of_the_same_day() {
        let (sent, day) = (Moment::now(), Date::today());
        let _app = Headless::new(40.0, 30.0, 1.0, || row().fill());
        assert_eq!((Moment::now(), Date::today()), (sent, day));
        assert_eq!(day.to_string(), "2026-01-15");
    }

    #[test]
    fn what_reads_the_day_follows_when_another_one_begins() {
        let runs = signal(0);
        let mut app = Headless::new(300.0, 100.0, 1.0, move || {
            let shown = move || {
                runs.set(runs.get_untracked() + 1);
                format!("Today is {}", Date::today())
            };
            column()
                .child(text(shown))
                .child(text(Date::today().to_string()))
        });
        assert_eq!(app.read(), ["Today is 2026-01-15", "2026-01-15"]);

        let late = Time::new(23, 59).expect("a time of the day");
        app.set_local_time(Date::today(), late);
        app.advance(58.0);
        assert_eq!(runs.get(), 1, "it is the same day");
        app.advance(3.0);
        assert_eq!(app.read(), ["Today is 2026-01-16", "2026-01-15"]);

        app.set_local_time(Date::today().add_days(1), Time::default());
        assert_eq!(app.read()[0], "Today is 2026-01-17");
        app.set_local_time(Date::today(), late);
        app.advance(61.0);
        assert_eq!(app.read()[0], "Today is 2026-01-18", "each midnight");
        assert_eq!(runs.get(), 4);
    }

    #[test]
    fn an_app_opens_in_the_language_of_its_user() {
        let open = || Headless::new(400.0, 100.0, 1.0, || text(locale().tag));
        assert_eq!(open().read(), ["en"]);
        let portuguese = Locale {
            tag: "pt-BR".into(),
            first_weekday: 6,
            ..Locale::default()
        };
        Headless::set_locale(portuguese.clone());
        let app = open();
        assert_eq!(app.read(), ["pt-BR"]);
        assert_eq!(locale(), portuguese);
    }
}
