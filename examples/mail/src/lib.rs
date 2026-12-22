//! An inbox of three screens in a stack: the list, a message and the answer to it.

mod content;
mod script;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use aratu_ui::{
    Element, Icon, Insets, Rgba, Role, Signal, Stack, column, icon, list, provide, row, safe_area,
    scroll, signal, stack, text, text_area,
};

pub use script::Script;

pub const BACKGROUND: Rgba = Rgba::WHITE;
const BAR: Rgba = Rgba::hex(0xf8fafc);
const LINE: Rgba = Rgba::hex(0xe2e8f0);
const HELD: Rgba = Rgba::hex(0xe2e8f0);
const INK: Rgba = Rgba::hex(0x0f172a);
const BODY: Rgba = Rgba::hex(0x334155);
const MUTED: Rgba = Rgba::hex(0x64748b);
const ACCENT: Rgba = Rgba::hex(0x2563eb);
const PRESSED: Rgba = Rgba::hex(0x1d4ed8);
const FACES: [Rgba; 6] = [
    Rgba::hex(0xdc2626),
    Rgba::hex(0xd97706),
    Rgba::hex(0x059669),
    Rgba::hex(0x0891b2),
    Rgba::hex(0x7c3aed),
    Rgba::hex(0xdb2777),
];

const BACK: Icon = Icon::new(include_str!("../icons/back.svg"));
const FLAG: Icon = Icon::new(include_str!("../icons/flag.svg"));
const FLAGGED: Icon = Icon::new(include_str!("../icons/flagged.svg"));
const REPLY: Icon = Icon::new(include_str!("../icons/reply.svg"));

pub const MESSAGES: usize = 1_000;
const ROW: f32 = 88.0;
const FACE: f32 = 44.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Inbox,
    Message(usize),
    Answer(usize),
}

pub type Nav = Stack<Screen>;

/// The messages opened and flagged so far, and how far down the inbox is.
#[derive(Clone, Copy)]
struct Shared {
    opened: Signal<HashSet<usize>>,
    flagged: Signal<HashSet<usize>>,
    scrolled: Signal<f64>,
}

fn bar(leading: Element, trailing: Element) -> Element {
    column()
        .background(BAR)
        .padding_edges(|| Insets {
            bottom: 0.0,
            ..safe_area()
        })
        .child(
            row()
                .height(48.0)
                .padding(8.0)
                .center()
                .child(leading)
                .child(row().grow(1.0))
                .child(trailing),
        )
        .child(row().height(1.0).background(LINE))
}

/// Something to tap, in the accent's color while `lit` and muted otherwise.
fn button(
    shows: impl IntoIterator<Item = Element>,
    lit: impl Fn() -> bool + Copy + 'static,
    go: impl FnMut() + 'static,
) -> Element {
    let held = signal(false);
    let color = move || match (held.get(), lit()) {
        (true, _) => PRESSED,
        (false, true) => ACCENT,
        (false, false) => MUTED,
    };
    row()
        .padding(8.0)
        .center()
        .on_press(move |down| held.set(down))
        .on_tap(go)
        .children(shows.into_iter().map(|shown| shown.color(color)))
}

fn link(label: &str) -> Element {
    text(label).font_size(17.0)
}

/// `points` in from the left and right of what the system leaves.
fn sides(points: f32) -> Insets {
    Insets {
        left: safe_area().left + points,
        right: safe_area().right + points,
        ..Insets::default()
    }
}

fn face(index: impl Fn() -> usize + Copy + 'static) -> Element {
    row()
        .size(FACE, FACE)
        .radius(FACE / 2.0)
        .background(move || FACES[index() % FACES.len()])
        .center()
        .child(
            text(move || content::initials(index()))
                .font_size(16.0)
                .bold()
                .color(Rgba::WHITE),
        )
}

fn entry(nav: Nav, opened: Signal<HashSet<usize>>, index: Signal<usize>) -> Element {
    let held = signal(false);
    let unread = move || !opened.with(|opened| opened.contains(&index.get()));
    column()
        .height(ROW)
        .background(move || if held.get() { HELD } else { BACKGROUND })
        .on_press(move |down| held.set(down))
        .on_long_press(move || {
            let index = index.get_untracked();
            opened.update(|opened| {
                if !opened.remove(&index) {
                    opened.insert(index);
                }
            });
        })
        .on_tap(move || {
            let index = index.get_untracked();
            opened.update(|opened| {
                opened.insert(index);
            });
            nav.push(Screen::Message(index));
        })
        .child(
            row()
                .grow(1.0)
                .gap(12.0)
                .padding_edges(|| {
                    sides(12.0)
                        + Insets {
                            top: 12.0,
                            bottom: 12.0,
                            ..Insets::default()
                        }
                })
                .child(face(move || index.get()))
                .child(
                    column()
                        .grow(1.0)
                        .shrink(1.0)
                        .gap(2.0)
                        .child(
                            row()
                                .gap(6.0)
                                .center()
                                .child(
                                    row()
                                        .size(8.0, 8.0)
                                        .radius(4.0)
                                        .background(ACCENT)
                                        .hidden(move || !unread()),
                                )
                                .child(
                                    text(move || content::sender(index.get()).to_owned())
                                        .font_size(16.0)
                                        .bold()
                                        .color(INK),
                                )
                                .child(row().grow(1.0))
                                .child(
                                    text(move || content::time(index.get()).to_owned())
                                        .font_size(13.0)
                                        .color(MUTED),
                                ),
                        )
                        .child(
                            text(move || content::subject(index.get()).to_owned())
                                .font_size(14.0)
                                .max_lines(1)
                                .color(INK),
                        )
                        .child(
                            text(move || content::preview(index.get()).to_owned())
                                .font_size(14.0)
                                .max_lines(1)
                                .color(MUTED),
                        ),
                ),
        )
        .child(row().height(1.0).background(LINE))
}

fn inbox(nav: Nav) -> Element {
    let Shared {
        opened, scrolled, ..
    } = *aratu_ui::context().expect("the app provides it");
    let unread = move || MESSAGES - opened.with(HashSet::len);
    column()
        .fill()
        .background(BACKGROUND)
        .child(
            column()
                .background(BAR)
                .padding_edges(|| {
                    sides(16.0)
                        + Insets {
                            top: safe_area().top + 16.0,
                            bottom: 12.0,
                            ..Insets::default()
                        }
                })
                .gap(2.0)
                .child(
                    text("Inbox")
                        .font_size(32.0)
                        .bold()
                        .color(INK)
                        .accessibility_role(Role::Header),
                )
                .child(
                    text(move || format!("{} unread", unread()))
                        .font_size(14.0)
                        .color(MUTED),
                ),
        )
        .child(row().height(1.0).background(LINE))
        .child(
            list(MESSAGES, ROW, move |index| entry(nav, opened, index))
                .grow(1.0)
                .shrink(1.0)
                .position(scrolled)
                .scroll_indicator(MUTED),
        )
}

fn message(nav: Nav, index: usize) -> Element {
    let leave = move || {
        nav.pop();
    };
    let back = button([icon(BACK), link("Inbox")], || true, leave).accessibility_label("Back");
    let Shared { flagged, .. } = *aratu_ui::context().expect("the app provides it");
    let is_flagged = move || flagged.with(|flagged| flagged.contains(&index));
    let flag = icon(move || if is_flagged() { FLAGGED } else { FLAG });
    let flag = button([flag], is_flagged, move || {
        flagged.update(|flagged| {
            if !flagged.remove(&index) {
                flagged.insert(index);
            }
        });
    });
    let reply = button(
        [icon(REPLY)],
        || true,
        move || nav.push(Screen::Answer(index)),
    );
    let answer = row()
        .gap(4.0)
        .child(
            flag.accessibility_label("Flag")
                .accessibility_checked(is_flagged),
        )
        .child(reply.accessibility_label("Reply"));
    let paragraphs = content::body(index).map(|paragraph| {
        text(paragraph)
            .font_size(17.0)
            .line_height(25.0)
            .color(BODY)
            .selectable()
            .tint(ACCENT)
    });
    column()
        .fill()
        .background(BACKGROUND)
        .child(bar(back, answer))
        .child(
            scroll()
                .grow(1.0)
                .shrink(1.0)
                .scroll_indicator(MUTED)
                .padding_edges(|| {
                    Insets::all(20.0)
                        + Insets {
                            top: 0.0,
                            ..safe_area()
                        }
                })
                .gap(16.0)
                .child(
                    text(content::subject(index))
                        .font_size(26.0)
                        .bold()
                        .color(INK)
                        .accessibility_role(Role::Header),
                )
                .child(
                    row()
                        .gap(12.0)
                        .center()
                        .child(face(move || index))
                        .child(
                            column()
                                .grow(1.0)
                                .child(
                                    text(content::sender(index))
                                        .font_size(16.0)
                                        .bold()
                                        .color(INK),
                                )
                                .child(text("to me").font_size(14.0).color(MUTED)),
                        )
                        .child(text(content::time(index)).font_size(13.0).color(MUTED)),
                )
                .children(paragraphs),
        )
}

fn answer(nav: Nav, index: usize) -> Element {
    let written = signal(String::new());
    let leave = move || {
        nav.pop();
    };
    let empty = move || written.with(|written| written.trim().is_empty());
    let send = button(
        [link("Send")],
        move || !empty(),
        move || {
            if !empty() {
                leave();
            }
        },
    )
    .accessibility_disabled(empty);
    let field = text_area(written)
        .focused(signal(true))
        .placeholder("Your answer")
        .font_size(17.0)
        .line_height(24.0)
        .color(INK)
        .tint(ACCENT)
        .min_lines(4)
        .padding(12.0)
        .radius(10.0)
        .border(1.0, LINE)
        .background(BAR)
        .on_submit(move |_| leave());
    column()
        .fill()
        .background(BACKGROUND)
        .child(bar(button([link("Cancel")], || true, leave), send))
        .child(
            scroll()
                .grow(1.0)
                .padding_edges(|| {
                    sides(20.0)
                        + Insets {
                            top: 20.0,
                            bottom: 20.0 + safe_area().bottom,
                            ..Insets::default()
                        }
                })
                .gap(12.0)
                .child(
                    text(format!("To {}", content::sender(index)))
                        .font_size(15.0)
                        .color(MUTED),
                )
                .child(
                    text(format!("Re: {}", content::subject(index)))
                        .font_size(20.0)
                        .bold()
                        .color(INK)
                        .accessibility_role(Role::Header),
                )
                .child(field)
                .child(quote(index)),
        )
}

/// The message an answer is to, which can be copied from.
fn quote(index: usize) -> Element {
    let paragraphs = content::body(index).map(|paragraph| {
        text(paragraph)
            .font_size(15.0)
            .line_height(22.0)
            .color(MUTED)
            .selectable()
            .tint(ACCENT)
    });
    column()
        .gap(10.0)
        .padding_edges(|| Insets {
            top: 8.0,
            ..Insets::default()
        })
        .child(
            text(format!("{} wrote:", content::sender(index)))
                .font_size(15.0)
                .color(MUTED),
        )
        .children(paragraphs)
}

/// The app, with its screens in `nav` and how far the inbox has scrolled in `scrolled`.
pub fn app(nav: Nav, scrolled: Signal<f64>) -> Element {
    let (opened, flagged) = (signal(HashSet::new()), signal(HashSet::new()));
    provide(Shared {
        opened,
        flagged,
        scrolled,
    });
    stack(nav, move |screen| match screen {
        Screen::Inbox => inbox(nav),
        Screen::Message(index) => message(nav, index),
        Screen::Answer(index) => answer(nav, index),
    })
}

aratu_shell::android_main!(|| {
    let config = aratu_shell::Config {
        background: BACKGROUND,
        ..aratu_shell::Config::default()
    };
    let script = option_env!("ARATU_SCRIPT").map(str::parse::<Script>);
    let root = move || {
        let (nav, scrolled) = (Stack::new(Screen::Inbox), signal(0.0));
        if let Some(Ok(script)) = script {
            script.start(nav, scrolled);
        }
        app(nav, scrolled)
    };
    aratu_ui::run(config, root)
});
