//! Lists whose rows are put in another order by holding and dragging them.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use aratu_reactive::{
    Ignorable, Signal, context, effect, memo, on_cleanup, provide, signal, unowned, untrack,
};
use aratu_scene::{Rect, Rgba};
use aratu_shell::{Appearance, Haptic, haptic};

use crate::animation::{repeat, spring, spring_then, stop_animation};
use crate::element::decoration::Shadow;
use crate::element::lists::overlay;
use crate::element_ref::{ElementRef, element_ref};
use crate::host::gestures::pans::{Pan, PanAxis, PanPhase};
use crate::host::nodes::NodeRef;
use crate::host::row_places::{
    Ground, finish_moving, ground_of, index_for_row, row_count, row_of, scroll_rows, top_of_row,
};
use crate::{Element, Phrase, Spring, appearance, clock, column};

const MAKE_ROOM: Spring = Spring::new(3.5, 1.0);
const LAND: Spring = Spring::new(4.0, 1.0);
const LIFTED_SCALE: f32 = 1.03;
const SHADOW_OPACITY: f32 = 0.28;
const LIGHT_IN_THE_DARK: f32 = 0.08;
const EDGE: f32 = 56.0;
const FASTEST_SCROLL: f32 = 900.0;
const LONGEST_STEP: f32 = 0.05;

type BuildRow = Rc<dyn Fn(Signal<usize>) -> Element>;

#[derive(Clone, Copy, PartialEq)]
struct Lifted {
    index: Signal<usize>,
    row: NodeRef,
    ground: Ground,
}

struct RowHandle {
    reorder: Rc<Reorder>,
    index: Signal<usize>,
}

struct Reorder {
    list: ElementRef,
    build: BuildRow,
    on_move: Box<dyn Fn(usize, usize)>,
    lifted: Signal<Option<Lifted>>,
    is_held: Signal<bool>,
    top: Signal<f32>,
    rise: Signal<f32>,
}

impl Element {
    /// Lets the rows of a `list_of`, or of a list with `keys`, be held and put in another order. As one
    /// passes another, `on_move` moves its item: `move |from, to| boats.move_item(from, to)`.
    pub fn reorderable<R: Ignorable>(self, on_move: impl Fn(usize, usize) -> R + 'static) -> Self {
        let on_move = move |from, to| {
            on_move(from, to);
        };
        self.with_rows("reorderable", |rows| {
            let list = element_ref();
            let reorder = Rc::new(Reorder {
                list,
                build: Rc::clone(&rows.build),
                on_move: Box::new(on_move),
                lifted: signal(None),
                is_held: signal(false),
                top: signal(0.0),
                rise: signal(0.0),
            });
            rows.reordered = Some(list);
            rows.build = Rc::new(move |index| Rc::clone(&reorder).row(index));
        })
    }

    fn rounded(mut self, ground: Ground) -> Self {
        self.radii = ground.radii;
        self
    }

    /// Makes an element inside of a row of a `reorderable` list take the row when it is dragged,
    /// without a hold.
    pub fn reorder_handle(self) -> Self {
        let Some(row) = context::<RowHandle>() else {
            return self;
        };
        self.on_pan(PanAxis::Vertical, move |pan| {
            row.reorder.drag(row.index, pan);
        })
    }
}

impl Reorder {
    fn row(self: Rc<Self>, index: Signal<usize>) -> Element {
        let [handled, dragged, above, below, copied, left] = [(); 6].map(|()| Rc::clone(&self));
        provide(RowHandle {
            reorder: handled,
            index,
        });
        on_cleanup(move || left.forget(index));
        let lifted = self.lifted;
        let is_lifted = memo(move || lifted.get().is_some_and(|lifted| lifted.index == index));
        (self.build)(index)
            .into_box()
            .animate_layout_or(MAKE_ROOM)
            .fade_too(move || if is_lifted.get() { 0.0 } else { 1.0 })
            .on_held_pan(move |pan| dragged.drag(index, pan))
            .accessibility_action(|| Phrase::MoveUp.text(), move || above.step(index, false))
            .accessibility_action(|| Phrase::MoveDown.text(), move || below.step(index, true))
            .child(overlay(is_lifted, move || copied.lifted_row()))
    }

    fn forget(&self, index: Signal<usize>) {
        let lifted = self.lifted.is_alive().then(|| self.lifted.get_untracked());
        if lifted.flatten().is_some_and(|lifted| lifted.index == index) {
            self.is_held.set(false);
            self.lifted.set(None);
        }
    }

    fn step(&self, index: Signal<usize>, is_down: bool) {
        let from = index.get_untracked();
        let to = if is_down {
            Some(from + 1).filter(|to| *to < row_count(self.list))
        } else {
            from.checked_sub(1)
        };
        if let Some(to) = to {
            (self.on_move)(from, to);
        }
    }

    fn lifted_row(self: &Rc<Self>) -> Element {
        let Some(lifted) = self.lifted.get_untracked() else {
            return column();
        };
        self.follow(lifted);
        let (top, rise, ground) = (self.top, self.rise, lifted.ground);
        let content = (self.build)(lifted.index).grow(1.0);
        let row = placed(Rect {
            y: 0.0,
            ..ground.row
        })
        .offset(move || [0.0, top.get()])
        .scale(move || 1.0 + (LIFTED_SCALE - 1.0) * rise.get())
        .accessibility_hidden();
        let light = (appearance() == Appearance::Dark).then(|| {
            let light = placed(ground.card).rounded(ground);
            light.background(move || Rgba::WHITE.with_opacity(LIGHT_IN_THE_DARK * rise.get()))
        });
        if ground.is_whole_row() {
            return self.raise(row, ground).child(content).children(light);
        }
        row.child(self.raise(placed(ground.card), ground))
            .child(column().relative().grow(1.0).child(content))
            .children(light.map(Element::relative))
    }

    fn raise(&self, element: Element, ground: Ground) -> Element {
        let rise = self.rise;
        let shadow = move || Shadow {
            color: Rgba::BLACK.with_opacity(SHADOW_OPACITY * rise.get().clamp(0.0, 1.0)),
            blur: 18.0,
            offset: [0.0, 6.0],
            spread: 0.0,
        };
        (element.background(ground.color).shadow(shadow)).rounded(ground)
    }

    fn follow(self: &Rc<Self>, lifted: Lifted) {
        let (reorder, ticks) = (Rc::clone(self), Ticks::new());
        effect(move || {
            let is_held = reorder.is_held.get();
            if is_held {
                reorder.top.get();
                ticks.signal.get();
            }
            untrack(|| {
                let speed = reorder.scroll_speed(lifted);
                let by = speed * ticks.seconds_since_last(speed != 0.0);
                if by != 0.0 {
                    scroll_rows(reorder.list, by);
                }
                if is_held {
                    reorder.make_room(lifted);
                }
            });
        });
        let place = Cell::new(lifted.index.get_untracked());
        effect(move || {
            let now = lifted.index.get();
            if place.replace(now) != now {
                haptic(Haptic::Selection);
            }
        });
    }

    fn drag(&self, index: Signal<usize>, pan: Pan) {
        let held = self.lifted.get_untracked();
        let held = held.filter(|_| self.is_held.get_untracked());
        let is_moved = pan.phase == PanPhase::Moved;
        let lifted = match held {
            Some(held) if held.index != index => None,
            None if is_moved => self.lift(index),
            held => held,
        };
        match lifted {
            Some(lifted) if is_moved => self.top.set(lifted.ground.row.y + pan.by[1]),
            Some(lifted) => self.land(lifted, pan.speed[1]),
            None => {}
        }
    }

    fn lift(&self, index: Signal<usize>) -> Option<Lifted> {
        let row = row_of(self.list, index)?;
        let ground = ground_of(row)?;
        let lifted = Lifted { index, row, ground };
        stop_animation(self.top);
        self.top.set(ground.row.y);
        self.is_held.set(true);
        self.lifted.set(Some(lifted));
        spring(self.rise, 1.0, LAND);
        haptic(Haptic::Medium);
        Some(lifted)
    }

    fn make_room(&self, lifted: Lifted) {
        let from = lifted.index.get_untracked();
        let to = index_for_row(self.list, from, self.top.get_untracked());
        if to != from {
            unowned(|| (self.on_move)(from, to));
        }
    }

    fn land(&self, lifted: Lifted, speed: f32) {
        self.is_held.set(false);
        let to = top_of_row(self.list, lifted.index.get_untracked());
        let to = to.unwrap_or(self.top.get_untracked());
        let shown = self.lifted;
        let on_their_way = Rc::new(Cell::new(2));
        for (signal, to, speed) in [(self.top, to, Some(speed)), (self.rise, 0.0, None)] {
            let on_their_way = Rc::clone(&on_their_way);
            spring_then(signal, to, speed, LAND, move || {
                on_their_way.set(on_their_way.get() - 1);
                if on_their_way.get() == 0 {
                    finish_moving(lifted.row);
                    shown.set(None);
                }
            });
        }
    }

    fn scroll_speed(&self, lifted: Lifted) -> f32 {
        let list = self.list.frame().filter(|_| self.is_held.get_untracked());
        let place = top_of_row(self.list, lifted.index.get_untracked());
        let Some((list, place)) = list.zip(place) else {
            return 0.0;
        };
        let (top, height) = (self.top.get_untracked(), lifted.ground.row.h);
        let past_top = list.y + EDGE - top;
        let past_bottom = top + height - (list.y + list.h - EDGE);
        let past = past_bottom.max(0.0) - past_top.max(0.0);
        let is_left_behind = if past > 0.0 {
            place + height < list.y
        } else {
            place > list.y + list.h
        };
        if is_left_behind {
            0.0
        } else {
            (past / EDGE).clamp(-1.0, 1.0) * FASTEST_SCROLL
        }
    }
}

fn placed(Rect { x, y, w, h }: Rect) -> Element {
    column().absolute().left(x).top(y).width(w).height(h)
}

struct Ticks {
    signal: Signal<f32>,
    last: Cell<Option<Instant>>,
}

impl Ticks {
    fn new() -> Self {
        Self {
            signal: signal(0.0),
            last: Cell::new(None),
        }
    }

    fn seconds_since_last(&self, goes_on: bool) -> f32 {
        let now = clock::now();
        let last = self.last.replace(goes_on.then_some(now));
        match last {
            None if goes_on => {
                repeat(self.signal, 1.0, 1.0);
            }
            Some(_) if !goes_on => {
                stop_animation(self.signal);
            }
            _ => {}
        }
        let since = last.map_or(0.0, |last| now.duration_since(last).as_secs_f32());
        since.min(LONGEST_STEP)
    }
}
