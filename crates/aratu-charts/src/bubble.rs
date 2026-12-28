//! The bubble with the values of what is read, which is never under the finger.

use aratu_components::theme;
use aratu_ui::{
    Align, Element, Rgba, Shadow, Weight, column, is_right_to_left, row, signal, text, untrack,
};

use crate::reading::{Mark, Reading};
use crate::said;

const FINGER: f32 = 24.0;
const BESIDE: f32 = 12.0;

pub(crate) fn bubble(reading: &Reading) -> Element {
    let size = signal([0.0; 2]);
    let (mark, finger, whole) = (reading.mark, reading.finger, reading.clone());
    let place = move || {
        let row = whole.row.get();
        row.map(|row| whole.with_plan(|plan| said::place(&plan.data, row)))
            .unwrap_or_default()
    };
    let values = (0..reading.look.series.len()).map(|series| value(reading, series));
    let content = column()
        .gap(2.0)
        .child(text(place).font_size(12.0).color(theme::muted_text))
        .children(values);
    let content = if untrack(is_right_to_left) {
        content.right_to_left()
    } else {
        content
    };
    let offset = move || {
        let mark = mark.get();
        mark.map_or([0.0; 2], |mark| {
            mark.place_beside_it(size.get(), finger.get())
        })
    };
    column()
        .absolute()
        .left(0.0)
        .top(0.0)
        .measure(size)
        .padding_horizontal(10.0)
        .padding_vertical(7.0)
        .radius(10.0)
        .background(theme::surface)
        .border(1.0, theme::border)
        .shadow(Shadow {
            color: Rgba::new(0, 0, 0, 40),
            blur: 12.0,
            offset: [0.0, 4.0],
            spread: 0.0,
        })
        .offset(offset)
        .child(content)
}

fn value(reading: &Reading, series: usize) -> Element {
    let own = reading.clone();
    let value = move || {
        let row = own.row.get()?;
        own.with_plan(|plan| said::value(&own.look, &plan.data, series, row))
    };
    let is_missing = {
        let value = value.clone();
        move || value().is_none()
    };
    let look = &reading.look;
    let value = text(value)
        .font_size(15.0)
        .weight(Weight::SEMIBOLD)
        .tabular_figures()
        .color(theme::text);
    let line = row().align(Align::Center).gap(6.0).hidden(is_missing);
    if look.series.len() == 1 {
        return line.child(value);
    }
    let name = text(look.series[series].name.clone())
        .font_size(12.0)
        .color(theme::muted_text)
        .max_lines(1);
    let look = look.clone();
    let square = row()
        .size(8.0, 8.0)
        .shrink(0.0)
        .radius(2.0)
        .background(move || look.color(series));
    line.child(square).child(value).child(name)
}

impl Mark {
    fn place_beside_it(&self, size: [f32; 2], finger: Option<[f32; 2]>) -> [f32; 2] {
        let [width, height] = size;
        let (top, bottom) = (self.plot.y, self.plot.y + self.plot.h);
        let is_free = |place: &[f32; 2]| {
            let is_inside = place[0] >= 0.0 && place[0] + width <= self.whole_width;
            is_inside && finger.is_none_or(|finger| is_far(finger, *place, size))
        };
        let before = self.x - self.half_of_a_bar - BESIDE - width;
        let after = self.x + self.half_of_a_bar + BESIDE;
        let mut sides = [after, before];
        if self.x > self.whole_width / 2.0 {
            sides.reverse();
        }
        let left = (self.x - width / 2.0)
            .min(self.whole_width - width)
            .max(0.0);
        let tops = || self.tops.iter().flatten().copied();
        let over = tops().fold(bottom, f32::min) - BESIDE - height >= top;
        let under = tops().fold(top, f32::max) + BESIDE;
        let beside = sides.map(|left| [left, top]).into_iter();
        let mut places = beside
            .chain(over.then_some([left, top]))
            .chain((under + height <= bottom).then_some([left, under]));
        places
            .find(is_free)
            .unwrap_or([left, top - BESIDE - height])
    }
}

fn is_far(finger: [f32; 2], place: [f32; 2], size: [f32; 2]) -> bool {
    (0..2).any(|side| {
        let before = place[side] - finger[side];
        before.max(finger[side] - place[side] - size[side]) >= FINGER
    })
}

#[cfg(test)]
mod tests {
    use aratu_ui::Rect;

    use super::*;

    fn mark(x: f32) -> Mark {
        Mark {
            row: 0,
            x,
            half_of_a_bar: 0.0,
            tops: vec![None, Some(60.0)],
            plot: Rect::new(0.0, 10.0, 300.0, 170.0),
            whole_width: 300.0,
        }
    }

    #[test]
    fn a_bubble_is_beside_what_is_read() {
        assert_eq!(mark(50.0).place_beside_it([80.0, 40.0], None), [62.0, 10.0]);
        assert_eq!(
            mark(250.0).place_beside_it([80.0, 40.0], None),
            [158.0, 10.0]
        );
        let of_a_bar = Mark {
            half_of_a_bar: 20.0,
            ..mark(50.0)
        };
        assert_eq!(of_a_bar.place_beside_it([80.0, 40.0], None), [82.0, 10.0]);
    }

    #[test]
    fn a_wide_one_is_under_a_high_mark() {
        assert_eq!(
            mark(150.0).place_beside_it([200.0, 60.0], None),
            [50.0, 72.0]
        );
        let low = Mark {
            tops: vec![Some(150.0)],
            ..mark(150.0)
        };
        assert_eq!(low.place_beside_it([200.0, 60.0], None), [50.0, 10.0]);
    }

    #[test]
    fn a_bubble_is_never_under_the_finger() {
        for x in (0..=300).step_by(10) {
            for y in (0..=180).step_by(10) {
                let finger = [x as f32, y as f32];
                for across in [-15.0, 0.0, 15.0] {
                    let mark = mark((finger[0] + across).clamp(0.0, 300.0));
                    for size in [[80.0, 40.0], [200.0, 70.0]] {
                        let place = mark.place_beside_it(size, Some(finger));
                        assert!(is_far(finger, place, size), "{finger:?} is on {place:?}");
                        assert!(place[0] >= 0.0 && place[0] + size[0] <= 300.0);
                    }
                }
            }
        }
    }
}
