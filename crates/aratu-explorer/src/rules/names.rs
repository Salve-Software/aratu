//! Controls and images that a screen reader has no words for, or the wrong ones.

use aratu_ui::{Access, Gesture, Inspected, Phrase, Rect, Role};

use crate::finding::{Finding, Rule};
use crate::screen::{Screen, center_of, holds, quoted};

const NAMES_OF_COMPONENTS: [Phrase; 3] = [Phrase::Switch, Phrase::Slider, Phrase::Wheel];
const LEAST_IMAGE: f32 = 40.0;

pub(crate) fn judge(screen: &Screen, findings: &mut Vec<Finding>) {
    for (at, access, seen) in screen.controls() {
        findings.extend(dead_button(screen, at, access, seen));
        let label = access.label.trim();
        let state = access.state;
        let is_plain = is_of_component(label) && (state.adjustable || state.checked.is_some());
        let problem = if access.role == Role::TextField && label.is_empty() {
            "a screen reader has no name for this field".to_owned()
        } else if is_plain {
            format!("a screen reader calls this only {}", quoted(label))
        } else {
            continue;
        };
        findings.push(screen.finding(
            Rule::UnnamedControl,
            (at, seen),
            problem,
            "say what it is for with `.label(\"…\")`, or `.accessibility_label(\"…\")`",
        ));
    }
    for (at, element, seen) in screen.seen() {
        if !element.is_hidden_from_readers && screen.access(at).is_none() {
            let found = unnamed_control(screen, at, element, seen)
                .or_else(|| undescribed_image(screen, at, element, seen));
            findings.extend(found);
        }
    }
}

fn is_of_component(label: &str) -> bool {
    NAMES_OF_COMPONENTS.iter().any(|name| name.text() == label)
}

fn dead_button(screen: &Screen, at: usize, access: &Access, seen: Rect) -> Option<Finding> {
    let is_touched = |at: usize| {
        let touches = [
            Gesture::Tap,
            Gesture::DoubleTap,
            Gesture::LongPress,
            Gesture::Touch,
        ];
        let hears = &screen.elements[at].hears;
        touches.iter().any(|touch| hears.contains(touch))
    };
    let mut around = screen.outward(at).chain(screen.with_all_inside(at));
    let is_acted_on = access.state.adjustable || !access.actions.is_empty();
    let does_something = is_acted_on || around.any(is_touched);
    (access.role == Role::Button && !access.state.disabled && !does_something).then(|| {
        screen.finding(
            Rule::DeadButton,
            (at, seen),
            format!(
                "a screen reader calls {} a button, and a tap on it does nothing",
                quoted(&access.label)
            ),
            "give it an `on_tap`, or take its `accessibility_role` away",
        )
    })
}

fn is_tapped(element: &Inspected) -> bool {
    let taps = [Gesture::Tap, Gesture::DoubleTap];
    taps.iter().any(|tap| element.hears.contains(tap))
}

// What lies under all of it, such as the ground of a map, may have the name for it.
fn is_named_by_its_ground(screen: &Screen, at: usize, seen: Rect) -> bool {
    screen.with_all_inside(at).any(|inside| {
        let access = screen.access(inside);
        let is_named = access.is_some_and(|access| !access.label.trim().is_empty());
        is_named && (screen.part_seen(inside)).is_some_and(|ground| holds(ground, seen, 1.0))
    })
}

// A veil that closes what is over it takes the most of the window, and a reader has another way.
fn unnamed_control(screen: &Screen, at: usize, element: &Inspected, seen: Rect) -> Option<Finding> {
    let inside = &screen.elements[screen.with_all_inside(at)];
    let is_of_wheel = screen
        .control_around(at)
        .is_some_and(|(_, access)| access.state.adjustable);
    let is_shown = inside.iter().any(|inner| {
        let looks = &inner.looks;
        !looks.lines.is_empty() || looks.is_box || matches!(inner.kind, "image" | "canvas")
    });
    let has_another_way = screen.is_most(seen) || is_named_by_its_ground(screen, at, seen);
    (is_tapped(element) && is_shown && !has_another_way && !is_of_wheel).then(|| {
        screen.finding(
            Rule::UnnamedControl,
            (at, seen),
            "a tap does something here, and a screen reader has no name for it".into(),
            "say what it does with `.accessibility_label(\"…\")`",
        )
    })
}

fn undescribed_image(
    screen: &Screen,
    at: usize,
    element: &Inspected,
    seen: Rect,
) -> Option<Finding> {
    let is_image = matches!(element.kind, "image" | "canvas");
    let is_large = element.frame.w.min(element.frame.h) >= LEAST_IMAGE;
    let is_told = screen.outward(at).any(|around| {
        let access = screen.access(around);
        let is_named = |access: &Access| access.role != Role::Scroll && !access.label.is_empty();
        access.is_some_and(is_named) || is_tapped(&screen.elements[around])
    });
    let is_behind_text = screen.texts().any(|(_, text, _)| {
        let lines = &text.looks.lines;
        lines
            .iter()
            .any(|line| holds(seen, line.ink, 1.0) && !screen.is_covered(at, center_of(line.ink)))
    });
    (is_image && is_large && !is_told && !is_behind_text).then(|| {
        screen.finding(
            Rule::UndescribedImage,
            (at, seen),
            "a screen reader does not know what is in this image".into(),
            "tell it with `.accessibility_label(\"…\")`, or `.accessibility_hidden()` if it only \
             decorates",
        )
    })
}
