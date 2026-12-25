//! One screen of a stack, which moves by the position of the stack.

use aratu_reactive::{context, memo, provide};

use super::Stack;
use super::transition::{StackTransition, Way};
use crate::back::Visibility;
use crate::{Element, Rgba, column, row};

pub(super) fn page<T: 'static>(
    stack: Stack<T>,
    id: u32,
    content: impl FnOnce() -> Element,
) -> Element {
    let place = memo(move || stack.screens.with(|screens| screens.place(id)));
    let transition = stack.transition.get_untracked();
    let depends_on_way = transition.depends_on_way();
    let StackTransition {
        ahead,
        covered,
        shade,
        enters_in_front,
        pace,
    } = transition;
    let way = move || {
        if depends_on_way {
            stack.way.get()
        } else {
            Way::Dragged
        }
    };
    let parts = move || {
        let Some(place) = place.get() else {
            return [0.0, 0.0];
        };
        let past = stack.position.get() - place.at;
        let covered = pace.part_covered(way(), past.clamp(0.0, 1.0));
        if place.is_over_another {
            let arrived = pace.part_arrived(way(), (past + 1.0).clamp(0.0, 1.0));
            [arrived, covered]
        } else {
            [1.0, covered]
        }
    };
    let presence = move || {
        let [arrived, covered] = parts();
        if enters_in_front && way() == Way::Closing {
            1.0 - covered
        } else {
            arrived
        }
    };

    let around = context::<Visibility>();
    provide(Visibility(Box::new(move || {
        let top = (stack.depth.get() - 1) as f32;
        let on_top = place.get().is_some_and(|place| place.at == top);
        on_top && around.as_ref().is_none_or(|around| (around.0)())
    })));

    let screen = column()
        .absolute()
        .inset(0.0)
        .opacity(move || if parts()[1] < 1.0 { 1.0 } else { 0.0 })
        .look_like([ahead, covered], move || {
            let [arrived, covered] = parts();
            [1.0 - arrived, covered]
        })
        .screen(presence)
        .child(content());
    let page = column().absolute().inset(0.0);
    let page = if id == 0 && !enters_in_front {
        page
    } else {
        page.child(ground(shade, presence))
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
