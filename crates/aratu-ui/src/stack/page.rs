//! One screen of a stack, which moves by the position of the stack.

use aratu_reactive::{Memo, context, memo, provide};

use super::Stack;
use super::screens::Place;
use super::transition::{StackTransition, Way};
use crate::back::{Visibility, WayBack};
use crate::host::environment::window_color;
use crate::{Element, HitTest, Rgba, column, row};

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
    let back_looks = stack.back_looks.if_set();
    let look = move || back_looks?.screen(place.get()?.at);
    let parts = move || {
        let Some(place) = place.get() else {
            return [0.0, 0.0];
        };
        if look().is_some() {
            return [1.0, 0.0];
        }
        let past = stack.position.get() - place.at;
        let covered = pace.part_covered(way(), past.clamp(0.0, 1.0));
        if place.is_over_another {
            let arrived = pace.part_arrived(way(), (past + 1.0).clamp(0.0, 1.0));
            [arrived, covered]
        } else {
            [1.0, covered]
        }
    };
    let top = move || (stack.depth.get() - 1) as f32;
    let is_covered = move || place.get().is_some_and(|place| place.at < top());
    let presence = move || {
        if !enters_in_front || way() != Way::Closing {
            parts()[0]
        } else if is_covered() {
            1.0
        } else {
            1.0 - parts()[1]
        }
    };

    provide_place(stack, place);
    let touched = move || {
        let is_open = place.get().is_some_and(|place| place.at <= top());
        if is_open {
            HitTest::Boxes
        } else {
            HitTest::Nothing
        }
    };
    let screen = column()
        .absolute()
        .inset(0.0)
        .hit_test(touched)
        .opacity(move || if parts()[1] < 1.0 { 1.0 } else { 0.0 })
        .look_like([ahead, covered], move || {
            let [arrived, covered] = parts();
            [1.0 - arrived, covered]
        });
    let screen = if back_looks.is_some() {
        screen.look_as(move || look().unwrap_or_default())
    } else {
        screen
    };
    let content = content().filling_screen();
    let can_cover = id != 0 || enters_in_front || back_looks.is_some();
    let screen = if can_cover && content.background.is_none() {
        screen.background(window_color)
    } else {
        screen
    };
    let screen = screen.screen(presence).child(content);

    let shade_now = move || {
        let told = place
            .get()
            .and_then(|place| back_looks?.black_behind(place.at));
        told.unwrap_or_else(|| match presence() {
            presence if presence < 1.0 => shade * presence,
            _ => 0.0,
        })
    };
    let has_shade = shade != 0.0 || back_looks.is_some();
    let page = column().absolute().inset(0.0);
    let page = if can_cover {
        page.child(ground(has_shade.then_some(shade_now)))
    } else {
        page
    };
    page.child(screen)
}

fn provide_place<T: 'static>(stack: Stack<T>, place: Memo<Option<Place>>) {
    let around = context::<Visibility>();
    provide(Visibility(Box::new(move || {
        let top = (stack.depth.get() - 1) as f32;
        let on_top = place.get().is_some_and(|place| place.at == top);
        on_top && around.as_ref().is_none_or(|around| (around.0)())
    })));

    let around = context::<WayBack>();
    provide(WayBack(Box::new(move || {
        let is_over_another = place.get().is_none_or(|place| place.is_over_another);
        is_over_another || around.as_ref().is_some_and(|around| (around.0)())
    })));
}

// It keeps touches from the screen below, which may still be seen.
fn ground(shade: Option<impl Fn() -> f32 + 'static>) -> Element {
    let ground = row().absolute().inset(0.0);
    match shade {
        Some(shade) => ground.background(Rgba::BLACK).opacity(shade),
        None => ground.background(Rgba::TRANSPARENT),
    }
}
