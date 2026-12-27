//! An inbox with three screens in a stack: the list, a message and the reply to it.

mod content;
mod inbox;
mod message;
mod reply;
#[cfg(test)]
mod tests;
mod widgets;

use std::collections::HashSet;
use std::time::Duration;

use aratu::{Config, Element, Error, Rgba, Signal, Stack, provide, signal, stack};
use serde::{Deserialize, Serialize};
use support::{Arguments, script};

const USAGE: &str = "\
  --fling N        with --auto, fling the inbox at N points per second, instead of opening messages";

const BACKGROUND: Rgba = Rgba::WHITE;
const BAR_COLOR: Rgba = Rgba::hex(0xf8fafc);
const LINE_COLOR: Rgba = Rgba::hex(0xe2e8f0);
const TITLE_COLOR: Rgba = Rgba::hex(0x0f172a);
const TEXT_COLOR: Rgba = Rgba::hex(0x334155);
const MUTED_COLOR: Rgba = Rgba::hex(0x64748b);
const ACCENT: Rgba = Rgba::hex(0x2563eb);
const PRESSED_ACCENT: Rgba = Rgba::hex(0x1d4ed8);

const MESSAGE_COUNT: usize = 1_000;
const SCRIPT_INTERVAL: Duration = Duration::from_millis(700);

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let fling = arguments.option("--fling");
    let options = arguments.finish(USAGE);
    let is_scripted = options.auto;
    let config = Config {
        title: "Aratu: mail".into(),
        size: (420.0, 800.0),
        background: BACKGROUND,
        ..Config::default()
    };
    options.run(config, move || {
        let screens = Stack::saved("screens", Screen::Inbox);
        let inbox_position = signal(0.0);
        match fling {
            Some(speed) if is_scripted => script::fling_repeatedly(inbox_position, speed),
            None if is_scripted => open_messages_repeatedly(screens),
            _ => {}
        }
        app(screens, inbox_position)
    })
}

fn open_messages_repeatedly(screens: Screens) {
    script::every(SCRIPT_INTERVAL, move |step| {
        if !screens.pop() {
            screens.push(Screen::Message(step % MESSAGE_COUNT));
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Screen {
    Inbox,
    Message(usize),
    Reply(usize),
}

type Screens = Stack<Screen>;

#[derive(Clone, Copy)]
struct Mailbox {
    read: Signal<HashSet<usize>>,
    flagged: Signal<HashSet<usize>>,
    inbox_position: Signal<f64>,
}

fn toggle(messages: Signal<HashSet<usize>>, index: usize) {
    messages.update(|messages| {
        if !messages.remove(&index) {
            messages.insert(index);
        }
    });
}

fn app(screens: Screens, inbox_position: Signal<f64>) -> Element {
    provide(Mailbox {
        read: signal(HashSet::new()),
        flagged: signal(HashSet::new()),
        inbox_position,
    });
    stack(screens, move |screen| match screen {
        Screen::Inbox => inbox::screen(screens),
        Screen::Message(index) => message::screen(screens, index),
        Screen::Reply(index) => reply::screen(screens, index),
    })
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
