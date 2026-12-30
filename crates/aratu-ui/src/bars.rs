//! The bars of the phone: a screen without them, and icons that can be read on what is under them.

use std::cell::Cell;
use std::time::{Duration, Instant};

use aratu_scene::{Rect, Rgba, Scene};
use aratu_shell::{Appearance, BarIcons, View};

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::host::environment;
use crate::{Headless, Held, IntoProp, appearance, clock, hold_while};

const BETWEEN_LOOKS: Duration = Duration::from_millis(100);
const LEAST_BAR: f32 = 10.0;
// The clock and the signs of the network are at the sides, and a camera is between them.
const SIDE: f32 = 0.3;
const MIDDLE: f32 = 0.5;
const SLACK: f32 = 0.05;

type OfBars = [BarIcons; 2];

#[derive(Clone, Copy, Default)]
struct Look {
    shown: OfBars,
    seen: OfBars,
    behind: (Rgba, Appearance),
    at: Option<Instant>,
    is_due: bool,
}

thread_local! {
    static HIDDEN: Held = const { Held::new(set) };
    static LOOK: Cell<Look> = Cell::default();
}

/// Hides the status bar and the bar of gestures while `when` is true, for a photo or a drawing, until the
/// screen that calls it closes. `safe_area` stays as it is with them, so nothing moves.
#[track_caller]
pub fn hide_system_bars<Kind>(when: impl IntoProp<bool, Kind>) {
    hold_while(&HIDDEN, "hide_system_bars", when.into_reader());
}

pub(crate) fn are_hidden() -> bool {
    HIDDEN.with(Held::is_on)
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    let own = Held::new(set);
    kept.with(move || HIDDEN.with(|hidden| hidden.swap(&own)));
    kept.cell(&LOOK, Look::default());
}

pub(crate) fn forget() {
    LOOK.take();
}

pub(crate) fn changed_at() -> Option<Instant> {
    LOOK.get().at
}

fn set(is_hidden: bool) {
    if !Headless::is_running() {
        aratu_shell::set_bars_hidden(is_hidden);
    }
}

fn brightness(Rgba([red, green, blue, _]): Rgba) -> f32 {
    let light = [red, green, blue].map(u32::from);
    (light[0] * 299 + light[1] * 587 + light[2] * 114) as f32 / 255_000.0
}

fn icons_on(colors: impl Iterator<Item = Rgba>, now: BarIcons) -> BarIcons {
    let (sum, count) = colors.fold((0.0, 0.0), |(sum, count), color| {
        (sum + brightness(color), count + 1.0)
    });
    if count == 0.0 {
        return BarIcons::AsTheSystem;
    }
    let slack = match now {
        BarIcons::AsTheSystem => 0.0,
        BarIcons::Light => SLACK,
        BarIcons::Dark => -SLACK,
    };
    if sum / count > MIDDLE + slack {
        BarIcons::Dark
    } else {
        BarIcons::Light
    }
}

pub(crate) fn icons_over(scene: &Scene, view: &View, at: Instant, now: OfBars) -> OfBars {
    let below = environment::window_color();
    let (wide, side) = (view.width, view.width * SIDE);
    let top = view.safe_area.top;
    let sides = [0.0, wide - side].map(|x| Rect::new(x, 0.0, side, top));
    let bottom = view.bottom_bar;
    let buttons = Rect::new(side, view.height - bottom, wide - 2.0 * side, bottom);
    let color_in = |region: &Rect| scene.color_in(*region, at, below);
    let is_bar = |region: &&Rect| region.h >= LEAST_BAR;
    [
        icons_on(sides.iter().filter(is_bar).filter_map(color_in), now[0]),
        icons_on([buttons].iter().filter(is_bar).filter_map(color_in), now[1]),
    ]
}

impl Look {
    fn for_the_phone(&self) -> OfBars {
        let own = match self.behind.1 {
            Appearance::Light => BarIcons::Dark,
            Appearance::Dark => BarIcons::Light,
        };
        self.shown.map(|icons| {
            if icons == own {
                BarIcons::AsTheSystem
            } else {
                icons
            }
        })
    }
}

pub(crate) fn look(scene: &Scene, view: &View, moves: bool, comes_to_rest: Option<Instant>) {
    let mut look = LOOK.get();
    let behind = (environment::window_color(), appearance());
    look.is_due |= scene.is_dirty() || behind != look.behind;
    let now = clock::now();
    let is_early = |last: Instant| now.saturating_duration_since(last) < BETWEEN_LOOKS;
    if !look.is_due || moves && look.at.is_some_and(is_early) {
        return LOOK.set(look);
    }
    let seen = icons_over(scene, view, comes_to_rest.unwrap_or(now), look.shown);
    let is_sure = !moves || look.at.is_none() || seen == look.seen;
    let before = look.for_the_phone();
    if is_sure {
        look.shown = seen;
    }
    (look.seen, look.behind, look.at, look.is_due) = (seen, behind, Some(now), moves);
    let [top, bottom] = look.for_the_phone();
    if [top, bottom] != before {
        aratu_shell::set_bar_icons(top, bottom);
    }
    LOOK.set(look);
}

#[cfg(test)]
mod tests {
    use aratu_scene::{LayerId, Placement, QuadStyle, Track};
    use aratu_shell::{Appearance, Insets};

    use super::*;

    const DARK_PHOTO: Rgba = Rgba::rgb(20, 30, 40);
    const VIEW: View = View {
        width: 400.0,
        height: 800.0,
        scale: 1.0,
        safe_area: Insets {
            top: 50.0,
            ..Insets::all(0.0)
        },
        bottom_bar: 0.0,
        appearance: Appearance::Light,
        text_scale: 1.0,
        drawn_ahead: [0.0; 2],
    };

    struct Screen {
        scene: Scene,
        photo: LayerId,
        began: Instant,
    }

    impl Screen {
        fn new() -> Self {
            forget();
            let mut scene = Scene::new();
            let photo = scene.push_layer();
            let whole = Rect::new(0.0, 0.0, 400.0, 300.0);
            scene[photo]
                .quads
                .insert(whole, QuadStyle::fill(DARK_PHOTO));
            Self {
                scene,
                photo,
                began: Instant::now(),
            }
        }

        fn after(&mut self, millis: u64, is_photo_there: bool, moves: bool) -> BarIcons {
            let away = if is_photo_there { 0.0 } else { -400.0 };
            self.scene[self.photo].set_offset([0.0, away]);
            clock::set_override(Some(self.began + Duration::from_millis(millis)));
            look(&self.scene, &VIEW, moves, None);
            clock::set_override(None);
            LOOK.get().shown[0]
        }
    }

    #[test]
    fn what_only_passes_by_changes_nothing() {
        use BarIcons::{Dark, Light};
        let mut screen = Screen::new();
        let steps = [
            (0, false, Dark),
            (100, true, Dark),
            (200, false, Dark),
            (300, true, Dark),
            (400, true, Light),
            (500, false, Light),
            (600, false, Dark),
        ];
        for (millis, is_photo_there, expected) in steps {
            assert_eq!(
                screen.after(millis, is_photo_there, true),
                expected,
                "at {millis}"
            );
        }
    }

    #[test]
    fn what_comes_to_rest_is_seen_at_once() {
        let mut screen = Screen::new();
        assert_eq!(screen.after(0, false, true), BarIcons::Dark);
        assert_eq!(screen.after(8, true, true), BarIcons::Dark, "it moves");
        assert_eq!(screen.after(16, true, false), BarIcons::Light);
    }

    #[test]
    fn a_phone_is_told_only_of_icons_that_are_not_its_own() {
        use BarIcons::{AsTheSystem, Dark, Light};
        let look = |icons, appearance| Look {
            shown: [icons; 2],
            behind: (Rgba::WHITE, appearance),
            ..Look::default()
        };
        let told = |icons, appearance| look(icons, appearance).for_the_phone()[0];
        assert_eq!(told(Dark, Appearance::Light), AsTheSystem);
        assert_eq!(told(Light, Appearance::Light), Light);
        assert_eq!(told(Dark, Appearance::Dark), Dark);
        assert_eq!(told(AsTheSystem, Appearance::Dark), AsTheSystem);
    }

    #[test]
    fn another_color_behind_the_app_is_seen_too() {
        let mut screen = Screen::new();
        assert_eq!(screen.after(0, false, false), BarIcons::Dark);
        screen.scene.take_reorder();
        for layer in screen.scene.layers_mut() {
            layer.forget_changes();
        }
        assert!(!screen.scene.is_dirty());
        environment::set_window_color(Rgba::BLACK);
        assert_eq!(screen.after(100, false, false), BarIcons::Light);
    }

    #[test]
    fn what_moves_by_itself_is_seen_where_it_goes() {
        let mut screen = Screen::new();
        let away = Placement {
            offset: [0.0, -400.0],
            ..Placement::default()
        };
        let (from, until) = (screen.began, screen.began + Duration::from_millis(300));
        let track = Track::new(from, until - from, vec![Placement::default(), away]);
        screen.scene.play_track(screen.photo, track);
        look(&screen.scene, &VIEW, false, Some(until));
        assert_eq!(
            LOOK.get().shown[0],
            BarIcons::Dark,
            "the photo is about to leave"
        );
    }

    #[test]
    #[ignore = "measures"]
    fn what_a_look_costs() {
        let mut scene = Scene::new();
        for _ in 0..60 {
            let layer = scene.push_layer();
            for row in 0..20 {
                let place = Rect::new(0.0, 60.0 + 40.0 * row as f32, 400.0, 40.0);
                scene[layer]
                    .quads
                    .insert(place, QuadStyle::fill(Rgba::WHITE));
            }
        }
        let now = Instant::now();
        let mut icons = OfBars::default();
        for _ in 0..10_000 {
            icons = icons_over(&scene, &VIEW, now, icons);
        }
        println!("{:?} with 1,200 boxes, {icons:?}", now.elapsed() / 10_000);
    }
}
