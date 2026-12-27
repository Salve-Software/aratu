//! What the user and the phone set around an app, which the app hears of.

use aratu_scene::Rgba;
use aratu_shell::{AppState, Appearance, Insets, Locale};

use super::Headless;
use crate::host::{environment, look_ahead};
use crate::language::{self, user};
use crate::net::network;
use crate::{Date, Time, locale, place, today};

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

    /// Changes the clock of the user, which goes on from there with `advance`: to tomorrow, to see what
    /// the app shows then.
    pub fn set_local_time(&mut self, day: Date, time: Time) {
        locale::set_local_time_of_test(day, time);
        today::look_at_the_clock();
        self.flush();
    }

    /// Takes the phone to a place whose clocks are so many hours ahead of UTC, as -3.0 for São Paulo. It is
    /// 0 at first.
    pub fn set_utc_offset(&mut self, hours: f32) {
        locale::set_utc_offset_of_test((hours * 3_600.0).round() as i32);
        today::look_at_the_clock();
        place::tell_if_it_is_another();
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
        Date, Headless, Locale, Time, column, display_scale, local_time, locale, row, signal, text,
    };

    #[test]
    fn a_display_with_fewer_pixels_has_smaller_pictures() {
        let mut app = Headless::new(40.0, 30.0, 3.0, || row().fill());
        assert_eq!(app.picture().width(), 120);
        app.set_display_scale(1.0);
        assert_eq!((app.picture().width(), display_scale()), (40, 1.0));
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
