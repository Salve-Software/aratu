//! Things to do: written at the top, checked with a tap, which sends them under the others, and
//! taken out by a finger that throws them aside.

use std::time::Duration;

use aratu_ui::{
    Align, Appearance, Config, Element, Icon, Insets, Memo, Pan, PanAxis, PanPhase, Rgba, Role,
    Signal, Spring, Transition, after, appearance, batch, column, icon, measured_list, memo, rich,
    row, safe_area, signal, sleep, span, spawn, spring, spring_from, text, text_input,
};

const OPEN: Icon = Icon::new(include_str!("../icons/open.svg"));
const DONE: Icon = Icon::new(include_str!("../icons/done.svg"));
const DELETE: Icon = Icon::new(include_str!("../icons/delete.svg"));

const RED: Rgba = Rgba::hex(0xdc2626);
const ACCENT: Rgba = Rgba::hex(0x0d9488);
/// The part of its width a task is dragged by to be taken out when it is let go of.
const FAR: f32 = 0.35;
/// How fast one has to be thrown for the same, in points a second.
const FAST: f32 = 700.0;
/// How long what the app does by itself takes from one thing to the next.
const PACE: Duration = Duration::from_millis(800);

const FIRST: [&str; 9] = [
    "Look up when the tide is low",
    "Fill the water bottles",
    "Find the mask and the snorkel",
    "Put on sunscreen, twenty minutes before leaving and again every two hours",
    "Charge the camera",
    "Ask the neighbors for the big umbrella",
    "Cut some fruit",
    "Bring a bag for the trash",
    "Tell somebody where we are going and when we will be back",
];

#[derive(Clone, Debug, Default, PartialEq)]
struct Task {
    id: u32,
    words: String,
    done: bool,
}

/// What there is to do, with what was done under the rest.
#[derive(Clone, Copy)]
pub struct Tasks {
    all: Signal<Vec<Task>>,
    next: Signal<u32>,
}

impl Tasks {
    /// So many tasks, the same few over and over.
    pub fn new(count: usize) -> Self {
        let tasks = (0..).zip(FIRST.into_iter().cycle()).take(count);
        let tasks = tasks.map(|(id, words)| Task {
            id,
            words: words.to_owned(),
            done: false,
        });
        Self {
            all: signal(tasks.collect()),
            next: signal(u32::try_from(count).unwrap_or(u32::MAX)),
        }
    }

    pub fn add(self, words: &str) {
        let (id, words) = (self.next.get_untracked(), words.trim().to_owned());
        if !words.is_empty() {
            let done = false;
            self.next.set(id + 1);
            self.all
                .update(|all| all.insert(0, Task { id, words, done }));
        }
    }

    /// Checks a task, which goes to the top of the ones done, or puts it back at the end of the rest.
    fn toggle(self, id: u32) {
        self.all.update(|all| {
            if let Some(at) = all.iter().position(|task| task.id == id) {
                let mut task = all.remove(at);
                task.done = !task.done;
                let rest = all.iter().take_while(|task| !task.done).count();
                all.insert(rest, task);
            }
        });
    }

    fn remove(self, id: u32) {
        self.all.update(|all| all.retain(|task| task.id != id));
    }

    fn id_at(self, index: usize) -> Option<u32> {
        self.all.with(|all| all.get(index).map(|task| task.id))
    }

    fn left(self) -> usize {
        self.all
            .with(|all| all.iter().filter(|task| !task.done).count())
    }
}

/// Checks tasks, adds some and takes others out, over and over.
pub fn work(tasks: Tasks, turn: usize) {
    after(PACE, move || {
        let third = tasks.id_at(2);
        match (turn % 4, third) {
            (0 | 2, Some(id)) => tasks.toggle(id),
            (1, Some(id)) => tasks.remove(id),
            _ => tasks.add(FIRST[turn % FIRST.len()]),
        }
        work(tasks, turn + 1);
    });
}

/// The spring that all rows go by.
fn model() -> Spring {
    Spring::new(2.8, 0.95)
}

fn shade(light: u32, dark: u32) -> impl Fn() -> Rgba + Copy {
    move || {
        Rgba::hex(match appearance() {
            Appearance::Light => light,
            Appearance::Dark => dark,
        })
    }
}

/// Follows a finger to the left, and takes the task out when it went far or fast enough.
fn drag(tasks: Tasks, own: Memo<Task>, aside: Signal<f32>, pan: Pan) {
    let (by, speed, width) = (pan.by[0].min(0.0), pan.speed[0], pan.size[0]);
    let goes = by < -FAR * width || (speed < -FAST && by < 0.0);
    match pan.phase {
        PanPhase::Moved => aside.set(by),
        PanPhase::Released if goes => {
            let id = own.with_untracked(|own| own.id);
            spring_from(aside, -width, speed, model());
            spawn(async move {
                sleep(Duration::from_millis(160)).await;
                tasks.remove(id);
            });
        }
        PanPhase::Released | PanPhase::Cancelled => spring(aside, 0.0, model()),
    }
}

fn task(tasks: Tasks, index: Signal<usize>) -> Element {
    let own = memo(move || {
        let own = tasks.all.with(|all| all.get(index.get()).cloned());
        own.unwrap_or_default()
    });
    let done = move || own.with(|own| own.done);
    let ink = shade(0x0f172a, 0xf1f5f9);
    let muted = shade(0x94a3b8, 0x64748b);
    let aside = signal(0.0_f32);
    let words = move || {
        let words = span(own.with(|own| own.words.clone()));
        vec![if done() { words.strike() } else { words }]
    };
    let paper = row()
        .align(Align::Center)
        .gap(12.0)
        .padding(14.0)
        .background(shade(0xffffff, 0x0f172a))
        .offset(move || [aside.get(), 0.0])
        .on_tap(move || tasks.toggle(own.with_untracked(|own| own.id)))
        .on_pan(PanAxis::Horizontal, move |pan| drag(tasks, own, aside, pan))
        .accessibility_role(Role::Button)
        .accessibility_checked(done)
        .child(
            icon(move || if done() { DONE } else { OPEN })
                .font_size(22.0)
                .color(move || if done() { ACCENT } else { muted() }),
        )
        .child(
            rich(words)
                .font_size(16.0)
                .line_height(22.0)
                .color(move || if done() { muted() } else { ink() })
                .grow(1.0)
                .shrink(1.0),
        );
    let beneath = row()
        .absolute()
        .inset(0.0)
        .align(Align::Center)
        .padding(18.0)
        .background(RED)
        .opacity(move || f32::from(u8::from(aside.get() < 0.0)))
        .accessibility_hidden()
        .child(row().grow(1.0))
        .child(icon(DELETE).font_size(22.0).color(Rgba::WHITE));
    column()
        .animate_layout(model())
        .transition(Transition::fade().spring(model()))
        .child(beneath)
        .child(paper)
        .child(row().height(1.0).background(shade(0xe2e8f0, 0x1e293b)))
}

pub fn screen(tasks: Tasks) -> Element {
    let ink = shade(0x0f172a, 0xf1f5f9);
    let muted = shade(0x64748b, 0x94a3b8);
    let draft = signal(String::new());
    let field = text_input(draft)
        .placeholder("Something to do")
        .on_submit(move |words| {
            batch(|| {
                tasks.add(words);
                draft.set(String::new());
            });
        })
        .font_size(17.0)
        .color(ink)
        .tint(ACCENT)
        .padding(12.0)
        .radius(10.0)
        .background(shade(0xf1f5f9, 0x1e293b));
    let title = row()
        .align(Align::Baseline)
        .child(
            text("To do")
                .font_size(30.0)
                .bold()
                .color(ink)
                .grow(1.0)
                .accessibility_role(Role::Header),
        )
        .child(
            text(move || format!("{} left", tasks.left()))
                .font_size(15.0)
                .color(muted)
                .tabular_figures(),
        );
    let count = move || tasks.all.with(Vec::len);
    let rows = measured_list(count, 51.0, move |index| task(tasks, index))
        .keys(move |index| tasks.id_at(index))
        .grow(1.0)
        .shrink(1.0)
        .padding_edges(|| Insets {
            bottom: safe_area().bottom,
            ..Insets::default()
        });
    let head = column()
        .gap(12.0)
        .padding_edges(|| {
            let top = safe_area().top;
            Insets::all(16.0)
                + Insets {
                    top,
                    ..Insets::default()
                }
        })
        .child(title)
        .child(field);
    column()
        .fill()
        .child(head)
        .child(row().height(1.0).background(shade(0xe2e8f0, 0x1e293b)))
        .child(rows)
}

pub fn config() -> Config {
    Config {
        title: "Aratu: tasks".into(),
        size: (420.0, 760.0),
        dark_background: Some(Rgba::hex(0x0f172a)),
        ..Config::default()
    }
}

aratu_ui::android_main!(|| aratu_ui::run(config(), || {
    let tasks = Tasks::new(FIRST.len());
    if option_env!("ARATU_SCRIPT") == Some("--auto") {
        work(tasks, 0);
    }
    screen(tasks)
}));

#[cfg(test)]
mod tests;
