//! What a day of a calendar shows beside its number, as the app tells it.

use std::f32::consts::{FRAC_PI_2, TAU};

use aratu_ui::canvas::{Canvas, Path, Stroke, TextStyle};
use aratu_ui::{Rgba, TextAlign, Words, percent};

use super::day::{MIDDLE, PALE};
use crate::theme;

const RADIUS: f32 = 18.0;
const RING: f32 = 3.0;
const GAP: f32 = 1.5;
const TRACK: f32 = 0.2;
const UNDER: f32 = 43.0;
const DOT: f32 = 2.5;
const FROM_DOT_TO_DOT: f32 = 8.0;
const MOST_DOTS: usize = 3;
const WORDS: f32 = 10.0;
const BESIDE_WORDS: f32 = 2.0;

/// What a day of a calendar shows beside its number. Its color is the accent of the theme, if it is given no other.
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct DayLook {
    mark: Mark,
    color: Option<Rgba>,
    dots: Vec<Rgba>,
    words: Option<String>,
    label: Option<String>,
    pub(super) band: Option<Rgba>,
    pub(super) is_disabled: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Mark {
    #[default]
    None,
    Filled,
    Ring(f32),
}

impl DayLook {
    /// A day with its number alone.
    pub fn plain() -> Self {
        Self::default()
    }

    /// A day on a disc. Its number is in a color that can be read on it.
    pub fn filled() -> Self {
        Self {
            mark: Mark::Filled,
            ..Self::default()
        }
    }

    /// A day in a ring of which a part is drawn, from 0 to 1, as for how much was done on it.
    pub fn ring(part: f32) -> Self {
        let part = if part.is_nan() { 0.0 } else { part };
        Self {
            mark: Mark::Ring(part.clamp(0.0, 1.0)),
            ..Self::default()
        }
    }

    /// Sets the color of the disc or the ring, and of the text on a day with neither.
    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }

    /// Puts a band behind the day. It is one with that of the day before and the day after if they have the same
    /// color, as for a stay.
    pub fn band(mut self, color: Rgba) -> Self {
        self.band = Some(color);
        self
    }

    /// Adds a dot under the number, as for an event. Three are shown at most.
    pub fn dot(mut self, color: Rgba) -> Self {
        self.dots.push(color);
        self
    }

    /// Writes something short under the number, such as a price, in place of the dots.
    pub fn text(mut self, words: impl Words) -> Self {
        self.words = words.into_words_if_any();
        self
    }

    /// Shows the day as one that is not to be had, such as one that is booked. It cannot be chosen.
    pub fn disabled(mut self) -> Self {
        self.is_disabled = true;
        self
    }

    /// Sets what a screen reader says after the date, which a test finds as the `value` of the day: "2 of 3 done".
    /// Without it that is the part of the ring and the text.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub(super) fn said(&self) -> String {
        if let Some(label) = &self.label {
            return label.clone();
        }
        let part = match self.mark {
            Mark::Ring(part) => Some(percent(part)),
            Mark::None | Mark::Filled => None,
        };
        let said: Vec<String> = part.into_iter().chain(self.words.clone()).collect();
        said.join(", ")
    }

    fn own_color(&self) -> Rgba {
        self.color.unwrap_or_else(theme::accent)
    }

    // The color under the number, if it is not that of the calendar.
    pub(super) fn ground(&self, is_chosen: bool) -> Option<Rgba> {
        let ground = match self.mark {
            Mark::Filled => self.own_color(),
            Mark::None | Mark::Ring(_) if is_chosen => theme::accent(),
            Mark::None | Mark::Ring(_) => return self.band,
        };
        Some(if self.is_disabled {
            faded(ground, theme::shown().seen_though_pale(PALE))
        } else {
            ground
        })
    }

    pub(super) fn paint(&self, canvas: &mut Canvas, is_chosen: bool) {
        let opacity = if self.is_disabled {
            theme::shown().seen_though_pale(PALE)
        } else {
            1.0
        };
        canvas.fade(opacity, |canvas| {
            self.paint_mark(canvas, is_chosen);
            match &self.words {
                Some(words) => self.write(canvas, words),
                None => self.paint_dots(canvas),
            }
        });
    }

    fn paint_mark(&self, canvas: &mut Canvas, is_chosen: bool) {
        let middle = canvas.size()[0] / 2.0;
        let (radius, color) = (radius_in(2.0 * middle), self.own_color());
        let disc = |radius| Path::circle([middle, MIDDLE], radius);
        match self.mark {
            Mark::Filled if is_chosen => {
                canvas.stroke(&disc(radius - 1.0), Stroke::new(2.0), theme::text());
                canvas.fill(&disc(radius - 2.0 - GAP), color);
            }
            Mark::Filled => canvas.fill(&disc(radius), color),
            Mark::Ring(part) => {
                let (along, line) = (radius - RING / 2.0, Stroke::new(RING).rounded());
                canvas.stroke(&disc(along), line.clone(), faded(color, TRACK));
                if part > 0.0 {
                    let done = Path::arc([middle, MIDDLE], along, -FRAC_PI_2, TAU * part);
                    canvas.stroke(&done, line, color);
                }
                if is_chosen {
                    canvas.fill(&disc(radius - RING - GAP), theme::accent());
                }
            }
            Mark::None if is_chosen => canvas.fill(&disc(radius), theme::accent()),
            Mark::None => {}
        }
    }

    fn write(&self, canvas: &mut Canvas, words: &str) {
        let color = match self.mark {
            Mark::None => self.color.unwrap_or_else(theme::muted_text),
            Mark::Filled | Mark::Ring(_) => theme::muted_text(),
        };
        let [room, _] = canvas.size();
        let [width, _] = canvas.measure_text(words, style(WORDS));
        let fits = (room - 2.0 * BESIDE_WORDS) / width.max(1.0);
        let style = style(WORDS * fits.min(1.0));
        canvas.text(words, [room / 2.0, UNDER], style, color);
    }

    fn paint_dots(&self, canvas: &mut Canvas) {
        let count = self.dots.len().min(MOST_DOTS);
        let width = count.saturating_sub(1) as f32 * FROM_DOT_TO_DOT;
        let first = (canvas.size()[0] - width) / 2.0;
        for (at, color) in self.dots.iter().take(count).enumerate() {
            let center = [first + at as f32 * FROM_DOT_TO_DOT, UNDER];
            canvas.fill(&Path::circle(center, DOT), *color);
        }
    }
}

pub(super) fn radius_in(width: f32) -> f32 {
    RADIUS.min(width / 2.0 - 1.0).max(0.0)
}

fn faded(color: Rgba, by: f32) -> Rgba {
    color.with_opacity(f32::from(color.0[3]) / 255.0 * by)
}

fn style(size: f32) -> TextStyle {
    TextStyle::new(size)
        .max_text_scale(1.2)
        .text_align(TextAlign::Center)
        .text_align_vertical(TextAlign::Center)
}
