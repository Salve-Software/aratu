//! A form with two text inputs, below the list of the messages sent.

use aratu::{
    Appearance, Config, Element, Error, Insets, Rgba, Signal, Tick, appearance, column, row,
    safe_area, saved, scroll, signal, text, text_input,
};
use support::Arguments;

const TYPED_TEXT: &str = "The crab scuttles sideways across the mangrove roots at low tide. ";

struct Palette {
    background: Rgba,
    field: Rgba,
    border: Rgba,
    text: Rgba,
    muted: Rgba,
    accent: Rgba,
    pressed: Rgba,
}

const LIGHT: Palette = Palette {
    background: Rgba::hex(0xf1f5f9),
    field: Rgba::WHITE,
    border: Rgba::hex(0xcbd5e1),
    text: Rgba::hex(0x0f172a),
    muted: Rgba::hex(0x64748b),
    accent: Rgba::hex(0x2563eb),
    pressed: Rgba::hex(0x1d4ed8),
};

const DARK: Palette = Palette {
    background: Rgba::hex(0x0f172a),
    field: Rgba::hex(0x1e293b),
    border: Rgba::hex(0x334155),
    text: Rgba::hex(0xf1f5f9),
    muted: Rgba::hex(0x94a3b8),
    accent: Rgba::hex(0x3b82f6),
    pressed: Rgba::hex(0x2563eb),
};

fn palette() -> &'static Palette {
    match appearance() {
        Appearance::Light => &LIGHT,
        Appearance::Dark => &DARK,
    }
}

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let config = Config {
        title: "Aratu: form".into(),
        size: (420.0, 640.0),
        background: LIGHT.background,
        dark_background: Some(DARK.background),
        ..Config::default()
    };
    if options.auto {
        let message = signal(String::new());
        options.run_with(config, move || screen(message), type_repeatedly(message))
    } else {
        options.run(config, || screen(saved("form.message", String::new())))
    }
}

fn type_repeatedly(message: Signal<String>) -> impl FnMut(Tick) -> bool {
    let mut characters = TYPED_TEXT.chars().cycle();
    move |_| {
        message.update(|text| {
            if text.len() >= TYPED_TEXT.len() / 2 {
                text.clear();
            }
            text.extend(characters.next());
        });
        true
    }
}

fn field(value: Signal<String>, placeholder: &str, on_submit: impl Fn() + 'static) -> Element {
    text_input(value)
        .placeholder(placeholder)
        .font_size(16.0)
        .color(|| palette().text)
        .tint(LIGHT.accent)
        .padding(12.0)
        .radius(10.0)
        .border(1.0, || palette().border)
        .background(|| palette().field)
        .on_submit(move |_| on_submit())
}

fn button(label: &str, on_tap: impl FnMut() + 'static) -> Element {
    let is_pressed = signal(false);
    row()
        .padding(12.0)
        .radius(10.0)
        .background(move || {
            if is_pressed.get() {
                palette().pressed
            } else {
                palette().accent
            }
        })
        .center()
        .on_press(move |pressed| is_pressed.set(pressed))
        .on_tap(on_tap)
        .child(text(label).font_size(16.0).bold().color(Rgba::WHITE))
}

fn sent_message(author: String, message: String) -> Element {
    column()
        .padding(10.0)
        .radius(8.0)
        .background(|| palette().field)
        .child(text(author).font_size(14.0).bold().color(|| palette().text))
        .child(text(message).font_size(14.0).color(|| palette().text))
}

fn sent_messages(messages: Signal<Vec<(String, String)>>) -> Element {
    column().grow(1.0).gap(6.0).each_value(
        move || messages.get().into_iter().enumerate().collect(),
        |(_, (author, message))| sent_message(author, message),
    )
}

fn screen(message: Signal<String>) -> Element {
    let name = saved("form.name", String::new());
    let messages = signal(Vec::new());
    let is_message_focused = signal(false);
    let send = move || {
        let is_empty = name.with(|name| name.trim().is_empty())
            && message.with(|message| message.trim().is_empty());
        if !is_empty {
            messages.update(|messages| messages.push((name.get(), message.get())));
            message.set(String::new());
        }
    };
    let title = text("Write to the crab 🦀")
        .font_size(24.0)
        .bold()
        .color(|| palette().text);
    let count = text(move || format!("{} sent", messages.with(Vec::len)))
        .font_size(13.0)
        .color(|| palette().muted);
    let name_field = field(name, "Your name", move || is_message_focused.set(true));
    let message_field = field(message, "A message", send)
        .focused(is_message_focused)
        .grow(1.0)
        .shrink(1.0);
    scroll()
        .fill()
        .stick_to_end()
        .padding_edges(|| safe_area() + Insets::all(24.0))
        .gap(12.0)
        .background(|| palette().background)
        .child(title)
        .child(count)
        .child(sent_messages(messages))
        .child(name_field)
        .child(
            row()
                .gap(8.0)
                .child(message_field)
                .child(button("Send", send)),
        )
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));

#[cfg(test)]
mod tests {
    use aratu::{Headless, Key, Modifiers};

    use super::*;

    #[test]
    fn a_message_is_sent_with_the_enter_key() {
        let mut app = Headless::new(400.0, 640.0, 1.0, || screen(signal(String::new())));
        app.tap("Your name");
        app.type_text("Ana");
        app.press_key(Key::Enter, Modifiers::default());
        app.type_text("Low tide at six");
        app.press_key(Key::Enter, Modifiers::default());
        app.settle();
        assert!(app.find("1 sent").is_some());
        assert!(app.find("Low tide at six").is_some());
    }

    #[test]
    fn the_last_message_that_was_sent_is_in_sight() {
        let mut app = Headless::launch(|| run(Arguments::from_script(None)));
        app.tap("Your name");
        app.type_text("Ana");
        app.press_key(Key::Enter, Modifiers::default());
        for tide in 1..=12 {
            app.type_text(&format!("Tide number {tide}"));
            app.press_key(Key::Enter, Modifiers::default());
        }
        app.settle();
        assert!(app.find("Tide number 12").is_some(), "{:?}", app.read());
    }

    #[test]
    fn an_empty_form_is_not_sent() {
        let mut app = Headless::new(400.0, 640.0, 1.0, || screen(signal(String::new())));
        app.tap("Send");
        app.settle();
        assert!(app.find("0 sent").is_some());
    }

    #[test]
    fn nothing_is_wrong_on_any_phone() {
        aratu::explorer::explore(|| run(Arguments::from_script(None)));
    }
}
