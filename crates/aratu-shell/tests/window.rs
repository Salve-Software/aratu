//! A window of the Mac's, driven by events of its own: run with `-- --ignored`, as it takes the keys.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    let asked = std::env::args().any(|argument| argument.ends_with("ignored"));
    if asked {
        mac::events_reach_the_app();
    }
    let how = if asked { "ok" } else { "ignored" };
    println!("test events_reach_the_app ... {how}");
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::rc::Rc;

    use aratu_shell::{
        App, Autofill, Capitalize, Config, Cx, EditState, Input, Key, Keyboard, Pointer, ReturnKey,
        TextInput, Tick,
    };
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
    use objc2_foundation::{NSPoint, NSSize, NSString};

    const FRAMES: u64 = 40;

    fn app() -> objc2::rc::Retained<NSApplication> {
        NSApplication::sharedApplication(MainThreadMarker::new().expect("the main thread"))
    }

    fn post(event: Option<objc2::rc::Retained<NSEvent>>) {
        app().postEvent_atStart(&event.expect("an event"), false);
    }

    fn window_number() -> isize {
        let windows = app().windows();
        windows.firstObject().expect("a window").windowNumber()
    }

    fn press(code: u16, text: &str, held: NSEventModifierFlags) {
        let text = NSString::from_str(text);
        post(NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown,
            NSPoint::ZERO,
            held,
            0.0,
            window_number(),
            None,
            &text,
            &text,
            false,
            code,
        ));
    }

    fn click(kind: NSEventType, x: f64, y: f64) {
        post(NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind,
            NSPoint::new(x, y),
            NSEventModifierFlags::empty(),
            0.0,
            window_number(),
            None,
            0,
            1,
            1.0,
        ));
    }

    fn near([x, y]: [f32; 2]) -> bool {
        (x - 30.0).abs() < 1.0 && (y - 20.0).abs() < 1.0
    }

    fn content_size() -> [f64; 2] {
        let windows = app().windows();
        let content = windows.firstObject().expect("a window").contentView();
        let size = content.expect("a view").frame().size;
        [size.width, size.height]
    }

    fn resize(width: f64, height: f64) {
        let windows = app().windows();
        let window = windows.firstObject().expect("a window");
        window.setContentSize(NSSize::new(width, height));
    }

    // AppKit counts from the first move, which has to be one: it is not where the button went down.
    fn drag_corner(from: [f64; 2], to: [f64; 2]) {
        click(NSEventType::LeftMouseDown, from[0], from[1]);
        click(NSEventType::LeftMouseDragged, from[0] - 1.0, from[1]);
        click(NSEventType::LeftMouseDragged, to[0], to[1]);
        click(NSEventType::LeftMouseUp, to[0], to[1]);
    }

    #[derive(Default)]
    struct Heard {
        inputs: Vec<Input>,
        sizes: Vec<[f64; 2]>,
    }

    struct Listener(Rc<RefCell<Heard>>);

    fn field(text: &str) -> TextInput {
        TextInput {
            node: 0,
            number: None,
            autofill: Autofill::Off,
            caret: [10.0, 20.0, 1.0, 16.0],
            frame: [10.0, 20.0, 100.0, 16.0],
            size: 16.0,
            state: EditState {
                text: text.into(),
                anchor: text.len(),
                cursor: text.len(),
                composing: None,
            },
            keyboard: Keyboard::Text,
            button: None,
            capitalize: Capitalize::Sentences,
            return_key: ReturnKey::Return,
            autocorrect: true,
            secure: false,
            multiline: false,
            read_only: false,
            styled: None,
            menu: None,
            loupe: None,
        }
    }

    impl App for Listener {
        fn start(&mut self, _: &mut Cx) {}

        fn input(&mut self, _: &mut Cx, input: Input) {
            self.0.borrow_mut().inputs.push(input);
        }

        fn frame(&mut self, cx: &mut Cx, tick: Tick) -> bool {
            let none = NSEventModifierFlags::empty();
            if [1, 28, 34].contains(&tick.frame) {
                self.0.borrow_mut().sizes.push(content_size());
            }
            match tick.frame {
                2 => press(0, "a", none),
                4 => press(36, "\r", none),
                6 => press(8, "c", NSEventModifierFlags::Command),
                8 => click(NSEventType::LeftMouseDown, 30.0, 180.0),
                9 => click(NSEventType::LeftMouseUp, 30.0, 180.0),
                12 => cx.set_text_input(Some(field("caf"))),
                14 => press(0, "a", none),
                16 => press(123, "\u{f702}", NSEventModifierFlags::Shift),
                18 => cx.set_text_input(None),
                20 => press(1, "s", none),
                24 => resize(320.0, 240.0),
                30 => drag_corner([319.0, 1.0], [200.0, 120.0]),
                _ => {}
            }
            true
        }
    }

    pub(crate) fn events_reach_the_app() {
        let heard = Rc::new(RefCell::new(Heard::default()));
        let config = Config {
            title: "Window test".into(),
            size: (300.0, 200.0),
            min_size: Some((310.0, 150.0)),
            max_frames: Some(FRAMES),
            ..Config::default()
        };
        let report = aratu_shell::run(config, Listener(Rc::clone(&heard))).expect("a window");
        assert_eq!(report.frames, FRAMES as usize);

        let Heard {
            inputs: heard,
            sizes,
        } = &*heard.borrow();
        assert_eq!(sizes[..], [[310.0, 200.0], [320.0, 240.0], [310.0, 150.0]]);
        let keys = heard.iter().filter_map(|input| match input {
            Input::Text(text) => Some(format!("types {text}")),
            Input::Key { key, modifiers } => Some(match (key, modifiers.command) {
                (Key::Character(letter), true) => format!("command {letter}"),
                (key, _) => format!("{key:?}"),
            }),
            _ => None,
        });
        let expected = [
            "types a",
            "Enter",
            "command c",
            "types a",
            "Left",
            "types s",
        ];
        assert_eq!(keys.collect::<Vec<_>>(), expected);

        let clicks = heard.iter().filter_map(|input| match *input {
            Input::Down { x, y, pointer } => Some(("down", near([x, y]), pointer)),
            Input::Up { x, y, pointer } => Some(("up", near([x, y]), pointer)),
            _ => None,
        });
        let expected = ["down", "up"].map(|which| (which, true, Pointer::Mouse));
        assert_eq!(clicks.collect::<Vec<_>>(), expected, "{heard:?}");
        assert!(heard.contains(&Input::Resize), "the window grew");
    }
}
