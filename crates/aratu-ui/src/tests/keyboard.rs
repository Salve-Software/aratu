use aratu_scene::{Rgba, Scene};
use aratu_shell::{Insets, Pointer};

use crate::host::{environment, flush, gestures, keyboard, testing};
use crate::{
    Element, KeyboardDismiss, PanAxis, Signal, column, horizontal_scroll, list, mount, row,
    safe_area, scroll, signal, text_input,
};

const FINGER: Pointer = Pointer::Touch(0);
const KEYBOARD: f32 = 300.0;

struct Chat {
    scene: Scene,
    now: f64,
    position: Signal<f64>,
    is_typing: Signal<bool>,
}

impl Chat {
    fn with(messages: Element, dismiss: KeyboardDismiss) -> Self {
        let (position, is_typing) = (signal(0.0), signal(true));
        let messages = messages.position(position).keyboard_dismiss(dismiss);
        let field = text_input(signal(String::new())).focused(is_typing);
        let root = column()
            .fill()
            .padding_edges(|| Insets::bottom(safe_area().bottom))
            .child(messages.flex(1.0))
            .child(field.height(50.0));
        let mut scene = Scene::new();
        mount(&mut scene, root, 400.0, 800.0, 1.0);
        environment::set_safe_area(Insets::bottom(KEYBOARD));
        let mut chat = Self {
            scene,
            now: 0.0,
            position,
            is_typing,
        };
        chat.show();
        chat
    }

    fn show(&mut self) {
        flush::flush(&mut self.scene, 400.0, 800.0, 1.0);
        self.now += 0.016;
    }

    fn press(&mut self, at: [f32; 2]) {
        gestures::finger_down(&mut self.scene, FINGER, at, self.now);
        self.show();
    }

    fn move_to(&mut self, at: [f32; 2]) {
        gestures::finger_move(FINGER, at, self.now);
        self.show();
    }

    fn reach(to: [f32; 2]) -> Option<f32> {
        keyboard::keyboard_reach(FINGER, to)
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        environment::set_safe_area(Insets::default());
    }
}

fn messages(count: usize) -> Element {
    list(count, 40.0, |_| row().background(Rgba::BLACK))
}

#[test]
fn a_finger_takes_hold_of_the_keyboard_at_the_end_of_what_it_scrolls() {
    for count in [200, 2] {
        let mut chat = Chat::with(messages(count), KeyboardDismiss::Interactive);
        assert_eq!(Chat::reach([200.0, 300.0]), None, "no finger yet");
        chat.press([200.0, 30.0]);
        assert_eq!(Chat::reach([200.0, 33.0]), None, "it may be a tap");
        assert_eq!(Chat::reach([260.0, 35.0]), None, "aside");
        let above_the_field = Some(50.0);
        assert_eq!(
            Chat::reach([200.0, 60.0]),
            above_the_field,
            "before it hears"
        );
        chat.move_to([200.0, 60.0]);
        assert_eq!(Chat::reach([200.0, 60.0]), above_the_field);
        chat.move_to([200.0, 500.0]);
        assert_eq!(Chat::reach([200.0, 500.0]), above_the_field);
        assert!(chat.is_typing.get(), "until it is let go");
        gestures::finger_up(&chat.scene, FINGER, [200.0, 500.0], chat.now);
        assert_eq!(Chat::reach([200.0, 500.0]), None);
    }
}

#[test]
fn only_what_scrolls_down_and_asks_for_it_drags_the_keyboard() {
    let slider = || row().size(400.0, 100.0).on_pan(PanAxis::Vertical, |_| {});
    let sideways = || {
        let wide = row().size(900.0, 100.0).background(Rgba::BLACK);
        horizontal_scroll().height(100.0).shrink(0.0).child(wide)
    };
    let cases = [
        (messages(200), KeyboardDismiss::Never, "asks for nothing"),
        (messages(200), KeyboardDismiss::OnDrag, "it is gone already"),
        (
            scroll().child(slider().background(Rgba::BLACK)),
            KeyboardDismiss::Interactive,
            "a slider that goes down",
        ),
    ];
    for (content, dismiss, why) in cases {
        let mut chat = Chat::with(content, dismiss);
        chat.press([200.0, 30.0]);
        chat.move_to([200.0, 60.0]);
        assert_eq!(Chat::reach([200.0, 60.0]), None, "{why}");
    }
    let mut chat = Chat::with(scroll().child(sideways()), KeyboardDismiss::Interactive);
    chat.press([200.0, 30.0]);
    chat.move_to([140.0, 32.0]);
    assert_eq!(Chat::reach([140.0, 500.0]), None, "it goes on sideways");
}

#[test]
fn nothing_is_dragged_when_no_field_is_edited() {
    let mut chat = Chat::with(messages(2), KeyboardDismiss::Interactive);
    chat.is_typing.set(false);
    chat.show();
    chat.press([200.0, 30.0]);
    chat.move_to([200.0, 60.0]);
    assert_eq!(Chat::reach([200.0, 60.0]), None);
}

#[test]
fn a_drag_ends_the_editing_where_it_is_asked_to() {
    let mut chat = Chat::with(messages(200), KeyboardDismiss::OnDrag);
    chat.press([200.0, 300.0]);
    chat.move_to([200.0, 296.0]);
    assert!(chat.is_typing.get());
    chat.move_to([200.0, 280.0]);
    assert!(!chat.is_typing.get());
}

#[test]
fn content_goes_with_the_finger_as_the_keyboard_goes_down_under_it() {
    let written = text_input(signal("a\nb".into())).focused(signal(true));
    let page = scroll()
        .child(row().height(500.0).shrink(0.0))
        .child(written.height(40.0).shrink(0.0))
        .child(row().height(900.0).shrink(0.0));
    let mut chat = Chat::with(page, KeyboardDismiss::Interactive);
    chat.position.set(250.0);
    chat.show();
    chat.press([200.0, 100.0]);
    chat.move_to([200.0, 120.0]);
    let from = chat.position.get();
    for step in 1_u8..=20 {
        let by = f32::from(step) * 12.0;
        gestures::finger_move(FINGER, [200.0, 120.0 + by], chat.now);
        environment::set_safe_area(Insets::bottom(KEYBOARD - by));
        chat.show();
        assert_eq!(chat.position.get(), from - f64::from(by));
    }
    environment::set_safe_area(Insets::bottom(KEYBOARD - 200.0));
    chat.show();
    assert_eq!(
        chat.position.get(),
        from - 240.0,
        "up again under the finger"
    );
    testing::rewind_fields();
}
