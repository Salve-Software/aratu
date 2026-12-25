//! One screen of a stack, which moves by the position of the stack.

use aratu_reactive::{context, memo, provide};

use super::Stack;
use super::transition::Way;
use crate::back::Visibility;
use crate::{Element, Rgba, column, row};

pub(super) fn page<T: 'static>(
    stack: Stack<T>,
    id: u32,
    content: impl FnOnce() -> Element,
) -> Element {
    let place = memo(move || {
        stack.screens.with(|screens| {
            let mut entries = screens.entries.iter();
            entries.position(|entry| entry.id == id)
        })
    });
    let transition = stack.transition.get_untracked();
    let way = move || {
        if transition.depends_on_way() {
            stack.way.get()
        } else {
            Way::Dragged
        }
    };
    let at = move || place.get().unwrap_or(usize::MAX);
    let part = move |from: f32| (stack.position.get() - from).clamp(0.0, 1.0);
    let arrived = move || match at() {
        0 => 1.0,
        at => transition.part_arrived(way(), part(at as f32 - 1.0)),
    };
    let covered = move || transition.part_covered(way(), part(at() as f32));
    let presence = move || {
        if transition.enters_in_front && way() == Way::Closing {
            1.0 - covered()
        } else {
            arrived()
        }
    };

    let around = context::<Visibility>();
    provide(Visibility(Box::new(move || {
        let on_top = place.get() == Some(stack.depth.get() - 1);
        on_top && around.as_ref().is_none_or(|around| (around.0)())
    })));

    let screen = column()
        .absolute()
        .inset(0.0)
        .look_away(transition.ahead, move || 1.0 - arrived())
        .look_away(transition.covered, covered)
        .fade_too(move || if covered() < 1.0 { 1.0 } else { 0.0 })
        .screen(presence)
        .child(content());
    let page = column().absolute().inset(0.0);
    let page = if id == 0 && !transition.enters_in_front {
        page
    } else {
        page.child(ground(transition.shade, presence))
    };
    page.child(screen)
}

// It keeps touches from the screen below, which may still be seen.
fn ground(shade: f32, presence: impl Fn() -> f32 + 'static) -> Element {
    let ground = row().absolute().inset(0.0);
    if shade == 0.0 {
        return ground.background(Rgba::TRANSPARENT);
    }
    let shade = move || match presence() {
        presence if presence < 1.0 => shade * presence,
        _ => 0.0,
    };
    ground.background(Rgba::BLACK).opacity(shade)
}
