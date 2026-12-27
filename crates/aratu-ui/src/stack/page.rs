//! One screen of a stack, which moves by the position of the stack.

use aratu_reactive::{Memo, Signal, context, memo, provide};

use super::Stack;
use super::back_gesture::BackLooks;
use super::back_look::ScreenLook;
use super::screens::Place;
use super::transition::{Pace, StackTransition, Way};
use crate::back::{Visibility, WayBack};
use crate::host::environment::window_color;
use crate::{Element, HitTest, Rgba, column, row};

// How far a screen has come from ahead and gone under the next one. One that fades is there meanwhile.
#[derive(Clone, Copy)]
struct Parts {
    arrived: f32,
    covered: f32,
    opacity: f32,
}

impl Parts {
    const THERE: Self = Self {
        arrived: 1.0,
        covered: 0.0,
        opacity: 1.0,
    };
    const AWAY: Self = Self {
        arrived: 0.0,
        ..Self::THERE
    };
}

#[derive(Clone, Copy)]
struct Passage {
    place: Memo<Option<Place>>,
    position: Signal<f32>,
    depth: Signal<usize>,
    way: Option<Signal<Way>>,
    pace: Pace,
    enters_in_front: bool,
    back_looks: Option<BackLooks>,
}

impl Passage {
    #[expect(clippy::inline_always, reason = "it runs in each frame of a change")]
    #[inline(always)]
    fn way(&self) -> Way {
        self.way.map_or(Way::Dragged, Signal::get)
    }

    #[expect(clippy::inline_always, reason = "it runs in each frame of a change")]
    #[inline(always)]
    fn look(&self) -> Option<ScreenLook> {
        self.back_looks?.screen(self.place.get()?.at)
    }

    fn top(&self) -> f32 {
        (self.depth.get() - 1) as f32
    }

    fn is_covered(&self) -> bool {
        self.place.get().is_some_and(|place| place.at < self.top())
    }

    #[expect(clippy::inline_always, reason = "it runs in each frame of a change")]
    #[inline(always)]
    fn presence_of(&self, arrived: f32, covered: f32) -> f32 {
        if !self.enters_in_front || self.way() != Way::Closing {
            arrived
        } else if self.is_covered() {
            1.0
        } else {
            1.0 - covered
        }
    }

    fn presence(&self) -> f32 {
        let parts = self.parts();
        self.presence_of(parts.arrived, parts.covered)
    }

    #[expect(clippy::inline_always, reason = "it runs in each frame of a change")]
    #[inline(always)]
    fn parts(&self) -> Parts {
        let Some(place) = self.place.get() else {
            return Parts::AWAY;
        };
        if self.look().is_some() {
            return Parts::THERE;
        }
        let past = self.position.get() - place.at;
        let covered = self.pace.part_covered(self.way(), past.clamp(0.0, 1.0));
        let arrived = if place.is_over_another {
            let part = (past + 1.0).clamp(0.0, 1.0);
            self.pace.part_arrived(self.way(), part)
        } else {
            1.0
        };
        if place.fades {
            return self.fade(arrived, covered, past < 1.0);
        }
        Parts {
            arrived,
            covered,
            opacity: if covered < 1.0 { 1.0 } else { 0.0 },
        }
    }

    #[cold]
    fn fade(&self, arrived: f32, covered: f32, is_seen: bool) -> Parts {
        let opacity = if is_seen {
            self.presence_of(arrived, covered)
        } else {
            0.0
        };
        Parts {
            opacity,
            ..Parts::THERE
        }
    }
}

pub(super) fn page<T: 'static>(
    stack: Stack<T>,
    id: u32,
    content: impl FnOnce() -> Element,
) -> Element {
    let place = memo(move || stack.screens.with(|screens| screens.place(id)));
    let transition = stack.transition.get_untracked();
    let way = transition.depends_on_way().then_some(stack.way);
    let StackTransition {
        ahead,
        covered,
        shade,
        enters_in_front,
        pace,
    } = transition;
    let back_looks = stack.back_looks.if_set();
    let passage = Passage {
        place,
        position: stack.position,
        depth: stack.depth,
        way,
        pace,
        enters_in_front,
        back_looks,
    };

    provide_place(stack, place);
    let touched = move || {
        let is_open = place.get().is_some_and(|place| place.at <= passage.top());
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
        .opacity(move || passage.parts().opacity)
        .look_like([ahead, covered], move || {
            let parts = passage.parts();
            [1.0 - parts.arrived, parts.covered]
        });
    let screen = if back_looks.is_some() {
        screen.look_as(move || passage.look().unwrap_or_default())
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
    let screen = (screen.screen(move || passage.presence())).child(content);

    let shade_now = move || {
        let told = back_looks.and_then(|looks| looks.black_behind(place.get()?.at));
        told.unwrap_or_else(|| match passage.presence() {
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
