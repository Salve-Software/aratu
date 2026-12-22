//! A to-do list: tap a task to complete it, and swipe it to the left to delete it.

mod model;
#[cfg(test)]
mod tests;

use std::time::Duration;

use aratu_ui::{
    Align, Config, Element, Error, Icon, Insets, Memo, Pan, PanAxis, PanPhase, Rgba, Role, Signal,
    Spring, Transition, batch, column, icon, light_dark, measured_list, memo, rich, row, safe_area,
    signal, sleep, span, spawn, spring, spring_from, text, text_input,
};
use support::{Arguments, script};

use model::{SAMPLES, Task, Tasks};

const USAGE: &str = "\
  --count N        tasks to start with (default 9, or 1000 with --auto)";

const OPEN: Icon = Icon::new(include_str!("../icons/open.svg"));
const DONE: Icon = Icon::new(include_str!("../icons/done.svg"));
const DELETE: Icon = Icon::new(include_str!("../icons/delete.svg"));

const RED: Rgba = Rgba::hex(0xdc2626);
const ACCENT: Rgba = Rgba::hex(0x0d9488);
const DARK_BACKGROUND: Rgba = Rgba::hex(0x0f172a);

const SPRING: Spring = Spring::new(2.8, 0.95);
const DELETE_DISTANCE: f32 = 0.35;
const DELETE_SPEED: f32 = 700.0;
const DELETE_DURATION: Duration = Duration::from_millis(160);
const SCRIPT_INTERVAL: Duration = Duration::from_millis(800);

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let count = arguments.option("--count");
    let options = arguments.finish(USAGE);
    let is_scripted = options.auto;
    let count = count.unwrap_or(if is_scripted { 1_000 } else { SAMPLES.len() });
    let config = Config {
        title: "Aratu: tasks".into(),
        size: (420.0, 760.0),
        dark_background: Some(DARK_BACKGROUND),
        ..Config::default()
    };
    options.run(config, move || {
        let tasks = Tasks::new(count);
        if is_scripted {
            edit_repeatedly(tasks);
        }
        screen(tasks)
    })
}

fn edit_repeatedly(tasks: Tasks) {
    script::every(SCRIPT_INTERVAL, move |step| {
        let third = tasks.id_at(2);
        match (step % 4, third) {
            (0 | 2, Some(id)) => tasks.toggle(id),
            (1, Some(id)) => tasks.remove(id),
            _ => tasks.add(SAMPLES[step % SAMPLES.len()]),
        }
    });
}

fn title_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x0f172a), Rgba::hex(0xf1f5f9))
}

fn muted_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x94a3b8), Rgba::hex(0x64748b))
}

fn separator() -> Element {
    row()
        .height(1.0)
        .background(light_dark(Rgba::hex(0xe2e8f0), Rgba::hex(0x1e293b)))
}

fn swipe(pan: Pan, offset: Signal<f32>, delete: impl FnOnce() + 'static) {
    let distance = pan.by[0].min(0.0);
    let speed = pan.speed[0];
    let width = pan.size[0];
    let is_far = distance < -DELETE_DISTANCE * width;
    let is_fast = distance < 0.0 && speed < -DELETE_SPEED;
    match pan.phase {
        PanPhase::Moved => offset.set(distance),
        PanPhase::Released if is_far || is_fast => {
            spring_from(offset, -width, speed, SPRING);
            spawn(async move {
                sleep(DELETE_DURATION).await;
                delete();
            });
        }
        PanPhase::Released | PanPhase::Cancelled => spring(offset, 0.0, SPRING),
    }
}

fn task_row(tasks: Tasks, index: Signal<usize>) -> Element {
    let task = memo(move || tasks.at(index.get()).unwrap_or_default());
    let offset = signal(0.0);
    column()
        .animate_layout(SPRING)
        .transition(Transition::fade().spring(SPRING))
        .child(delete_background(offset))
        .child(task_content(tasks, task, offset))
        .child(separator())
}

fn delete_background(offset: Signal<f32>) -> Element {
    row()
        .absolute()
        .inset(0.0)
        .align(Align::Center)
        .padding(18.0)
        .background(RED)
        .opacity(move || if offset.get() < 0.0 { 1.0 } else { 0.0 })
        .accessibility_hidden()
        .child(row().grow(1.0))
        .child(icon(DELETE).font_size(22.0).color(Rgba::WHITE))
}

fn task_content(tasks: Tasks, task: Memo<Task>, offset: Signal<f32>) -> Element {
    let is_done = move || task.with(|task| task.is_done);
    let id = move || task.with_untracked(|task| task.id);
    let muted = muted_color();
    let title = title_color();
    let check = icon(move || if is_done() { DONE } else { OPEN })
        .font_size(22.0)
        .color(move || if is_done() { ACCENT } else { muted() });
    let label = rich(move || {
        let label = span(task.with(|task| task.text.clone()));
        vec![if is_done() { label.strike() } else { label }]
    });
    let label = label
        .font_size(16.0)
        .line_height(22.0)
        .color(move || if is_done() { muted() } else { title() })
        .grow(1.0)
        .shrink(1.0);
    row()
        .align(Align::Center)
        .gap(12.0)
        .padding(14.0)
        .background(light_dark(Rgba::WHITE, DARK_BACKGROUND))
        .offset(move || [offset.get(), 0.0])
        .on_tap(move || tasks.toggle(id()))
        .on_pan(PanAxis::Horizontal, move |pan| {
            swipe(pan, offset, move || tasks.remove(id()));
        })
        .accessibility_role(Role::Button)
        .accessibility_checked(is_done)
        .child(check)
        .child(label)
}

fn header(tasks: Tasks) -> Element {
    let title = text("To do")
        .font_size(30.0)
        .bold()
        .color(title_color())
        .grow(1.0)
        .accessibility_role(Role::Header);
    let remaining = text(move || format!("{} left", tasks.remaining()))
        .font_size(15.0)
        .color(light_dark(Rgba::hex(0x64748b), Rgba::hex(0x94a3b8)))
        .tabular_figures();
    let draft = signal(String::new());
    let field = text_input(draft)
        .placeholder("Something to do")
        .on_submit(move |text| {
            batch(|| {
                tasks.add(text);
                draft.set(String::new());
            });
        })
        .font_size(17.0)
        .color(title_color())
        .tint(ACCENT)
        .padding(12.0)
        .radius(10.0)
        .background(light_dark(Rgba::hex(0xf1f5f9), Rgba::hex(0x1e293b)));
    column()
        .gap(12.0)
        .padding_edges(|| Insets::all(16.0) + Insets::top(safe_area().top))
        .child(row().align(Align::Baseline).child(title).child(remaining))
        .child(field)
}

fn screen(tasks: Tasks) -> Element {
    let rows = measured_list(
        move || tasks.len(),
        51.0,
        move |index| task_row(tasks, index),
    )
    .keys(move |index| tasks.id_at(index))
    .grow(1.0)
    .shrink(1.0)
    .padding_edges(|| Insets::bottom(safe_area().bottom));
    column()
        .fill()
        .child(header(tasks))
        .child(separator())
        .child(rows)
}

aratu_ui::android_main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
