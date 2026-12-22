//! A form of two text inputs at the bottom, under the list of what was sent.

use aratu_ui::{
    Appearance, Element, Insets, Rgba, Signal, appearance, column, row, safe_area, saved, scroll,
    signal, text, text_input,
};

/// The form's colors in one appearance.
struct Palette {
    background: Rgba,
    field: Rgba,
    border: Rgba,
    ink: Rgba,
    muted: Rgba,
    accent: Rgba,
    pressed: Rgba,
}

const LIGHT: Palette = Palette {
    background: Rgba::hex(0xf1f5f9),
    field: Rgba::WHITE,
    border: Rgba::hex(0xcbd5e1),
    ink: Rgba::hex(0x0f172a),
    muted: Rgba::hex(0x64748b),
    accent: Rgba::hex(0x2563eb),
    pressed: Rgba::hex(0x1d4ed8),
};

const DARK: Palette = Palette {
    background: Rgba::hex(0x0f172a),
    field: Rgba::hex(0x1e293b),
    border: Rgba::hex(0x334155),
    ink: Rgba::hex(0xf1f5f9),
    muted: Rgba::hex(0x94a3b8),
    accent: Rgba::hex(0x3b82f6),
    pressed: Rgba::hex(0x2563eb),
};

pub const BACKGROUND: Rgba = LIGHT.background;
pub const DARK_BACKGROUND: Rgba = DARK.background;

/// The colors of the appearance the system is in; whatever reads them follows it.
fn palette() -> &'static Palette {
    match appearance() {
        Appearance::Light => &LIGHT,
        Appearance::Dark => &DARK,
    }
}

fn field(value: Signal<String>, placeholder: &str, send: impl Fn() + 'static) -> Element {
    text_input(value)
        .placeholder(placeholder)
        .font_size(16.0)
        .color(|| palette().ink)
        .tint(LIGHT.accent)
        .padding(12.0)
        .radius(10.0)
        .border(1.0, || palette().border)
        .background(|| palette().field)
        .on_submit(move |_| send())
}

fn button(label: &str, send: impl FnMut() + 'static) -> Element {
    let pressed = signal(false);
    row()
        .padding(12.0)
        .radius(10.0)
        .background(move || match pressed.get() {
            true => palette().pressed,
            false => palette().accent,
        })
        .center()
        .on_press(move |down| pressed.set(down))
        .on_tap(send)
        .child(text(label).font_size(16.0).bold().color(Rgba::WHITE))
}

/// The form, with what is written in it kept if the system ends the app while it is out of sight.
pub fn screen(message: Signal<String>) -> Element {
    let name = saved("form.name", "");
    let sent = signal(Vec::<(String, String)>::new());
    let writing = signal(false);
    let send = move || {
        let (who, what) = (name.get(), message.get());
        if who.trim().is_empty() && what.trim().is_empty() {
            return;
        }
        sent.update(|sent| sent.push((who, what)));
        message.set(String::new());
    };
    column()
        .fill()
        .padding_edges(|| safe_area() + Insets::all(24.0))
        .gap(12.0)
        .background(|| palette().background)
        .child(
            text("Write to the crab 🦀")
                .font_size(24.0)
                .bold()
                .color(|| palette().ink),
        )
        .child(
            text(move || format!("{} sent", sent.with(Vec::len)))
                .font_size(13.0)
                .color(|| palette().muted),
        )
        .child(scroll().grow(1.0).shrink(1.0).gap(6.0).each(
            move || sent.get().into_iter().enumerate().collect::<Vec<_>>(),
            |(at, _)| *at,
            |(_, (who, what))| {
                column()
                    .padding(10.0)
                    .radius(8.0)
                    .background(|| palette().field)
                    .child(text(who).font_size(14.0).bold().color(|| palette().ink))
                    .child(text(what).font_size(14.0).color(|| palette().ink))
            },
        ))
        .child(field(name, "Your name", move || writing.set(true)))
        .child(
            row()
                .gap(8.0)
                .child(
                    field(message, "A message", send)
                        .focused(writing)
                        .grow(1.0)
                        .shrink(1.0),
                )
                .child(button("Send", send)),
        )
}

/// The entry point the `NativeActivity` glue calls, on a thread of its own.
#[cfg(target_os = "android")]
#[expect(
    unsafe_code,
    reason = "the glue finds the entry point by its exported name"
)]
#[unsafe(no_mangle)]
fn android_main(activity: aratu_shell::AndroidApp) {
    aratu_shell::set_activity(activity);
    let config = aratu_shell::Config {
        background: BACKGROUND,
        dark_background: Some(DARK_BACKGROUND),
        ..aratu_shell::Config::default()
    };
    if let Err(error) = aratu_ui::run(config, || screen(saved("form.message", ""))) {
        eprintln!("form: {error}");
    }
}
