//! Choices: a checkbox, a group of radio buttons and a segmented control.

use aratu_ui::{
    Appearance, Element, Haptic, Icon, Insets, Rgba, Role, Shadow, Signal, Spring, Weight,
    appearance, column, effect, haptic, icon, row, signal, spring, text, text_scale, untrack,
};

use crate::text::body;
use crate::theme;

const CHECK: Icon = Icon::new(include_str!("../icons/check.svg"));
const MARK_SIZE: f32 = 24.0;
const ROW_HEIGHT: f32 = 44.0;
const MOTION: Spring = Spring::new(5.0, 0.8);
const SLIDE_MOTION: Spring = Spring::new(4.0, 1.0);

/// A checkbox that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Checkbox {
    is_checked: Signal<bool>,
    label: String,
}

/// A checkbox, with a label that can be tapped too.
pub fn checkbox(label: impl Into<String>, is_checked: Signal<bool>) -> Checkbox {
    Checkbox {
        is_checked,
        label: label.into(),
    }
}

fn animated(is_on: impl Fn() -> bool + 'static, motion: Spring) -> Signal<f32> {
    let target = move || if is_on() { 1.0 } else { 0.0 };
    let position = signal(untrack(&target));
    effect(move || {
        spring(position, target(), motion);
    });
    position
}

fn choice_row(label: String, mark: Element, choose: impl FnMut() + 'static) -> Element {
    row()
        .min_height(ROW_HEIGHT)
        .shrink(0.0)
        .center()
        .gap(12.0)
        .on_tap(choose)
        .accessibility_label(label.clone())
        .child(mark)
        .child(body(label).flex(1.0))
}

impl From<Checkbox> for Element {
    #[track_caller]
    fn from(checkbox: Checkbox) -> Self {
        let is_checked = checkbox.is_checked;
        let shown = animated(move || is_checked.get(), MOTION);
        let mark = row()
            .size(MARK_SIZE, MARK_SIZE)
            .shrink(0.0)
            .center()
            .radius(7.0)
            .border(1.5, move || {
                let colors = theme::colors();
                colors.muted_text.mix(colors.accent, shown.get())
            })
            .background(move || theme::accent().with_opacity(shown.get()))
            .child(
                icon(CHECK)
                    .font_size(18.0)
                    .color(theme::on_accent)
                    .scale(move || shown.get().max(0.01) / text_scale())
                    .opacity(move || shown.get().clamp(0.0, 1.0)),
            );
        let toggle = move || is_checked.update(|is_checked| *is_checked = !*is_checked);
        choice_row(checkbox.label, mark, toggle).accessibility_checked(is_checked)
    }
}

/// Radio buttons that are being described. They become an element when they are given to a parent.
#[must_use]
pub struct RadioGroup {
    selected: Signal<usize>,
    labels: Vec<String>,
}

/// One choice among several, one below the other. `selected` is the index of the label.
pub fn radio_group<L: Into<String>>(
    selected: Signal<usize>,
    labels: impl IntoIterator<Item = L>,
) -> RadioGroup {
    RadioGroup {
        selected,
        labels: labels.into_iter().map(Into::into).collect(),
    }
}

impl From<RadioGroup> for Element {
    #[track_caller]
    fn from(group: RadioGroup) -> Self {
        let options = group.labels.into_iter().enumerate();
        let options = options.map(|(index, label)| radio(group.selected, index, label));
        column().children(options)
    }
}

fn radio(selected: Signal<usize>, index: usize, label: String) -> Element {
    let shown = animated(move || selected.get() == index, MOTION);
    let dot = row()
        .size(12.0, 12.0)
        .radius(6.0)
        .background(theme::accent)
        .scale(move || shown.get().max(0.01))
        .opacity(move || shown.get().clamp(0.0, 1.0));
    let mark = row()
        .size(MARK_SIZE, MARK_SIZE)
        .shrink(0.0)
        .center()
        .radius(MARK_SIZE / 2.0)
        .border(1.5, move || {
            let colors = theme::colors();
            colors.muted_text.mix(colors.accent, shown.get())
        })
        .child(dot);
    choice_row(label, mark, move || selected.set(index))
        .accessibility_selected(move || selected.get() == index)
}

fn thumb_color() -> Rgba {
    let colors = theme::colors();
    match appearance() {
        Appearance::Light => colors.surface,
        Appearance::Dark => colors.field.mix(colors.text, 0.2),
    }
}

/// Segments that are being described. They become an element when they are given to a parent.
#[must_use]
pub struct Segmented {
    selected: Signal<usize>,
    labels: Vec<String>,
}

/// One choice among a few, side by side. `selected` is the index of the label.
pub fn segmented<L: Into<String>>(
    selected: Signal<usize>,
    labels: impl IntoIterator<Item = L>,
) -> Segmented {
    Segmented {
        selected,
        labels: labels.into_iter().map(Into::into).collect(),
    }
}

impl From<Segmented> for Element {
    #[track_caller]
    fn from(control: Segmented) -> Self {
        let Segmented { selected, labels } = control;
        let share = 1.0 / labels.len().max(1) as f32;
        let last = labels.len().saturating_sub(1);
        let position = signal(selected.get_untracked().min(last) as f32);
        effect(move || {
            spring(position, selected.get().min(last) as f32, SLIDE_MOTION);
        });
        let thumb = row()
            .absolute()
            .top(0.0)
            .bottom(0.0)
            .left(0.0)
            .width_fraction(share)
            .radius(theme::radius() - 3.0)
            .background(thumb_color)
            .shadow(Shadow {
                color: Rgba::new(0, 0, 0, 40),
                blur: 4.0,
                offset: [0.0, 1.0],
                spread: 0.0,
            })
            .slide(move || [position.get(), 0.0]);
        let thumb = (!labels.is_empty()).then_some(thumb);
        let segments = labels.into_iter().enumerate();
        let segments = segments.map(|(index, label)| {
            segment(selected, index, label)
                .absolute()
                .top(0.0)
                .bottom(0.0)
                .left(0.0)
                .width_fraction(share)
                .slide([index as f32, 0.0])
        });
        let inside = row().flex(1.0).children(thumb).children(segments);
        row()
            .height(40.0)
            .shrink(0.0)
            .padding(3.0)
            .radius(theme::radius())
            .background(theme::field)
            .child(inside)
    }
}

fn segment(selected: Signal<usize>, index: usize, label: String) -> Element {
    let name = text(label.clone())
        .font_size(14.0)
        .weight(Weight::SEMIBOLD)
        .color(theme::text)
        .max_lines(1)
        .min_width(0.0);
    let choose = move || {
        if selected.get_untracked() != index {
            haptic(Haptic::Selection);
            selected.set(index);
        }
    };
    row()
        .center()
        .padding_edges(Insets::horizontal(2.0))
        .on_tap(choose)
        .accessibility_role(Role::Button)
        .accessibility_label(label)
        .accessibility_selected(move || selected.get() == index)
        .child(name)
}

#[cfg(test)]
mod tests {
    use aratu_ui::Headless;

    use super::*;

    #[test]
    fn a_checkbox_changes_when_its_label_is_tapped() {
        let is_checked = signal(false);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            column().fill().child(checkbox("Remember me", is_checked))
        });
        app.tap("Remember me");
        app.settle();
        assert!(is_checked.get());
        let found = app.find("Remember me").expect("a checkbox");
        assert_eq!(found.state.checked, Some(true));
    }

    #[test]
    fn one_option_is_selected_at_a_time() {
        let (size, day) = (signal(0), signal(1));
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            column()
                .fill()
                .child(radio_group(size, ["Small", "Large"]))
                .child(segmented(day, ["Day", "Week", "Month"]))
        });
        app.tap("Large");
        app.tap("Month");
        app.settle();
        assert_eq!((size.get(), day.get()), (1, 2));
        let selected: Vec<_> = app
            .elements()
            .into_iter()
            .filter(|it| it.state.selected)
            .collect();
        let labels: Vec<_> = selected.iter().map(|element| &*element.label).collect();
        assert_eq!(labels, ["Large", "Month"]);
    }

    #[test]
    fn segments_share_the_width() {
        let day = signal(0);
        let app = Headless::new(306.0, 800.0, 1.0, move || {
            column()
                .fill()
                .child(segmented(day, ["Day", "Week", "Month"]))
        });
        for (index, label) in ["Day", "Week", "Month"].iter().enumerate() {
            let [x, _, width, _] = app.find(label).expect("a segment").frame;
            assert!(
                (x - 3.0 - 100.0 * index as f32).abs() < 1.0,
                "{label} at {x}"
            );
            assert!((width - 100.0).abs() < 1.0);
        }
    }
}
