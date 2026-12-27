//! A conversation. It shows its last message first, loads older ones as they are reached, and its
//! keyboard goes down with the finger that drags the messages, or gives its place to a bar of emoji.

mod conversation;
mod emoji;
#[cfg(test)]
mod tests;

use std::time::Duration;

use aratu::{
    Align, Config, Element, Error, Icon, Insets, KeyboardDismiss, Rgba, Role, Selection, Shadow,
    Signal, Spring, Transition, batch, column, effect, icon, light_dark, measured_list, memo, row,
    safe_area, saved, show, signal, text, text_area,
};
use support::{Arguments, script};

use conversation::{Conversation, Message};

const USAGE: &str = "\
  --count N        messages in the conversation (default 2000)";

const SMILE: Icon = Icon::new(include_str!("../icons/smile.svg"));
const SEND: Icon = Icon::new(include_str!("../icons/send.svg"));
const DOWN: Icon = Icon::new(include_str!("../icons/down.svg"));

const ACCENT: Rgba = Rgba::hex(0x0d9488);
const DARK_BACKGROUND: Rgba = Rgba::hex(0x0b1120);
const SPRING: Spring = Spring::new(3.2, 1.0);
const USUAL_HEIGHT: f32 = 62.0;
const LOAD_OLDER_WITHIN: f32 = 600.0;
const NEAR_THE_END: f32 = 120.0;
const TYPING_KEY: u64 = u64::MAX;
const FINGER: f32 = 44.0;
const SCRIPT_INTERVAL: Duration = Duration::from_millis(2_500);

fn text_color() -> Rgba {
    light_dark(Rgba::hex(0x0f172a), Rgba::hex(0xe2e8f0))()
}

fn muted_color() -> Rgba {
    light_dark(Rgba::hex(0x64748b), Rgba::hex(0x94a3b8))()
}

fn bubble_color() -> Rgba {
    light_dark(Rgba::hex(0xe9eef4), Rgba::hex(0x1e293b))()
}

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let count = arguments.option("--count").unwrap_or(2_000);
    let options = arguments.finish(USAGE);
    let is_scripted = options.auto;
    let config = Config {
        title: "Aratu: chat".into(),
        size: (420.0, 760.0),
        dark_background: Some(DARK_BACKGROUND),
        ..Config::default()
    };
    options.run(config, move || {
        let conversation = Conversation::new(count);
        if is_scripted {
            script::every(SCRIPT_INTERVAL, move |step| {
                conversation.send(&format!("Message {}", step + 1));
            });
        }
        screen(conversation)
    })
}

fn screen(conversation: Conversation) -> Element {
    let position = signal(f64::INFINITY);
    let is_near_start = signal(false);
    effect(move || {
        if is_near_start.get() {
            conversation.load_older();
        }
    });
    column()
        .fill()
        .padding_edges(|| Insets {
            top: 0.0,
            ..safe_area()
        })
        .child(header(conversation))
        .child(messages(conversation, position, is_near_start))
        .child(composer(conversation, position))
}

fn header(conversation: Conversation) -> Element {
    let status = move || {
        let is_answering = conversation.is_answering.get();
        if is_answering { "typing…" } else { "online" }.to_owned()
    };
    column()
        .align(Align::Center)
        .gap(1.0)
        .shrink(0.0)
        .padding_edges(|| Insets::top(safe_area().top + 8.0) + Insets::bottom(8.0))
        .border_edges(Insets::bottom(1.0), bubble_color)
        .child(
            text("Marina")
                .font_size(17.0)
                .bold()
                .color(text_color)
                .accessibility_role(Role::Header),
        )
        .child(text(status).font_size(13.0).color(muted_color))
}

fn messages(
    conversation: Conversation,
    position: Signal<f64>,
    is_near_start: Signal<bool>,
) -> Element {
    let Conversation {
        messages,
        is_answering,
        ..
    } = conversation;
    let count = move || messages.with(Vec::len) + usize::from(is_answering.get());
    let key = move |index: usize| {
        messages.with(|messages| messages.get(index).map_or(TYPING_KEY, |message| message.id))
    };
    let is_near_end = signal(true);
    let lines = measured_list(count, USUAL_HEIGHT, move |index| line(conversation, index))
        .keys(key)
        .stick_to_end()
        .keyboard_dismiss(KeyboardDismiss::Interactive)
        .position(position)
        .near_start(LOAD_OLDER_WITHIN, is_near_start)
        .near_end(NEAR_THE_END, is_near_end)
        .fill();
    let down = show(move || !is_near_end.get(), move || down_button(position));
    column()
        .flex(1.0)
        .child(lines)
        .child(down.absolute().right(14.0).bottom(12.0))
}

fn down_button(position: Signal<f64>) -> Element {
    row()
        .min_width(FINGER)
        .min_height(FINGER)
        .center()
        .radius(FINGER)
        .background(light_dark(Rgba::WHITE, Rgba::hex(0x263449)))
        .shadow(Shadow {
            color: Rgba::new(0, 0, 0, 50),
            blur: 12.0,
            offset: [0.0, 3.0],
            ..Shadow::default()
        })
        .transition(Transition::fade().offset([0.0, 12.0]).spring(SPRING))
        .accessibility_role(Role::Button)
        .accessibility_label("Last message")
        .on_tap(move || position.set(f64::INFINITY))
        .child(icon(DOWN).font_size(20.0).color(muted_color))
}

fn line(conversation: Conversation, index: Signal<usize>) -> Element {
    let message = memo(move || {
        let message = conversation
            .messages
            .with(|messages| messages.get(index.get()).cloned());
        message.unwrap_or_else(|| Message {
            words: "…".into(),
            ..Message::default()
        })
    });
    let is_mine = move || message.with(|message| message.is_mine);
    let words = text(move || message.with(|message| message.words.clone()))
        .font_size(16.0)
        .line_height(22.0)
        .color(move || if is_mine() { Rgba::WHITE } else { text_color() });
    let bubble = column()
        .shrink(1.0)
        .padding_edges(Insets::vertical(8.0) + Insets::horizontal(13.0))
        .radius(18.0)
        .background(move || if is_mine() { ACCENT } else { bubble_color() })
        .on_long_press(move || conversation.delete(message.with(|message| message.id)))
        .child(words);
    let room = |is_hidden: Box<dyn Fn() -> bool>| row().grow(1.0).min_width(56.0).hidden(is_hidden);
    row()
        .padding_edges(Insets::vertical(3.0) + Insets::horizontal(12.0))
        .animate_layout(SPRING)
        .transition(Transition::fade().offset([0.0, 16.0]).spring(SPRING))
        .child(room(Box::new(move || !is_mine())))
        .child(bubble)
        .child(room(Box::new(is_mine)))
}

fn composer(conversation: Conversation, position: Signal<f64>) -> Element {
    let draft = saved("draft", String::new());
    let selection = signal(Selection::default());
    let picks_emoji = signal(false);
    let is_empty = move || draft.with(|draft| draft.trim().is_empty());
    let send = move || {
        if is_empty() {
            return;
        }
        batch(|| {
            conversation.send(draft.get().trim());
            draft.set(String::new());
            position.set(f64::INFINITY);
        });
    };
    let toggle = row()
        .min_width(FINGER)
        .min_height(FINGER)
        .center()
        .accessibility_role(Role::Button)
        .accessibility_label(move || {
            let label = if picks_emoji.get() {
                "Keyboard"
            } else {
                "Emoji"
            };
            label.to_owned()
        })
        .on_tap(move || emoji::toggle(picks_emoji))
        .child(icon(SMILE).font_size(26.0).color(muted_color));
    let field = text_area(draft)
        .selection(selection)
        .placeholder("Message")
        .font_size(16.0)
        .line_height(22.0)
        .max_lines(5)
        .color(text_color)
        .tint(ACCENT)
        .flex(1.0)
        .align_self(Align::Stretch)
        .padding_edges(Insets::vertical(11.0) + Insets::horizontal(14.0))
        .radius(FINGER / 2.0)
        .background(bubble_color);
    let button = row()
        .min_width(FINGER)
        .min_height(FINGER)
        .center()
        .radius(FINGER)
        .background(ACCENT)
        .opacity(move || if is_empty() { 0.4 } else { 1.0 })
        .accessibility_role(Role::Button)
        .accessibility_label("Send")
        .accessibility_disabled(is_empty)
        .on_tap(send)
        .child(icon(SEND).font_size(20.0).color(Rgba::WHITE));
    let line = row()
        .shrink(1.0)
        .align(Align::End)
        .gap(4.0)
        .padding(6.0)
        .child(toggle)
        .child(field)
        .child(button);
    let picks = move || picks_emoji.get();
    column()
        .shrink(1.0)
        .child(show(picks, move || emoji::bar(draft, selection)))
        .child(line)
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
