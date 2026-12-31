//! What a phone has around an app: bars, and the keyboard that comes for a field.

use aratu_scene::{Rect, Rgba};
use aratu_shell::{Appearance, BarIcons, Insets, View};

use super::Headless;
use crate::host::{environment, keyboard};
use crate::system::{System, system};
use crate::{appearance, bars, clock};

const ISLAND: [f32; 3] = [11.0, 126.0, 37.0];
const HOME_INDICATOR: [f32; 3] = [13.0, 144.0, 5.0];
const KEY_ROWS: [&[f32]; 4] = [
    &[1.0; 10],
    &[1.0; 9],
    &[1.3, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.3],
    &[2.6, 5.4, 2.6],
];
const ROW: f32 = 54.0;
const KEY: [f32; 2] = [33.0, 42.0];
const GAP: f32 = 6.0;
const ABOVE_KEYS: f32 = 51.0;
const LEAST_KEYBOARD: f32 = 100.0;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Phone {
    pub(super) bars: Insets,
    pub(super) covered: Insets,
    pub(super) has_marks: bool,
    pub(super) keyboard: f32,
}

impl Phone {
    // One that is turned has it at its left.
    fn island(&self, [width, height]: [f32; 2]) -> Option<Rect> {
        let [away, long, short] = ISLAND;
        let has_room = |bar: f32| bar > away + short;
        if has_room(self.bars.top) {
            Some(Rect::new((width - long) / 2.0, away, long, short))
        } else {
            let on_its_side = Rect::new(away, (height - long) / 2.0, short, long);
            has_room(self.bars.left).then_some(on_its_side)
        }
    }

    fn home_indicator(&self, [width, height]: [f32; 2]) -> Option<Rect> {
        let [above, long, short] = HOME_INDICATOR;
        let indicator = Rect::new((width - long) / 2.0, height - above, long, short);
        (self.bars.bottom > above).then_some(indicator)
    }
}

struct Paper {
    pixels: Vec<u8>,
    width: usize,
    scale: f32,
}

impl Paper {
    fn fill(&mut self, rect: Rect, radius: f32, color: Rgba) {
        let [x, y, w, h, radius] =
            [rect.x, rect.y, rect.w, rect.h, radius].map(|side| side * self.scale);
        let (left, top) = (x.max(0.0) as usize, y.max(0.0) as usize);
        let right = ((x + w).ceil() as usize).min(self.width);
        let bottom = ((y + h).ceil() as usize).min(self.pixels.len() / 4 / self.width);
        let left = left.min(right);
        let first = ((x + radius).ceil() as usize).clamp(left, right);
        let between_corners = first..((x + w - radius) as usize).clamp(first, right);
        for row in top..bottom {
            let down = (row as f32 + 0.5 - y - h / 2.0).abs() - h / 2.0 + radius;
            let pixels = &mut self.pixels[row * self.width * 4..][..self.width * 4];
            let is_edge = down > radius - 0.5;
            let whole = if is_edge {
                left..left
            } else {
                between_corners.clone()
            };
            for pixel in pixels[whole.start * 4..whole.end * 4].chunks_exact_mut(4) {
                pixel.copy_from_slice(&color.0);
            }
            for column in (left..whole.start).chain(whole.end..right) {
                let across = (column as f32 + 0.5 - x - w / 2.0).abs() - w / 2.0 + radius;
                let inside = across.max(down).min(0.0);
                let outside = across.max(0.0).hypot(down.max(0.0)) + inside - radius;
                let covered = (0.5 - outside).clamp(0.0, 1.0);
                let pixel = &mut pixels[column * 4..][..3];
                for (under, over) in pixel.iter_mut().zip(color.0) {
                    let mixed = f32::from(*under) * (1.0 - covered) + f32::from(over) * covered;
                    *under = mixed.round() as u8;
                }
            }
        }
    }
}

impl Headless {
    /// Gives the phone a soft keyboard of this height, in points. It covers the bottom of the app
    /// while a field is written in. An app that was opened by `launch` has one.
    pub fn set_keyboard(&mut self, height: f32) {
        self.phone.keyboard = height;
        self.flush();
    }

    /// Returns whether the app hides the bars of the phone. A picture has no home indicator then.
    pub fn are_system_bars_hidden(&self) -> bool {
        bars::are_hidden()
    }

    /// Returns how the phone draws the clock and the signs in its status bar, by what the app shows under them.
    pub fn status_bar_icons(&self) -> BarIcons {
        let (width, height, scale) = self.size;
        let view = View {
            width,
            height,
            scale,
            safe_area: self.phone.bars,
            bottom_bar: self.phone.bars.bottom,
            appearance: appearance(),
            text_scale: 1.0,
            drawn_ahead: [0.0; 2],
        };
        let [top, _] = bars::icons_over(&self.scene, &view, clock::now(), Default::default());
        top
    }

    pub(super) fn keyboard_height(&self) -> f32 {
        let has_keyboard = self.phone.keyboard > 0.0;
        if has_keyboard && keyboard::is_wanted() {
            self.phone.keyboard
        } else {
            0.0
        }
    }

    pub(super) fn cover_app(&mut self) {
        let Insets { bottom, .. } = self.phone.bars;
        let covered = Insets {
            bottom: bottom.max(self.keyboard_height()),
            ..self.phone.bars
        };
        let is_told = std::mem::replace(&mut self.phone.covered, covered) == covered;
        if !is_told && environment::set_safe_area(covered) {
            self.lay_out();
        }
    }

    fn height_in_sight(&self, [_, y, _, height]: [f32; 4]) -> f32 {
        height.min(self.size.1 - self.keyboard_height() - y)
    }

    pub(super) fn is_touchable(&self, frame: [f32; 4]) -> bool {
        self.height_in_sight(frame) >= frame[3] / 4.0 && self.is_across(frame)
    }

    fn is_across(&self, [x, _, width, _]: [f32; 4]) -> bool {
        (0.0..=self.size.0).contains(&(x + width / 2.0))
    }

    #[track_caller]
    pub(super) fn place_to_touch(&self, label: &str, frame: [f32; 4]) -> [f32; 2] {
        let [x, y, width, _] = frame;
        let is_touchable = self.is_touchable(frame);
        let is_covered = keyboard::is_wanted() && y < self.size.1;
        assert!(
            self.is_across(frame),
            "{label:?} is at {frame:?}, beside the screen: what is wider than a screen goes in a \
             `horizontal_scroll`"
        );
        assert!(
            is_touchable || !is_covered,
            "{label:?} is under the keyboard. A person drags it away or touches beside the fields: \
             call `hide_keyboard()`, or keep the element over `safe_area`"
        );
        assert!(
            is_touchable,
            "{label:?} is at {frame:?}, below the end of the screen: what is longer than a screen \
             goes in a `scroll`"
        );
        [x + width / 2.0, y + self.height_in_sight(frame) / 2.0]
    }

    pub(super) fn show_as_on_a_phone(&mut self, view: &View) {
        self.size = (view.width, view.height, view.scale);
        let has_keyboard = view.safe_area.bottom > LEAST_KEYBOARD;
        let bars = Insets {
            bottom: view.bottom_bar,
            ..view.safe_area
        };
        self.phone = Phone {
            bars,
            covered: view.safe_area,
            has_marks: system() == System::Iphone,
            keyboard: if has_keyboard {
                view.safe_area.bottom
            } else {
                0.0
            },
        };
    }

    pub(super) fn draw_phone(&self, pixels: Vec<u8>) -> Vec<u8> {
        let (width, height, scale) = self.size;
        let is_dark = appearance() == Appearance::Dark;
        let mut paper = Paper {
            pixels,
            width: (width * scale).round() as usize,
            scale,
        };
        let keyboard = self.keyboard_height();
        if keyboard > 0.0 {
            draw_keyboard(&mut paper, [width, height], keyboard, is_dark);
        }
        if self.phone.has_marks {
            let ink = if is_dark { Rgba::WHITE } else { Rgba::BLACK };
            let island = self.phone.island([width, height]);
            let indicator = self.phone.home_indicator([width, height]);
            let indicator = indicator.filter(|_| !bars::are_hidden());
            for (mark, color) in [(island, Rgba::BLACK), (indicator, ink)] {
                if let Some(mark) = mark {
                    paper.fill(mark, mark.w.min(mark.h) / 2.0, color);
                }
            }
        }
        paper.pixels
    }
}

fn draw_keyboard(paper: &mut Paper, [width, height]: [f32; 2], tall: f32, is_dark: bool) {
    let (ground, key) = if is_dark {
        (Rgba::hex(0x2b2b2d), Rgba::hex(0x6b6b6d))
    } else {
        (Rgba::hex(0xd1d4db), Rgba::WHITE)
    };
    let top = height - tall;
    paper.fill(Rect::new(0.0, top, width, tall), 0.0, ground);
    for (row, keys) in KEY_ROWS.into_iter().enumerate() {
        let y = top + ABOVE_KEYS + row as f32 * ROW;
        let whole: f32 = keys.iter().map(|long| long * KEY[0] + GAP).sum::<f32>() - GAP;
        let mut x = (width - whole) / 2.0;
        for long in keys {
            let long = long * KEY[0];
            paper.fill(Rect::new(x, y, long, KEY[1]), 6.0, key);
            x += long + GAP;
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_shell::{Config, Error, Insets};

    use crate::{
        Headless, column, hide_keyboard, row, run, safe_area, scroll, signal, text, text_input,
    };

    fn form() -> Result<(), Error> {
        run(Config::default(), || {
            let saved = signal(0);
            let field = text_input(signal(String::new())).height(40.0);
            let save = move || saved.update(|times| *times += 1);
            let button = |name| {
                row()
                    .height(50.0)
                    .shrink(0.0)
                    .on_tap(save)
                    .child(text(name))
            };
            let answer = text(move || format!("Saved {} times", saved.get()));
            let page = column()
                .padding_edges(safe_area)
                .child(field.accessibility_label("Title"))
                .child(answer)
                .child(button("Save"));
            let bottom = button("Save below").absolute().bottom(0.0);
            column()
                .fill()
                .child(scroll().flex(1.0).child(page))
                .child(bottom)
        })
    }

    #[test]
    fn the_keyboard_covers_the_app_while_a_field_is_written_in() {
        let mut app = Headless::launch(form);
        assert_eq!(safe_area().bottom, 34.0);
        app.tap("Title");
        assert_eq!(safe_area().bottom, 336.0);
        let pixel = |app: &mut Headless, y: usize| {
            let picture = app.picture();
            let at = (y * 3 * picture.width() as usize + 6) * 4;
            picture.pixels()[at]
        };
        assert_eq!([pixel(&mut app, 500), pixel(&mut app, 520)], [255, 0xd1]);
        app.tap("Save");
        assert!(app.find("Saved 1 times").is_some());
        hide_keyboard();
        app.settle();
        assert_eq!(safe_area().bottom, 34.0);
        assert_eq!(pixel(&mut app, 520), 255);
        app.tap("Save below");
        assert!(app.find("Saved 2 times").is_some());
    }

    #[test]
    fn a_picture_has_the_marks_that_the_bars_have_room_for() {
        let mut app = Headless::launch(|| run(Config::default(), column));
        let mut marks = |size: [f32; 2], bars: Insets| {
            app.set_size(size[0], size[1]);
            app.set_safe_area(bars);
            let picture = app.picture();
            let is_marked = |[x, y]: [f32; 2]| {
                let at = (y * 3.0) as usize * picture.width() as usize + (x * 3.0) as usize;
                picture.pixels()[at * 4] == 0
            };
            let [width, height] = size;
            [
                [width / 2.0, 30.0],
                [30.0, height / 2.0],
                [width / 2.0, height - 10.0],
            ]
            .map(is_marked)
        };
        let bars = |top, left, bottom| Insets {
            top,
            right: left,
            bottom,
            left,
        };
        assert_eq!(
            marks([390.0, 844.0], bars(59.0, 0.0, 34.0)),
            [true, false, true]
        );
        let on_its_side = marks([844.0, 390.0], bars(0.0, 59.0, 21.0));
        assert_eq!(
            on_its_side,
            [false, true, true],
            "the island is at the left"
        );
        let with_a_button = marks([320.0, 568.0], bars(20.0, 0.0, 0.0));
        assert_eq!(
            with_a_button, [false; 3],
            "a low bar has room for no island"
        );
    }

    #[test]
    #[should_panic(expected = "\"Save below\" is under the keyboard")]
    fn nobody_touches_what_is_under_the_keyboard() {
        let mut app = Headless::launch(form);
        app.tap("Title");
        app.tap("Save below");
    }

    #[test]
    fn a_window_has_no_keyboard_until_it_is_given_one() {
        let root = || {
            column()
                .fill()
                .child(text_input(signal(String::new())).height(40.0))
        };
        let mut app = Headless::new(400.0, 800.0, 1.0, root);
        app.tap_at(100.0, 20.0);
        assert!(app.is_keyboard_shown() && safe_area().bottom == 0.0);
        app.set_keyboard(250.0);
        assert_eq!(safe_area().bottom, 250.0);
        app.tap_at(100.0, 400.0);
        assert_eq!(safe_area().bottom, 0.0);
    }
}
