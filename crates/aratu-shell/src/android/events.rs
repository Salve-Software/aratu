//! Events from the Java side of the activity.

use aratu_android::Event;
use aratu_scene::Rgba;

use super::Runner;
use crate::access_ids::AccessIds;
use crate::{AccessAction, App, BackPreview, EditState, Input, Key, Modifiers};

impl<A: App> Runner<A> {
    pub(super) fn take_java_events(&mut self) {
        let events = match &self.bridge {
            Some(bridge) => bridge.take_events(),
            None => return,
        };
        for event in events {
            let input = match event {
                Event::Edges(edges) => {
                    (self.insets, self.keyboard) = (Some(edges), None);
                    Input::Resize
                }
                Event::Slides(way) => {
                    self.start_keyboard_animation(way);
                    continue;
                }
                Event::Edited(edit) => {
                    let state = EditState::from_utf16(edit.text, edit.selection, edit.composing);
                    self.mirror.heard(&state);
                    Input::Edit(state)
                }
                Event::Submitted => Input::Key {
                    key: Key::Enter,
                    modifiers: Modifiers {
                        command: true,
                        ..Modifiers::default()
                    },
                },
                Event::Back => Input::Back,
                Event::BackStarted => Input::BackPreview(BackPreview::Began),
                Event::BackMoved(progress) => Input::BackPreview(BackPreview::Moved(progress)),
                Event::BackCancelled => Input::BackPreview(BackPreview::Cancelled),
                Event::ShortOfMemory => Input::LowMemory,
                Event::MenuClosed => {
                    self.mirror.menu_closed();
                    Input::MenuClosed
                }
                Event::Reading(on) => {
                    self.is_reader_on = on;
                    self.access_ids = AccessIds::default();
                    self.session.resend_access();
                    continue;
                }
                Event::Asked(number, action, text) => {
                    let action = match action {
                        0 => AccessAction::Activate,
                        1 => AccessAction::ScrollBackward,
                        2 => AccessAction::ScrollForward,
                        3 => AccessAction::Reveal,
                        5 => AccessAction::Adjust(true),
                        6 => AccessAction::Adjust(false),
                        _ => AccessAction::SetText(text),
                    };
                    self.perform_access_action(number, action);
                    continue;
                }
                Event::Opened(link) => {
                    self.session.open_link(&link);
                    self.request_frame();
                    continue;
                }
                Event::NativeViewDrawn(serial) => {
                    self.painter.view_drawn(serial);
                    continue;
                }
                Event::Marked(number, color, width) => {
                    let [alpha, red, green, blue] = color.to_be_bytes();
                    let color = Rgba([red, green, blue, alpha]);
                    let width = width as f32 / self.scale();
                    self.perform_access_action(number, AccessAction::SetFocusRing { color, width });
                    continue;
                }
            };
            self.dispatch(input);
        }
    }
}
