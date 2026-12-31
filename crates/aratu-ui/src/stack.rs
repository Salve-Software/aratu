//! Navigation between screens.

mod back_gesture;
pub(crate) mod back_look;
mod page;
mod screens;
pub(crate) mod transition;

use aratu_reactive::{Signal, batch, signal, untrack};
use aratu_shell::{BackEdge, BackPreview};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::back::on_back_previewed;
use crate::headless::device::is_iphone;
use crate::host::environment::is_right_to_left;
use crate::host::{access, less_motion, text_input};
use crate::start::add_to_tab;
use crate::{
    Animation, Curve, Element, ElementRef, Pan, PanAxis, PanPhase, animate, column, element_ref,
    saved, stop_animation,
};
use back_gesture::BackLooks;
use back_look::{AppLook, BackGesture, BackLook};
use screens::{Change, Screens};
use transition::{StackTransition, Way};

const PROJECTION_SECONDS: f32 = 0.2;

/// The open screens of a navigation stack. `T` identifies a screen, usually an enum.
pub struct Stack<T: 'static> {
    screens: Signal<Screens<T>>,
    depth: Signal<usize>,
    shown: Signal<Option<u32>>,
    position: Signal<f32>,
    grabbed: Signal<Option<f32>>,
    swipe_back: Signal<bool>,
    back_preview: Signal<bool>,
    back_looks: BackLooks,
    transition: Signal<StackTransition>,
    way: Signal<Way>,
    container: ElementRef,
}

impl<T> Clone for Stack<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Stack<T> {}

impl<T: 'static> Stack<T> {
    pub fn new(root: T) -> Self {
        Self::with_screens(root, [])
    }

    /// Creates a stack that starts with other screens over the first one.
    pub fn with_screens(root: T, others: impl IntoIterator<Item = T>) -> Self {
        Self::open(Screens::new(std::iter::once(root).chain(others)))
    }

    /// Creates a stack whose open screens are restored like the value of a `saved` signal.
    pub fn saved(key: &str, root: T) -> Self
    where
        T: Serialize + DeserializeOwned,
    {
        let restored = saved::take_restored(key).filter(|screens: &Vec<T>| !screens.is_empty());
        let stack = Self::open(Screens::new(restored.unwrap_or_else(|| vec![root])));
        saved::keep(
            key,
            move || stack.screens.is_alive(),
            move || {
                let depth = stack.depth.get_untracked();
                stack.screens.with_untracked(|screens| {
                    let open = screens.iter().take(depth);
                    saved::to_json(&open.map(|entry| &entry.screen).collect::<Vec<_>>())
                })
            },
        );
        stack
    }

    fn open(screens: Screens<T>) -> Self {
        let depth = screens.count();
        Self {
            shown: signal(screens.top(depth)),
            screens: signal(screens),
            depth: signal(depth),
            position: signal((depth - 1) as f32),
            grabbed: signal(None),
            swipe_back: signal(is_iphone()),
            back_preview: signal(true),
            back_looks: BackLooks::none(),
            transition: signal(StackTransition::default()),
            way: signal(Way::Opening),
            container: element_ref(),
        }
    }

    /// Enables going back by dragging the screen to the right. It is on by default on iOS.
    pub fn swipe_back(self, enabled: bool) -> Self {
        self.swipe_back.set(enabled);
        self
    }

    /// Moves the screen along with the system's back gesture, before it ends. It is on by default.
    pub fn back_preview(self, enabled: bool) -> Self {
        self.back_preview.set(enabled);
        self
    }

    /// Sets how screens that are not mounted yet look along the system's back gesture, in place of
    /// the transition. With `None` they stay still until it ends.
    pub fn back_look(self, look: impl Fn(BackGesture) -> Option<BackLook> + 'static) -> Self {
        self.back_looks.set(AppLook::new(look));
        self
    }

    /// Sets how screens change, for those that are not mounted yet. They slide by default.
    pub fn transition(self, transition: StackTransition) -> Self {
        self.transition.set(transition);
        self
    }

    /// Returns the number of open screens. Reactive.
    pub fn depth(self) -> usize {
        self.depth.get()
    }

    /// Returns the current screen, the one on top. Reactive.
    pub fn current(self) -> T
    where
        T: Clone,
    {
        let depth = self.depth.get();
        self.screens
            .with(|screens| screens.at(depth - 1).screen.clone())
    }

    /// Opens a screen on top of the current one, with an animation.
    pub fn push(self, screen: T) {
        text_input::leave_field();
        batch(|| {
            self.end_back_gesture();
            let depth = self.depth.get_untracked();
            self.screens.update(|screens| {
                screens.drop_closed(depth);
                screens.add(screen);
            });
            let below = (depth - 1) as f32;
            if self.position.get_untracked() > below {
                self.position.set(below);
            }
            self.depth.set(depth + 1);
            self.animate_to(depth as f32, None);
        });
    }

    /// Closes the current screen, with an animation. Returns `false` when it is the first one.
    pub fn pop(self) -> bool {
        self.end_back_gesture();
        let depth = self.depth.get_untracked();
        if depth == 1 {
            return false;
        }
        text_input::leave_field();
        batch(|| {
            self.depth.set(depth - 1);
            self.let_go_to((depth - 2) as f32);
        });
        true
    }

    /// Goes back to the first screen, with a single animation.
    pub fn pop_to_root(self) -> bool {
        self.end_back_gesture();
        let depth = self.depth.get_untracked();
        if depth == 1 {
            return false;
        }
        text_input::leave_field();
        batch(|| {
            self.screens
                .update(|screens| screens.drop_all_between(depth));
            let skipped = (depth - 2) as f32;
            let position = (self.position.get_untracked() - skipped).max(0.0);
            self.position.set(position);
            self.depth.set(1);
            self.animate_to(0.0, None);
        });
        true
    }

    /// Opens these screens in place of those that are open, of which it keeps the ones that it
    /// finds again. Another one at the end comes in, or back if it was open, with one animation.
    pub fn set(self, screens: impl IntoIterator<Item = T>)
    where
        T: PartialEq,
    {
        let screens: Vec<T> = screens.into_iter().collect();
        let Some(top) = screens.len().checked_sub(1) else {
            return;
        };
        batch(|| {
            self.end_back_gesture();
            let depth = self.depth.get_untracked();
            let missing = (self.position.get_untracked() - (depth - 1) as f32).min(0.0);
            let mut change = Change::BelowTheTop;
            self.screens
                .update(|open| change = open.replace(screens, depth));
            let from = match change {
                Change::BelowTheTop => top as f32,
                Change::Opens => top as f32 - 1.0,
                Change::Closes => top as f32 + 1.0,
            };
            if change != Change::BelowTheTop {
                text_input::leave_field();
            }
            stop_animation(self.position);
            self.grabbed.set(None);
            self.depth.set(top + 1);
            self.position.set((from + missing).max(-1.0));
            self.animate_to(top as f32, None);
        });
    }

    #[cfg(not(feature = "hosted"))]
    #[expect(
        clippy::unused_self,
        reason = "with an app around it, this asks the stack"
    )]
    fn takes_swipes(self) -> impl Fn([f32; 2]) -> bool {
        |_| true
    }

    // One on the first screen is for what the app around has there.
    #[cfg(feature = "hosted")]
    fn takes_swipes(self) -> impl Fn([f32; 2]) -> bool {
        move |_| self.depth.get_untracked() > 1 && self.swipe_back.get_untracked()
    }

    // The next change says anew whether it fades, unless one is still on its way.
    fn drop_closed(self, is_at_rest: bool) {
        let depth = self.depth.get_untracked();
        let is_settled = |screens: &Screens<T>| {
            screens.count() == depth && !screens.has_moved() && !(is_at_rest && screens.fade)
        };
        if !self.screens.with_untracked(is_settled) {
            self.screens.update(|screens| {
                screens.drop_closed(depth);
                screens.fade &= !is_at_rest;
            });
        }
    }

    fn animate_to(self, to: f32, speed: Option<f32>) -> Animation {
        let from = self.position.get_untracked();
        let transition = self.transition.get_untracked();
        if speed.is_none() && transition.depends_on_way() && is_at_rest(from) {
            let way = if to > from {
                Way::Opening
            } else {
                Way::Closing
            };
            self.way.set(way);
        }
        let is_less_asked = less_motion::is_asked();
        if is_less_asked && speed.is_none() && is_at_rest(from) {
            self.fade(transition.moves() && !transition.is_essential());
        }
        let pace = transition.pace;
        let is_dragged = speed.is_some() || self.way.get_untracked() == Way::Dragged;
        let animation = match pace.seconds().filter(|_| !is_dragged) {
            Some(seconds) => {
                let left = (to - from).abs().min(1.0);
                animate(self.position, to, (seconds * left, Curve::LINEAR))
            }
            None if is_less_asked && self.fades() => {
                animate(self.position, to, pace.spring().without_bounce())
            }
            None => animate(self.position, to, pace.spring()),
        };
        if let Some(speed) = speed {
            animation.from_speed(speed);
        }
        if transition.is_essential() {
            animation.essential();
        }
        animation.then(move || self.settle())
    }

    fn fades(self) -> bool {
        self.screens.with_untracked(|screens| screens.fade)
    }

    fn fade(self, fades: bool) {
        if self.fades() != fades {
            self.screens.update(|screens| screens.fade = fades);
        }
    }

    // Goes on from where a finger or the back gesture has the screen, if one does.
    fn let_go_to(self, to: f32) {
        let goes_on = less_motion::is_asked()
            && self.grabbed.get_untracked().is_some()
            && !is_at_rest(self.position.get_untracked());
        self.grabbed.set(None);
        let animation = self.animate_to(to, None);
        if goes_on {
            animation.thrown();
        }
    }

    fn settle(self) {
        self.drop_closed(true);
        let depth = self.depth.get_untracked();
        let top = self.screens.with_untracked(|screens| screens.top(depth));
        if self.shown.get_untracked() != top {
            self.shown.set(top);
            access::announce_screen();
        }
    }

    fn grab(self) -> f32 {
        if let Some(from) = self.grabbed.get_untracked() {
            from
        } else {
            text_input::leave_field();
            stop_animation(self.position);
            let from = self.position.get_untracked();
            let is_at_rest = is_at_rest(from);
            self.drop_closed(is_at_rest);
            if is_at_rest {
                self.way.set(Way::Dragged);
            }
            self.grabbed.set(Some(from));
            from
        }
    }

    fn preview(self, step: BackPreview) {
        let top = self.depth.get_untracked() - 1;
        if top == 0 || !self.back_preview.get_untracked() {
            return;
        }
        if self.back_looks.if_set().is_some() {
            return self.preview_look(step);
        }
        let (above, below) = (top as f32, (top - 1) as f32);
        match step {
            BackPreview::Began(_) => {
                self.grab();
            }
            BackPreview::Moved { progress, .. } => {
                let from = self.grab();
                self.position.set((from - progress).clamp(below, above));
            }
            BackPreview::Cancelled => self.let_go_to(above),
        }
    }

    fn preview_look(self, step: BackPreview) {
        match step {
            BackPreview::Began(edge) => {
                self.end_back_gesture();
                let top = (self.depth.get_untracked() - 1) as f32;
                let is_at_rest = self.position.get_untracked() == top;
                let frame = self.container.frame().filter(|_| is_at_rest);
                if let Some((edge, frame)) = edge.zip(frame) {
                    self.way.set(Way::Dragged);
                    self.back_looks
                        .begin(top, edge_for_app(edge), [frame.w, frame.h]);
                }
            }
            BackPreview::Moved { progress, by } => self.back_looks.follow(progress, by),
            BackPreview::Cancelled => self.back_looks.cancel(),
        }
    }

    fn go_back(self) {
        batch(|| {
            let is_on_its_way = self.back_looks.release(move || self.end_back_gesture());
            if is_on_its_way {
                text_input::leave_field();
                self.depth.update(|depth| *depth -= 1);
            } else {
                self.pop();
            }
        });
    }

    fn end_back_gesture(self) {
        batch(|| {
            if self.back_looks.end() {
                self.position.set((self.depth.get_untracked() - 1) as f32);
                self.settle();
            }
        });
    }

    fn follow(self, pan: Pan) {
        self.end_back_gesture();
        let top = self.depth.get_untracked() - 1;
        if top == 0 || !self.swipe_back.get_untracked() {
            return;
        }
        let from = self.grab();
        let width = pan.size[0].max(1.0);
        let (by, speed) = (pan.by[0] / width, pan.speed[0] / width);
        let (above, below) = (top as f32, (top - 1) as f32);
        let position = (from - by).clamp(below, above);
        self.position.set(position);
        if pan.phase == PanPhase::Moved {
            return;
        }
        self.grabbed.set(None);
        let going = position - speed * PROJECTION_SECONDS;
        let leaves = pan.phase == PanPhase::Released && going < below + 0.5;
        if leaves {
            self.depth.set(top);
        }
        self.animate_to(if leaves { below } else { above }, Some(-speed));
    }

    fn in_paint_order(self, enters_in_front: bool) -> Vec<(u32, T)>
    where
        T: Clone,
    {
        let is_in_front = enters_in_front && self.way.get() == Way::Closing;
        let depth = is_in_front.then(|| self.depth.get());
        self.screens.with(|screens| {
            let in_front = depth.and_then(|depth| screens.top(depth));
            let height = |id| match screens.place(id) {
                Some(place) if Some(id) != in_front => place.at,
                _ => f32::INFINITY,
            };
            let all = screens.iter();
            let mut all: Vec<_> = all.map(|one| (one.id, one.screen.clone())).collect();
            all.sort_by(|(one, _), (other, _)| height(*one).total_cmp(&height(*other)));
            all
        })
    }
}

// The left is where a line begins, which is at the right in an app that is mirrored.
fn edge_for_app(edge: BackEdge) -> BackEdge {
    match (untrack(is_right_to_left), edge) {
        (true, BackEdge::Left) | (false, BackEdge::Right) => BackEdge::Right,
        (true, BackEdge::Right) | (false, BackEdge::Left) => BackEdge::Left,
    }
}

fn is_at_rest(position: f32) -> bool {
    position.fract() == 0.0
}

/// Shows the screens of a `Stack`. Each stays mounted while it is open, and one without a
/// `background` has the color behind the app, which `Config` has.
#[track_caller]
pub fn stack<T: Clone + 'static>(
    stack: Stack<T>,
    screen: impl Fn(T) -> Element + 'static,
) -> Element {
    on_back_previewed(
        move || stack.depth.get_untracked() > 1,
        move || stack.go_back(),
        move |step| stack.preview(step),
    );
    add_to_tab(move || stack.pop_to_root());
    let enters_in_front = stack.transition.get_untracked().enters_in_front;
    let when = stack.takes_swipes();
    column()
        .fill()
        .reference(stack.container)
        .on_pan_if(PanAxis::Horizontal, when, move |pan| stack.follow(pan))
        .each_once(
            move || stack.in_paint_order(enters_in_front),
            |(id, _)| *id,
            move |(id, value)| page::page(stack, id, || screen(value)),
        )
}
