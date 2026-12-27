//! Choices: a checkbox, a group of radio buttons and a segmented control.

use aratu_ui::{
    Appearance, Element, Haptic, Insets, IntoProp, Rgba, Role, Shadow, Signal, Spring, Weight,
    appearance, column, effect, haptic, icon, one_of, row, signal, spring, text, text_scale,
    untrack,
};

use crate::disabled::{Condition, Disabled};
use crate::icons;
use crate::text::{body, capped_size};
use crate::theme;

const MARK_SIZE: f32 = 24.0;
const ROW_HEIGHT: f32 = 44.0;
const MOST_GROWTH: f32 = 1.3;
const MOTION: Spring = Spring::new(5.0, 0.8);
const SLIDE_MOTION: Spring = Spring::new(4.0, 1.0);

/// A checkbox that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Checkbox {
    is_checked: Signal<bool>,
    label: String,
    disabled: Option<Condition>,
}

/// A checkbox, with a label that can be tapped too.
pub fn checkbox(label: impl Into<String>, is_checked: Signal<bool>) -> Checkbox {
    Checkbox {
        is_checked,
        label: label.into(),
        disabled: None,
    }
}

impl Checkbox {
    /// Stays as it is while `disabled` is true.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.disabled = Some(disabled.into_reader());
        self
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

// Of an outline over a fill, for both together to have the opacity that is asked for.
fn opacity_over(fill: f32, both: f32) -> f32 {
    if fill < 1.0 {
        ((both - fill) / (1.0 - fill)).max(0.0)
    } else {
        1.0
    }
}

fn choice_row(
    disabled: &Disabled,
    label: String,
    mark: Element,
    mut choose: impl FnMut() + 'static,
) -> Element {
    let name = body(label.clone()).flex(1.0);
    let whole = row()
        .min_height(ROW_HEIGHT)
        .shrink(0.0)
        .center()
        .gap(12.0)
        .on_tap_at(disabled.guard(move |_| choose()))
        .accessibility_label(label)
        .child(mark)
        .child(disabled.mute(name, theme::text, theme::muted_text));
    disabled.tell(whole)
}

impl From<Checkbox> for Element {
    #[track_caller]
    fn from(checkbox: Checkbox) -> Self {
        let is_checked = checkbox.is_checked;
        let disabled = Disabled::when(checkbox.disabled);
        let [outline, filled] = [(); 2].map(|()| disabled.clone());
        let shown = animated(move || is_checked.get(), MOTION);
        let mark = row()
            .size(MARK_SIZE, MARK_SIZE)
            .shrink(0.0)
            .center()
            .radius(7.0)
            .border(1.5, move || {
                let (colors, shown, both) = (theme::colors(), shown.get(), outline.opacity());
                let color = colors.muted_text.mix(colors.accent, shown);
                color.with_opacity(opacity_over(shown * both, both))
            })
            .background(move || theme::accent().with_opacity(shown.get() * filled.opacity()))
            .child(
                icon(icons::CHECK)
                    .font_size(18.0)
                    .color(theme::on_accent)
                    .scale(move || shown.get().max(0.01) / text_scale())
                    .opacity(move || shown.get().clamp(0.0, 1.0)),
            );
        let toggle = move || is_checked.update(|is_checked| *is_checked = !*is_checked);
        choice_row(&disabled, checkbox.label, mark, toggle).accessibility_checked(is_checked)
    }
}

/// Radio buttons that are being described. They become an element when they are given to a parent.
#[must_use]
pub struct RadioGroup {
    selected: Signal<usize>,
    labels: Vec<String>,
    disabled: Option<Condition>,
}

/// One choice among several, one below the other. `selected` is the index of the label.
pub fn radio_group<L: Into<String>>(
    selected: Signal<usize>,
    labels: impl IntoIterator<Item = L>,
) -> RadioGroup {
    RadioGroup {
        selected,
        labels: labels.into_iter().map(Into::into).collect(),
        disabled: None,
    }
}

impl RadioGroup {
    /// Keeps the choice as it is while `disabled` is true.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.disabled = Some(disabled.into_reader());
        self
    }
}

impl From<RadioGroup> for Element {
    #[track_caller]
    fn from(group: RadioGroup) -> Self {
        let disabled = Disabled::when(group.disabled);
        let options = group.labels.into_iter().enumerate();
        let options = options.map(|(index, label)| radio(&disabled, group.selected, index, label));
        column().children(options)
    }
}

fn radio(disabled: &Disabled, selected: Signal<usize>, index: usize, label: String) -> Element {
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
    let mark = disabled.fade(mark);
    choice_row(disabled, label, mark, move || selected.set(index))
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
    disabled: Option<Condition>,
}

/// One choice among a few, side by side. `selected` is the index of the label.
pub fn segmented<L: Into<String>>(
    selected: Signal<usize>,
    labels: impl IntoIterator<Item = L>,
) -> Segmented {
    Segmented {
        selected,
        labels: labels.into_iter().map(Into::into).collect(),
        disabled: None,
    }
}

impl Segmented {
    /// Keeps the choice as it is while `disabled` is true.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.disabled = Some(disabled.into_reader());
        self
    }
}

impl From<Segmented> for Element {
    #[track_caller]
    fn from(control: Segmented) -> Self {
        let Segmented {
            selected, labels, ..
        } = control;
        let disabled = Disabled::when(control.disabled);
        let share = 1.0 / labels.len().max(1) as f32;
        let last = labels.len().saturating_sub(1);
        let position = signal(selected.get_untracked().min(last) as f32);
        effect(move || {
            spring(position, selected.get().min(last) as f32, SLIDE_MOTION);
        });
        let inside = move |letters: f32| {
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
            let thumb =
                (!labels.is_empty()).then(|| disabled.fade(theme::outlined_for_contrast(thumb)));
            let segments = labels.iter().enumerate().map(|(index, label)| {
                segment(&disabled, selected, index, label, letters)
                    .absolute()
                    .top(0.0)
                    .bottom(0.0)
                    .left(0.0)
                    .width_fraction(share)
                    .slide([index as f32, 0.0])
            });
            row().children(thumb).children(segments)
        };
        let inside = one_of(|| capped_size(14.0, MOST_GROWTH), inside).flex(1.0);
        let ground = row().radius(theme::radius()).background(theme::field);
        theme::outlined_for_contrast(ground)
            .height(40.0)
            .shrink(0.0)
            .padding(3.0)
            .child(inside)
    }
}

fn segment(
    disabled: &Disabled,
    selected: Signal<usize>,
    index: usize,
    label: &str,
    letters: f32,
) -> Element {
    let name = text(label)
        .font_size(letters)
        .weight(Weight::SEMIBOLD)
        .color(theme::text)
        .max_lines(1)
        .min_width(0.0);
    let choose = move |_| {
        if selected.get_untracked() != index {
            haptic(Haptic::Selection);
            selected.set(index);
        }
    };
    let muted = move || {
        let part = if selected.get() == index { 0.6 } else { 1.0 };
        theme::text().mix(theme::muted_text(), part)
    };
    let whole = row()
        .center()
        .padding_edges(Insets::horizontal(2.0))
        .on_tap_at(disabled.guard(choose))
        .accessibility_role(Role::Button)
        .accessibility_label(label)
        .accessibility_selected(move || selected.get() == index)
        .child(disabled.mute(name, theme::text, muted));
    disabled.tell(whole)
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
