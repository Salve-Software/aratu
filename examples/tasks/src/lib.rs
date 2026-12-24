//! A to-do list: tap a task to complete it, swipe it to the left to delete it, and hold it to put
//! it in another place.

mod model;
#[cfg(test)]
mod tests;

use std::time::Duration;

use aratu::components::{swipe_action, swipeable};
use aratu::{
    Align, Config, Element, Error, Icon, Insets, Memo, Rgba, Role, Signal, Spring, Transition,
    batch, column, icon, light_dark, measured_list, memo, rich, row, safe_area, signal, span, text,
    text_input,
};
use support::{Arguments, script};

use model::{SAMPLES, Task, Tasks};

const USAGE: &str = "\
  --count N        tasks to start with (default 9, or 1000 with --auto)";

const OPEN: Icon = Icon::new(include_str!("../icons/open.svg"));
const DONE: Icon = Icon::new(include_str!("../icons/done.svg"));
const DELETE: Icon = Icon::new(include_str!("../icons/delete.svg"));

const ACCENT: Rgba = Rgba::hex(0x0d9488);
const DARK_BACKGROUND: Rgba = Rgba::hex(0x0f172a);

const SPRING: Spring = Spring::new(2.8, 0.95);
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

fn task_row(tasks: Tasks, index: Signal<usize>) -> Element {
    let task = memo(move || tasks.at(index.get()).unwrap_or_default());
    let id = move || task.with(|task| task.id);
    let delete = swipe_action("Delete", move || tasks.remove(id())).icon(DELETE);
    let row = column().child(task_content(tasks, task)).child(separator());
    let row = swipeable(row).trailing(delete.destructive()).item(id);
    let fold = Transition::still().height_fraction(0.0).spring(SPRING);
    Element::from(row).animate_layout(SPRING).transition(fold)
}

fn task_content(tasks: Tasks, task: Memo<Task>) -> Element {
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
        .on_tap(move || tasks.toggle(id()))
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
    .reorderable(move |from, to| tasks.put(from, to))
    .grow(1.0)
    .shrink(1.0)
    .padding_edges(|| Insets::bottom(safe_area().bottom));
    column()
        .fill()
        .child(header(tasks))
        .child(separator())
        .child(rows)
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
