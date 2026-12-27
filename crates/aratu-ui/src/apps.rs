//! Several apps on one thread, as the screens that another app shows. What each has in thread locals goes
//! aside while another one has its turn. What is not here is of the thread, and so of all of them.

use std::cell::{Cell, RefCell};
use std::thread::LocalKey;

use aratu_reactive::apps::{self, AppId};
use aratu_shell::{Waker, replace_chosen_appearance};

use crate::host::{drafts, environment, less_motion, sight};
use crate::net::network;
use crate::written::relative;
use crate::{
    animation, around, back, bars, host, language, link, phrases, place, saved, task, timer, today,
    written,
};

// So that what one app names is never something else in another.
const IDS_OF_AN_APP: u32 = 32;
const GENERATIONS_OF_AN_APP: u32 = 20;

#[derive(Default)]
pub(crate) struct Kept(Vec<Box<dyn FnMut()>>);

impl Kept {
    pub(crate) fn cell<T: 'static>(&mut self, place: &'static LocalKey<Cell<T>>, own: T) {
        let own = Cell::new(own);
        self.with(move || place.with(|place| place.swap(&own)));
    }

    pub(crate) fn ref_cell<T: 'static>(
        &mut self,
        place: &'static LocalKey<RefCell<T>>,
        mut own: T,
    ) {
        self.with(move || place.with_borrow_mut(|place| std::mem::swap(place, &mut own)));
    }

    pub(crate) fn with(&mut self, swap: impl FnMut() + 'static) {
        self.0.push(Box::new(swap));
    }
}

// It begins with nothing in the thread locals.
pub(crate) struct OpenApp {
    id: AppId,
    kept: Kept,
    is_current: bool,
}

impl OpenApp {
    pub(crate) fn new(waker: Waker) -> Self {
        let id = AppId::open(move || waker.wake());
        let number = id.number();
        let mut kept = Kept::default();
        host::keep_per_app(&mut kept, number << GENERATIONS_OF_AN_APP);
        drafts::keep_per_app(&mut kept);
        environment::keep_per_app(&mut kept);
        less_motion::keep_per_app(&mut kept);
        sight::keep_per_app(&mut kept);
        let first_id = u64::from(number) << IDS_OF_AN_APP;
        timer::keep_per_app(&mut kept, first_id);
        task::keep_per_app(&mut kept, first_id);
        animation::keep_per_app(&mut kept);
        around::keep_per_app(&mut kept);
        back::keep_per_app(&mut kept);
        bars::keep_per_app(&mut kept);
        link::keep_per_app(&mut kept);
        saved::keep_per_app(&mut kept);
        language::keep_per_app(&mut kept);
        phrases::keep_per_app(&mut kept);
        written::keep_per_app(&mut kept);
        relative::keep_per_app(&mut kept);
        today::keep_per_app(&mut kept);
        place::keep_per_app(&mut kept);
        network::keep_per_app(&mut kept);
        let appearance = Cell::new(None);
        kept.with(move || {
            let of_another = replace_chosen_appearance(appearance.get());
            appearance.set(of_another);
        });
        Self {
            id,
            kept,
            is_current: false,
        }
    }

    pub(crate) fn begin_turns(&mut self) {
        self.id.make_current();
        self.swap();
        apps::run_waiting();
    }

    pub(crate) fn end_turns(&mut self) {
        self.swap();
        apps::leave_current();
    }

    fn swap(&mut self) {
        self.is_current = !self.is_current;
        for swap in &mut self.kept.0 {
            swap();
        }
    }
}

impl Drop for OpenApp {
    fn drop(&mut self) {
        if self.is_current {
            self.end_turns();
        }
        self.id.close();
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::Rgba;
    use aratu_shell::{Appearance, Config, chosen_appearance, set_appearance};

    use super::*;

    #[test]
    fn each_app_has_the_colors_of_its_config_and_the_appearance_that_it_chose() {
        let mut apps = [Rgba::BLACK, Rgba::WHITE].map(|background| {
            let mut app = OpenApp::new(Waker::new(|| {}));
            app.begin_turns();
            let is_dark = background == Rgba::BLACK;
            set_appearance(is_dark.then_some(Appearance::Dark));
            environment::set_colors(&Config {
                background,
                ..Config::default()
            });
            app.end_turns();
            app
        });
        let told = [
            (Rgba::BLACK, Some(Appearance::Dark)),
            (Rgba::WHITE, None),
            (Rgba::BLACK, Some(Appearance::Dark)),
        ];
        for (turn, of_app) in told.into_iter().enumerate() {
            let app = &mut apps[turn % 2];
            app.begin_turns();
            assert_eq!((environment::window_color(), chosen_appearance()), of_app);
            app.end_turns();
        }
    }
}
