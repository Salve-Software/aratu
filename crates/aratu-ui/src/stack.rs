//! Screens one above the other, all moved by one position.

use aratu_reactive::{Signal, batch, context, memo, provide, signal};
use aratu_shell::BackPreview;

use crate::animation::spring_then;
use crate::back::{InSight, on_back_previewed};
use crate::host::{access, writing};
use crate::{Element, Pan, PanAxis, PanPhase, Rgba, Spring, column, row, stop_animation};

/// How far a covered screen moves aside, in widths of its own.
const ASIDE: f32 = 0.3;
/// How dark a covered screen gets.
const SHADE: f32 = 0.12;
/// How long a finger that lets go is taken to go on, in seconds, to tell where it was going.
const GLIDE: f32 = 0.2;

fn motion() -> Spring {
    Spring::new(3.0, 1.0)
}

struct Entry<T> {
    id: u32,
    screen: T,
}

struct Screens<T> {
    entries: Vec<Entry<T>>,
    next: u32,
}

/// The screens open in a part of an app, each a value of its own type, the last one on top.
pub struct Stack<T: 'static> {
    screens: Signal<Screens<T>>,
    depth: Signal<usize>,
    shown: Signal<usize>,
    position: Signal<f32>,
    grabbed: Signal<Option<f32>>,
    swipes: Signal<bool>,
}

impl<T> Clone for Stack<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Stack<T> {}

impl<T: 'static> Stack<T> {
    pub fn new(root: T) -> Self {
        let entries = vec![Entry {
            id: 0,
            screen: root,
        }];
        Self {
            screens: signal(Screens { entries, next: 1 }),
            depth: signal(1),
            shown: signal(1),
            position: signal(0.0),
            grabbed: signal(None),
            swipes: signal(cfg!(target_os = "ios")),
        }
    }

    /// Lets a finger drag the screen on top away to the right, as on iOS, where it is the default.
    pub fn swipe_back(self, enabled: bool) -> Self {
        self.swipes.set(enabled);
        self
    }

    /// How many screens are open, not counting one that is on its way out.
    pub fn depth(self) -> usize {
        self.depth.get()
    }

    /// Slides `screen` in over the one on top.
    pub fn push(self, screen: T) {
        writing::leave_field();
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
            self.head_for(depth as f32, None);
        });
    }

    /// Slides the screen on top away; `false` when it is the only one.
    pub fn pop(self) -> bool {
        let depth = self.depth.get_untracked();
        if depth == 1 {
            return false;
        }
        writing::leave_field();
        self.grabbed.set(None);
        self.depth.set(depth - 1);
        self.head_for((depth - 2) as f32, None);
        true
    }

    /// Slides the screen on top away from over the first one, and drops the others at once.
    pub fn pop_to_root(self) -> bool {
        let depth = self.depth.get_untracked();
        if depth == 1 {
            return false;
        }
        writing::leave_field();
        batch(|| {
            self.screens.update(|screens| {
                screens.entries.truncate(depth);
                screens.entries.drain(1..depth - 1);
            });
            let skipped = (depth - 2) as f32;
            let position = (self.position.get_untracked() - skipped).max(0.0);
            self.position.set(position);
            self.depth.set(1);
            self.head_for(0.0, None);
        });
        true
    }

    /// Unmounts the screens on their way out, which have got there or are in the way.
    fn drop_gone(self) {
        let depth = self.depth.get_untracked();
        let mounted = |screens: &Screens<T>| screens.entries.len();
        if self.screens.with_untracked(mounted) > depth {
            self.screens
                .update(|screens| screens.entries.truncate(depth));
        }
    }

    /// Lets the screens go on to `position`, at a finger's speed if one threw them.
    fn head_for(self, position: f32, speed: Option<f32>) {
        spring_then(self.position, position, speed, motion(), move || {
            self.drop_gone();
            let depth = self.depth.get_untracked();
            if self.shown.get_untracked() != depth {
                self.shown.set(depth);
                access::screen_came();
            }
        });
    }

    /// Takes the screen on top where the screens stand now, for a finger or a gesture to move it.
    fn grab(self) -> f32 {
        match self.grabbed.get_untracked() {
            Some(from) => from,
            None => {
                writing::leave_field();
                stop_animation(self.position);
                self.drop_gone();
                let from = self.position.get_untracked();
                self.grabbed.set(Some(from));
                from
            }
        }
    }

    /// Slides the screen on top as far as the system's back gesture went, and back if it stops.
    fn preview(self, step: BackPreview) {
        let top = self.depth.get_untracked() - 1;
        if top == 0 {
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
                self.head_for(above, None);
            }
        }
    }

    /// Follows the finger that drags the screen on top, and goes on where it was going.
    fn follow(self, pan: Pan) {
        let top = self.depth.get_untracked() - 1;
        if top == 0 || !self.swipes.get_untracked() {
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
        let going = position - speed * GLIDE;
        let leaves = pan.phase == PanPhase::Released && going < below + 0.5;
        if leaves {
            self.depth.set(top);
        }
        self.head_for(if leaves { below } else { above }, Some(-speed));
    }
}

/// Shows the screens of `stack`, each built once by `screen` and kept while it is open.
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
    let open = move || {
        stack.screens.with(|screens| {
            let entries = screens.entries.iter();
            entries
                .map(|entry| (entry.id, entry.screen.clone()))
                .collect()
        })
    };
    column()
        .fill()
        .on_pan(PanAxis::Horizontal, move |pan| stack.follow(pan))
        .each(
            open,
            |(id, _)| *id,
            move |(id, value)| page(stack, id, || screen(value)),
        )
}

/// A screen where the position puts it, over a shade on the one below.
fn page<T: 'static>(stack: Stack<T>, id: u32, content: impl FnOnce() -> Element) -> Element {
    let place = memo(move || {
        stack.screens.with(|screens| {
            let mut entries = screens.entries.iter();
            entries.position(|entry| entry.id == id)
        })
    });
    let at = move || place.get().unwrap_or(usize::MAX);
    let shown = move || match at() {
        0 => 1.0,
        at => (stack.position.get() - (at as f32 - 1.0)).clamp(0.0, 1.0),
    };
    let covered = move || (stack.position.get() - at() as f32).clamp(0.0, 1.0);

    let around = context::<InSight>();
    provide(InSight(Box::new(move || {
        let on_top = place.get() == Some(stack.depth.get() - 1);
        on_top && around.as_ref().is_none_or(|around| (around.0)())
    })));

    let shade = move || match shown() {
        shown if shown < 1.0 => SHADE * shown,
        _ => 0.0,
    };
    let page = column().absolute().inset(0.0);
    let page = match id {
        0 => page,
        _ => page.child(
            row()
                .absolute()
                .inset(0.0)
                .background(Rgba::BLACK)
                .opacity(shade),
        ),
    };
    page.child(
        column()
            .absolute()
            .inset(0.0)
            .slide(move || [1.0 - shown() - ASIDE * covered(), 0.0])
            .opacity(move || if covered() < 1.0 { 1.0 } else { 0.0 })
            .child(content()),
    )
}
