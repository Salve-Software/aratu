//! A form at the bottom of the screen, two text inputs and a button, under the list of what was
//! sent; on iOS it rises above the keyboard.

use std::io::Write;
use std::process::ExitCode;

use aratu_shell::Config;
use aratu_ui::{
    Element, Insets, Rgba, Signal, column, row, safe_area, scroll, signal, text, text_input,
};

const BACKGROUND: Rgba = Rgba::hex(0xf1f5f9);
const FIELD: Rgba = Rgba::WHITE;
const BORDER: Rgba = Rgba::hex(0xcbd5e1);
const INK: Rgba = Rgba::hex(0x0f172a);
const MUTED: Rgba = Rgba::hex(0x64748b);
const ACCENT: Rgba = Rgba::hex(0x2563eb);
const PRESSED: Rgba = Rgba::hex(0x1d4ed8);

fn field(value: Signal<String>, placeholder: &str, send: impl Fn() + 'static) -> Element {
    text_input(value)
        .placeholder(placeholder)
        .font_size(16.0)
        .color(INK)
        .padding(12.0)
        .radius(10.0)
        .border(1.0, BORDER)
        .background(FIELD)
        .on_submit(move |_| send())
}

const USAGE: &str = "\
usage: form [options]

  --auto           write the message field without input, a character a frame
  --frames N       stop after N frames and print a report
  --json           print the report as one line of JSON";

/// What `--auto` types, over and over.
const TYPED: &str = "The crab scuttles sideways across the mangrove roots at low tide. ";

fn button(label: &str, send: impl FnMut() + 'static) -> Element {
    let pressed = signal(false);
    row()
        .padding(12.0)
        .radius(10.0)
        .background(move || if pressed.get() { PRESSED } else { ACCENT })
        .center()
        .on_press(move |down| pressed.set(down))
        .on_tap(send)
        .child(text(label).font_size(16.0).bold().color(Rgba::WHITE))
}

fn screen(message: Signal<String>) -> Element {
    let name = signal(String::new());
    let sent = signal(Vec::<(String, String)>::new());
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
        .background(BACKGROUND)
        .child(
            text("Write to the crab 🦀")
                .font_size(24.0)
                .bold()
                .color(INK),
        )
        .child(
            text(move || format!("{} sent", sent.with(Vec::len)))
                .font_size(13.0)
                .color(MUTED),
        )
        .child(scroll().grow(1.0).shrink(1.0).gap(6.0).each(
            move || sent.get().into_iter().enumerate().collect::<Vec<_>>(),
            |(at, _)| *at,
            |(_, (who, what))| {
                column()
                    .padding(10.0)
                    .radius(8.0)
                    .background(FIELD)
                    .child(text(who).font_size(14.0).bold().color(INK))
                    .child(text(what).font_size(14.0).color(INK))
            },
        ))
        .child(field(name, "Your name", send))
        .child(
            row()
                .gap(8.0)
                .child(field(message, "A message", send).grow(1.0).shrink(1.0))
                .child(button("Send", send)),
        )
}

struct Args {
    auto: bool,
    frames: Option<u64>,
    json: bool,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args {
        auto: false,
        frames: None,
        json: false,
    };
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--auto" => parsed.auto = true,
            "--json" => parsed.json = true,
            "--frames" => {
                let value = args.next().ok_or("--frames needs a value")?;
                let frames = value
                    .parse()
                    .map_err(|_| format!("--frames expects a number, got {value:?}"))?;
                parsed.frames = Some(frames);
            }
            "--help" | "-h" => return Err(String::new()),
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(parsed)
}

fn announce_first_frame() {
    println!("first-frame");
    let _ = std::io::stdout().flush();
}

fn main() -> ExitCode {
    let args = match parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            if !problem.is_empty() {
                eprintln!("form: {problem}\n");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let config = Config {
        title: "Aratu: form".into(),
        size: (420.0, 640.0),
        background: BACKGROUND,
        max_frames: args.frames,
        on_first_frame: args.frames.map(|_| announce_first_frame as fn()),
        ..Config::default()
    };
    let message = signal(String::new());
    let auto = args.auto;
    let mut typed = TYPED.chars().cycle();
    let typing = move |_| {
        if auto {
            let next = typed.next().unwrap_or(' ');
            message.update(|text| {
                if text.len() >= TYPED.len() / 2 {
                    text.clear();
                }
                text.push(next);
            });
        }
        auto
    };
    match aratu_ui::run_with(config, move || screen(message), typing) {
        Ok(report) => {
            if args.frames.is_some() {
                if args.json {
                    println!("{}", report.to_json());
                } else {
                    println!("{report}");
                }
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("form: {error}");
            ExitCode::FAILURE
        }
    }
}
