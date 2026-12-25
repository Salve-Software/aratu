//! Navigation between screens.

pub(crate) mod transition;

use aratu_reactive::{Signal, batch, context, memo, provide, signal};
use aratu_shell::BackPreview;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::animation::{move_steadily_then, spring_then};
use crate::back::{Visibility, on_back_previewed};
use crate::host::{access, text_input};
use crate::{Element, Pan, PanAxis, PanPhase, Rgba, column, row, saved, stop_animation};
use transition::{StackTransition, Way};

const PROJECTION_SECONDS: f32 = 0.2;

struct Entry<T> {
    id: u32,
    screen: T,
}

struct Screens<T> {
    entries: Vec<Entry<T>>,
    next: u32,
}

/// The open screens of a navigation stack. `T` identifies a screen, usually an enum.
pub struct Stack<T: 'static> {
    screens: Signal<Screens<T>>,
    depth: Signal<usize>,
    shown: Signal<usize>,
    position: Signal<f32>,
    grabbed: Signal<Option<f32>>,
    swipe_back: Signal<bool>,
    back_preview: Signal<bool>,
    transition: Signal<StackTransition>,
    way: Signal<Way>,
}

impl<T> Clone for Stack<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Stack<T> {}

impl<T: 'static> Stack<T> {
    pub fn new(root: T) -> Self {
        Self::open(vec![root])
    }

    /// Creates a stack whose open screens are restored like the value of a `saved` signal.
    pub fn saved(key: &str, root: T) -> Self
    where
        T: Serialize + DeserializeOwned,
    {
        let restored = saved::take_restored(key).filter(|screens: &Vec<T>| !screens.is_empty());
        let stack = Self::open(restored.unwrap_or_else(|| vec![root]));
        saved::keep(
            key,
            move || stack.screens.is_alive(),
            move || {
                let depth = stack.depth.get_untracked();
                stack.screens.with_untracked(|screens| {
                    let open = screens.entries.iter().take(depth);
                    saved::to_json(&open.map(|entry| &entry.screen).collect::<Vec<_>>())
                })
            },
        );
        stack
    }

    fn open(screens: Vec<T>) -> Self {
        let entries: Vec<Entry<T>> = (0..)
            .zip(screens)
            .map(|(id, screen)| Entry { id, screen })
            .collect();
        let depth = entries.len();
        Self {
            screens: signal(Screens {
                entries,
                next: depth as u32,
            }),
            depth: signal(depth),
            shown: signal(depth),
            position: signal((depth - 1) as f32),
            grabbed: signal(None),
            swipe_back: signal(cfg!(target_os = "ios")),
            back_preview: signal(true),
            transition: signal(StackTransition::default()),
            way: signal(Way::Opening),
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

    /// Sets how screens change, for those that are not mounted yet. They slide by default.
    pub fn transition(self, transition: StackTransition) -> Self {
        self.transition.set(transition);
        self
    }

    /// Returns the number of open screens. Reactive.
    pub fn depth(self) -> usize {
        self.depth.get()
    }

    /// Opens a screen on top of the current one, with an animation.
    pub fn push(self, screen: T) {
        text_input::leave_field();
        batch(|| {
            let depth = self.depth.get_untracked();
            self.screens.update(|screens| {
                screens.entries.truncate(depth);
                let id = screens.next;
                screens.next += 1;
                screens.entries.push(Entry { id, screen });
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
        let depth = self.depth.get_untracked();
        if depth == 1 {
            return false;
        }
        text_input::leave_field();
        batch(|| {
            self.grabbed.set(None);
            self.depth.set(depth - 1);
            self.animate_to((depth - 2) as f32, None);
        });
        true
    }

    /// Goes back to the first screen, with a single animation.
    pub fn pop_to_root(self) -> bool {
        let depth = self.depth.get_untracked();
        if depth == 1 {
            return false;
        }
        text_input::leave_field();
        batch(|| {
            self.screens.update(|screens| {
                screens.entries.truncate(depth);
                screens.entries.drain(1..depth - 1);
            });
            let skipped = (depth - 2) as f32;
            let position = (self.position.get_untracked() - skipped).max(0.0);
            self.position.set(position);
            self.depth.set(1);
            self.animate_to(0.0, None);
        });
        true
    }

    fn drop_closed(self) {
        let depth = self.depth.get_untracked();
        let mounted = |screens: &Screens<T>| screens.entries.len();
        if self.screens.with_untracked(mounted) > depth {
            self.screens
                .update(|screens| screens.entries.truncate(depth));
        }
    }

    fn animate_to(self, to: f32, speed: Option<f32>) {
        let from = self.position.get_untracked();
        if speed.is_none() && is_at_rest(from) {
            let way = if to > from {
                Way::Opening
            } else {
                Way::Closing
            };
            self.way.set(way);
        }
        let done = move || {
            self.drop_closed();
            let depth = self.depth.get_untracked();
            if self.shown.get_untracked() != depth {
                self.shown.set(depth);
                access::announce_screen();
            }
        };
        let transition = self.transition.get_untracked();
        let is_dragged = speed.is_some() || self.way.get_untracked() == Way::Dragged;
        match transition.seconds().filter(|_| !is_dragged) {
            Some(seconds) => {
                let left = (to - from).abs().min(1.0);
                move_steadily_then(self.position, to, seconds * left, done);
            }
            None => spring_then(self.position, to, speed, transition.spring_model(), done),
        }
    }

    fn grab(self) -> f32 {
        if let Some(from) = self.grabbed.get_untracked() {
            from
        } else {
            text_input::leave_field();
            stop_animation(self.position);
            self.drop_closed();
            let from = self.position.get_untracked();
            if is_at_rest(from) {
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
        let (above, below) = (top as f32, (top - 1) as f32);
        match step {
            BackPreview::Began => {
                self.grab();
            }
            BackPreview::Moved(progress) => {
                let from = self.grab();
                self.position.set((from - progress).clamp(below, above));
            }
            BackPreview::Cancelled => {
                self.grabbed.set(None);
                self.animate_to(above, None);
            }
        }
    }

    fn follow(self, pan: Pan) {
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

    // From the lowest up.
    fn painted(self, enters_in_front: bool) -> Vec<(u32, T)>
    where
        T: Clone,
    {
        let mut painted: Vec<(u32, T)> = self.screens.with(|screens| {
            let entries = screens.entries.iter();
            entries
                .map(|entry| (entry.id, entry.screen.clone()))
                .collect()
        });
        if enters_in_front && self.way.get() == Way::Closing {
            let entering = self.depth.get() - 1;
            painted[entering..].rotate_left(1);
        }
        painted
    }
}

fn is_at_rest(position: f32) -> bool {
    position.fract() == 0.0
}

/// Shows the screens of a `Stack`. Each stays mounted while it is open.
#[track_caller]
pub fn stack<T: Clone + 'static>(
    stack: Stack<T>,
    screen: impl Fn(T) -> Element + 'static,
) -> Element {
    on_back_previewed(
        move || stack.depth.get_untracked() > 1,
        move || {
            stack.pop();
        },
        move |step| stack.preview(step),
    );
    let enters_in_front = stack.transition.get_untracked().enters_in_front;
    column()
        .fill()
        .on_pan(PanAxis::Horizontal, move |pan| stack.follow(pan))
        .each(
            move || stack.painted(enters_in_front),
            |(id, _)| *id,
            move |(id, value)| page(stack, id, || screen(value)),
        )
}

fn page<T: 'static>(stack: Stack<T>, id: u32, content: impl FnOnce() -> Element) -> Element {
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
