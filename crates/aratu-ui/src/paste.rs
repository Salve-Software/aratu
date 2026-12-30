//! Pasting by a button. An iPhone draws one itself, and asks nobody then whether the app may paste.

use aratu_shell::clipboard;

use crate::host::text_input::{has_secure_field, read_clipboard};
use crate::listen::{Written, listen_outside_as};
use crate::system::{System, system};
use crate::tape::private::hidden;
use crate::{Element, Headless, Rgba, Sender};

/// How the button of an iPhone looks: its word or icon, what is behind it, the radius of its corners, and
/// whether it is on.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PasteLook {
    pub ink: Rgba,
    pub ground: Rgba,
    pub radius: f32,
    pub is_enabled: bool,
}

/// Returns the button that an iPhone draws, with an icon or a word, which hands over the text that was copied
/// last. There is none on other systems, in a test, and where an app is played again.
#[doc(hidden)]
#[track_caller]
pub fn paste_control(
    is_icon: bool,
    look: impl Fn() -> PasteLook + 'static,
    on_paste: impl Fn(String) + 'static,
) -> Option<Element> {
    if system() != System::Iphone || Headless::is_asked() {
        return None;
    }
    let as_told = Written {
        write: |text: &String| {
            let told = if has_secure_field() {
                hidden(text)
            } else {
                text.clone()
            };
            told.into_bytes()
        },
        read: |text| String::from_utf8(text.to_vec()).ok(),
    };
    shown(
        is_icon,
        look,
        listen_outside_as("paste", as_told, on_paste)?,
    )
}

#[cfg(target_os = "ios")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "other systems have no such button"
)]
#[track_caller]
fn shown(
    is_icon: bool,
    look: impl Fn() -> PasteLook + 'static,
    pasted: Sender<String>,
) -> Option<Element> {
    use aratu_shell::{NativeView, PasteButton};

    let view = NativeView::new(move |main| {
        let button = PasteButton::new(main, is_icon, move |text| pasted.send(text));
        let view = button.view();
        crate::effect(move || {
            let now = look();
            button.set_look(([now.ink, now.ground], now.radius, now.is_enabled));
        });
        view
    });
    Some(crate::native(view))
}

#[cfg(not(target_os = "ios"))]
fn shown(
    _is_icon: bool,
    _look: impl Fn() -> PasteLook + 'static,
    _pasted: Sender<String>,
) -> Option<Element> {
    None
}

/// Returns the text that was copied last, for a button that somebody tapped to paste it.
#[doc(hidden)]
pub fn copied_text() -> Option<String> {
    read_clipboard(clipboard::read_text, has_secure_field)
}
