//! Carries out what the app requested from the shell.

use std::sync::Arc;

use aratu_android::EditorState;

use super::Runner;
use crate::editor_mirror::EditorOverlay;
use crate::{App, Keyboard, TextInput};

fn editor_state(input: &TextInput) -> EditorState {
    EditorState {
        text: input.state.text.clone(),
        selection: input.state.selection_in_utf16(),
        composing: None,
    }
}

fn input_type(input: &TextInput) -> i32 {
    const TEXT: i32 = 0x1;
    const NUMBER: i32 = 0x2;
    const PHONE: i32 = 0x3;
    const CAPITALIZE_SENTENCES: i32 = 0x4000;
    const CORRECT: i32 = 0x8000;
    const DECIMAL: i32 = 0x2000;
    const URI: i32 = 0x10;
    const EMAIL: i32 = 0x20;
    const PASSWORD: i32 = 0x80;
    const NUMERIC_PASSWORD: i32 = 0x10;
    const CLASS: i32 = 0xf;
    const MULTI_LINE: i32 = 0x2_0000;
    let kind = match (input.keyboard, input.secure) {
        (Keyboard::Number, true) => NUMBER | NUMERIC_PASSWORD,
        (_, true) => TEXT | PASSWORD,
        (Keyboard::Text, false) => TEXT | CAPITALIZE_SENTENCES | CORRECT,
        (Keyboard::Number, false) => NUMBER,
        (Keyboard::Decimal, false) => NUMBER | DECIMAL,
        (Keyboard::Phone, false) => PHONE,
        (Keyboard::Email, false) => TEXT | EMAIL,
        (Keyboard::Url, false) => TEXT | URI,
    };
    if input.multiline && kind & CLASS == TEXT {
        kind | MULTI_LINE
    } else {
        kind
    }
}

impl<A: App> Runner<A> {
    pub(super) fn apply_requests(&mut self) {
        if let Some(at) = self.session.take_frame_at() {
            self.wake_at = Some(self.wake_at.map_or(at, |earlier| earlier.min(at)));
        }
        let back = self.session.take_back();
        let input = self.session.take_text_input();
        let aids = input.as_ref();
        let aids = aids.map(|input| self.mirror.changed_overlays(input.as_ref()).collect());
        let aids: Vec<EditorOverlay> = aids.unwrap_or_default();
        let shows_keyboard = self.session.take_shows_keyboard();
        let scale = self.scale();
        self.can_go_back = back.unwrap_or(self.can_go_back);
        let Some(bridge) = &self.bridge else { return };
        if let Some(inside) = back {
            bridge.set_can_go_back(inside);
        }
        match input {
            Some(Some(input)) => {
                if let Some(input) = self.mirror.changed_input(&input) {
                    let state = editor_state(input);
                    bridge.start_editing(&state, input_type(input), !input.read_only);
                }
            }
            Some(None) => {
                self.mirror.close();
                bridge.stop_editing();
            }
            None => {}
        }
        for aid in aids {
            match aid {
                EditorOverlay::Menu(Some([x, y, width, height])) => {
                    let sides = [x, y, x + width, y + height];
                    bridge.show_menu(sides.map(|side| (side * scale).round() as i32));
                }
                EditorOverlay::Menu(None) => bridge.hide_menu(),
                EditorOverlay::Loupe(Some([x, y, width, height])) => {
                    let middle = [x + width / 2.0, y + height / 2.0].map(|side| side * scale);
                    let bridge = Arc::clone(bridge);
                    self.painter.read_window(move || bridge.show_loupe(middle));
                }
                EditorOverlay::Loupe(None) => {
                    self.painter.stop_reading_window();
                    bridge.hide_loupe();
                }
            }
        }
        match shows_keyboard {
            Some(true) => bridge.show_keyboard(),
            Some(false) => bridge.hide_keyboard(),
            None => {}
        }
    }
}
