//! Codes that come into the view of a camera.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use aratu_codes::{Code, CodeKind};
use aratu_ui::{
    Headless, Ignorable, Sender, Written, listen_outside_as, on_cleanup, on_test_phone,
};

use crate::{Camera, Facing, Signal, platform, test_camera};

// A code is told again once it was out of view for so long. A camera misses one now and then.
const OUT_OF_VIEW: Duration = Duration::from_millis(1_500);
const KINDS: [CodeKind; 5] = [
    CodeKind::Qr,
    CodeKind::Ean13,
    CodeKind::Ean8,
    CodeKind::Code128,
    CodeKind::Itf,
];
pub(crate) const ON_TAPE: Written<Code> = Written {
    write: |code| {
        let kind = KINDS.iter().position(|kind| *kind == code.kind);
        [&[kind.unwrap_or(0) as u8], code.text.as_bytes()].concat()
    },
    read: |bytes| {
        let (kind, text) = bytes.split_first()?;
        let kind = KINDS.get(usize::from(*kind))?;
        Some(Code::new(*kind, std::str::from_utf8(text).ok()?))
    },
};

#[derive(Clone)]
pub(crate) struct CodeWatch {
    pub kinds: Arc<[CodeKind]>,
    in_view: Arc<Mutex<Vec<(Code, Instant)>>>,
    sender: Sender<Code>,
}

impl CodeWatch {
    pub(crate) fn new(kinds: impl IntoIterator<Item = CodeKind>, sender: Sender<Code>) -> Self {
        let kinds: HashSet<CodeKind> = kinds.into_iter().collect();
        Self {
            kinds: kinds.into_iter().collect(),
            in_view: Arc::default(),
            sender,
        }
    }

    #[cfg(target_os = "android")]
    pub(crate) fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.in_view, &other.in_view)
    }

    #[cfg(target_os = "android")]
    pub(crate) fn is_heard(&self) -> bool {
        self.sender.is_heard()
    }

    pub(crate) fn see(&self, codes: impl IntoIterator<Item = Code>, now: Instant) {
        let mut in_view = self.in_view.lock().unwrap_or_else(PoisonError::into_inner);
        in_view.retain(|(_, last)| now.duration_since(*last) < OUT_OF_VIEW);
        for code in codes
            .into_iter()
            .filter(|code| self.kinds.contains(&code.kind))
        {
            if let Some((_, last)) = in_view.iter_mut().find(|(known, _)| *known == code) {
                *last = now;
            } else {
                in_view.push((code.clone(), now));
                self.sender.send(code);
            }
        }
    }
}

#[derive(Default)]
struct Watches(Vec<(Signal<Facing>, CodeWatch)>);

impl Camera {
    /// Calls `heard` with each code of these kinds that comes into view, and once more only after it was gone for a
    /// while. For a screen that scans, ask for the kinds that it takes and no others.
    pub fn on_code<R: Ignorable>(
        self,
        kinds: impl IntoIterator<Item = CodeKind>,
        heard: impl FnMut(Code) -> R + 'static,
    ) {
        let Some(sender) = listen_outside_as("codes", ON_TAPE, heard) else {
            return;
        };
        let watch = CodeWatch::new(kinds, sender);
        if Headless::is_asked() {
            let facing = self.facing;
            on_test_phone(|Watches(watches)| watches.push((facing, watch)));
            on_cleanup(move || {
                on_test_phone(|Watches(watches)| watches.retain(|(it, _)| *it != facing));
            });
        } else {
            let look = move |preview: &platform::Preview| preview.watch(&watch);
            self.prepare
                .update(|prepare| *prepare = Some(Rc::new(look)));
        }
    }
}

/// Holds a code before the camera that is on the screen of a headless app, for tests. One that does not look for its
/// kind says nothing.
pub fn show_code(code: Code) {
    let watches = on_test_phone(|Watches(watches)| watches.clone());
    for (camera, watch) in watches {
        if test_camera::is_open(camera) {
            watch.see([code.clone()], Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_system::{Permission, answer_requests_with};
    use aratu_ui::{column, signal, spawn};

    use super::*;
    use crate::request_permission;

    const LINK: &str = "https://tide.example/7";

    fn scanner(kinds: &'static [CodeKind], heard: Signal<Vec<String>>) -> Headless {
        Headless::new(100.0, 100.0, 1.0, move || {
            let camera = Camera::new(Facing::Back);
            camera.on_code(kinds.iter().copied(), move |code| {
                heard.update(|heard| heard.push(code.text));
            });
            spawn(async {
                let _ = request_permission().await;
            });
            column().child(camera.element())
        })
    }

    #[test]
    fn a_screen_hears_of_the_codes_that_it_asked_for() {
        answer_requests_with(Permission::Granted);
        let heard = signal(Vec::new());
        let mut app = scanner(&[CodeKind::Qr], heard);
        app.settle();
        show_code(Code::new(CodeKind::Ean13, "7891000100103"));
        show_code(Code::new(CodeKind::Qr, LINK));
        show_code(Code::new(CodeKind::Qr, LINK));
        app.settle();
        assert_eq!(heard.get(), [LINK]);
    }

    #[test]
    fn a_camera_that_is_not_allowed_sees_no_code() {
        answer_requests_with(Permission::Denied);
        let heard = signal(Vec::new());
        let mut app = scanner(&[CodeKind::Qr], heard);
        app.settle();
        show_code(Code::new(CodeKind::Qr, LINK));
        app.settle();
        assert_eq!(heard.get(), [""; 0]);
    }

    #[test]
    fn a_code_is_told_again_once_it_was_out_of_view() {
        let heard = signal(0);
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            let hear = move |_| heard.update(|heard| *heard += 1);
            let sender = listen_outside_as("codes", ON_TAPE, hear).expect("no tape is played");
            let watch = CodeWatch::new(KINDS, sender);
            let began = Instant::now();
            for millis in [0, 80, 900, 2_300, 4_000, 4_080] {
                let code = Code::new(CodeKind::Qr, LINK);
                watch.see([code], began + Duration::from_millis(millis));
            }
            column()
        });
        app.settle();
        assert_eq!(heard.get(), 2, "it was gone between 2.3 and 4 seconds");
    }

    #[test]
    fn a_code_comes_back_from_a_tape_as_it_was() {
        for kind in KINDS {
            let code = Code::new(kind, "Maré 7");
            assert_eq!((ON_TAPE.read)(&(ON_TAPE.write)(&code)), Some(code));
        }
        assert_eq!((ON_TAPE.read)(&[9, 65]), None);
    }
}
