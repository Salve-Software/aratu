//! What only iOS has: fingers that draw, and fields edited by UIKit.

use std::time::Instant;

use aratu_metal::host::turns::AppId;
use aratu_metal::host::{FieldText, TouchPhase, after_host};
use aratu_metal::uikit::{self, FieldTraits, FormField, StyledField};

use super::{State, waker_of};
use crate::editor_mirror::{EditorMirror, EditorOverlay};
use crate::session::Session;
use crate::stats::Report;
use crate::{
    App, Autofill, Capitalize, Config, Error, FillableField, FormEvent, Keyboard, Pointer,
    ReturnKey, TextInput, TracePoint,
};

#[derive(Default)]
pub(super) struct DrawingFingers {
    pointers: Vec<Pointer>,
    path: Vec<TracePoint>,
}

impl DrawingFingers {
    pub(super) fn has(&self, pointer: Pointer) -> bool {
        self.pointers.contains(&pointer)
    }

    pub(super) fn are_any(&self) -> bool {
        !self.pointers.is_empty()
    }
}

impl<A: App> State<A> {
    pub(super) fn update_followed(&mut self, pointer: Pointer, phase: TouchPhase) {
        let pointers = &mut self.drawing.pointers;
        let was_drawing = !pointers.is_empty();
        pointers.extend(self.session.take_followed());
        match phase {
            TouchPhase::Began | TouchPhase::Moved => {}
            TouchPhase::Ended => pointers.retain(|other| *other != pointer),
            TouchPhase::Cancelled => pointers.clear(),
        }
        let is_drawing = !pointers.is_empty();
        if is_drawing != was_drawing {
            after_host(move || uikit::set_shows_sooner(is_drawing));
        }
    }

    pub(super) fn trace(&mut self, pointer: Pointer, points: &[([f32; 2], Instant)]) {
        let points = points.iter();
        let points = points.map(|(at, time)| TracePoint {
            at: *at,
            time: *time,
        });
        self.drawing.path.clear();
        self.drawing.path.extend(points);
        let view = self.view;
        self.session.set_seen_at(uikit::next_presentation());
        if (self.session).trace(view, pointer, &self.drawing.path) {
            self.request_frame();
        }
        self.apply_requests();
    }
}

fn keyboard_type(keyboard: Keyboard) -> isize {
    match keyboard {
        Keyboard::Text => 0,
        Keyboard::SignedNumber => 2,
        Keyboard::Url => 3,
        Keyboard::Number => 4,
        Keyboard::Phone => 5,
        Keyboard::Email => 7,
        Keyboard::Decimal => 8,
    }
}

fn capitalization_type(capitalize: Capitalize) -> isize {
    match capitalize {
        Capitalize::Never => 0,
        Capitalize::Words => 1,
        Capitalize::Sentences => 2,
        Capitalize::Characters => 3,
    }
}

fn return_key_type(key: ReturnKey) -> isize {
    match key {
        ReturnKey::Return => 0,
        ReturnKey::Go => 1,
        ReturnKey::Next => 4,
        ReturnKey::Search => 6,
        ReturnKey::Send => 7,
        ReturnKey::Done => 9,
    }
}

// The values of the constants of `UITextContentType`.
fn content_type(autofill: Autofill) -> Option<&'static str> {
    Some(match autofill {
        Autofill::Off => return None,
        Autofill::Username => "username",
        Autofill::Password => "password",
        Autofill::NewPassword => "new-password",
        Autofill::OneTimeCode => "one-time-code",
        Autofill::Email => "email",
        Autofill::Phone => "tel",
        Autofill::Name => "name",
        Autofill::GivenName => "given-name",
        Autofill::FamilyName => "family-name",
        Autofill::StreetAddress => "street-address",
        Autofill::City => "address-level2",
        Autofill::Region => "address-level1",
        Autofill::PostalCode => "postal-code",
        Autofill::Country => "country-name",
    })
}

fn form_field(field: FillableField) -> FormField {
    FormField {
        traits: FieldTraits {
            number: Some(field.number),
            content: content_type(field.autofill),
            keyboard: keyboard_type(field.keyboard),
            secure: field.autofill.is_password(),
            multiline: field.is_multiline,
            ..FieldTraits::default()
        },
        frame: field.frame,
        text: field.text,
        is_enabled: field.is_enabled,
    }
}

pub(crate) type PassForm = fn(Vec<FormEvent>) -> Option<fn()>;

// Returns what is left to do once the keyboard went on to the next field.
pub(crate) fn pass_form(events: Vec<FormEvent>) -> Option<fn()> {
    let mut is_any_done = false;
    for event in events {
        is_any_done |= matches!(event, FormEvent::Done(_));
        after_host(move || match event {
            FormEvent::Shown(fields) => {
                uikit::show_form(&fields.into_iter().map(form_field).collect::<Vec<_>>());
            }
            FormEvent::Moved { .. } => {}
            FormEvent::Done(numbers) => uikit::end_form(&numbers),
        });
    }
    is_any_done.then_some(uikit::leave_done_fields)
}

pub(super) fn pass_fields<A: App>(session: &mut Session<A>, mirror: &mut EditorMirror) {
    let form = session.take_form();
    let left_to_do = form.and_then(|(pass, events)| pass(events));
    if let Some(input) = session.take_text_input() {
        set_text_input(mirror, input);
    }
    if let Some(left_to_do) = left_to_do {
        after_host(left_to_do);
    }
}

fn update_editor(edit: Option<Option<TextInput>>, aids: Vec<EditorOverlay>) {
    match edit {
        Some(Some(input)) => {
            let field = FieldText {
                text: input.state.text.clone(),
                selection: input.state.selection_in_utf16(),
                composing: None,
            };
            let kind = FieldTraits {
                number: input.number,
                content: content_type(input.autofill),
                keyboard: keyboard_type(input.keyboard),
                button: input.button,
                capitals: capitalization_type(input.capitalize),
                return_key: return_key_type(input.return_key),
                corrects: input.autocorrect,
                secure: input.secure,
                multiline: input.multiline,
                read_only: input.read_only,
            };
            let styled = input.styled.map(|styled| StyledField {
                can_undo: styled.can_undo,
                can_redo: styled.can_redo,
            });
            uikit::edit(&field, (kind, styled), input.frame, input.size);
        }
        Some(None) => uikit::stop_editing(),
        None => {}
    }
    for aid in aids {
        match aid {
            EditorOverlay::Menu(Some(area)) => uikit::show_menu(area),
            EditorOverlay::Menu(None) => uikit::hide_menu(),
            EditorOverlay::Loupe(Some(caret)) => uikit::show_loupe(caret),
            EditorOverlay::Loupe(None) => uikit::hide_loupe(),
        }
    }
}

fn set_text_input(mirror: &mut EditorMirror, input: Option<TextInput>) {
    let aids: Vec<EditorOverlay> = mirror.changed_overlays(input.as_ref()).collect();
    let edit = if let Some(input) = input {
        mirror
            .changed_input(&input)
            .map(|input| Some(input.clone()))
    } else {
        mirror.close();
        Some(None)
    };
    if edit.is_some() || !aids.is_empty() {
        after_host(move || update_editor(edit, aids));
    }
}

pub(super) fn set_keyboard_shown(is_shown: bool) {
    after_host(if is_shown {
        uikit::show_keyboard
    } else {
        uikit::hide_keyboard
    });
}

pub(super) fn finish(outcome: Result<Report, Error>) {
    let code = match outcome {
        Ok(report) => {
            println!("{}", report.to_json());
            0
        }
        Err(error) => {
            eprintln!("aratu: {error}");
            1
        }
    };
    if !cfg!(feature = "hosted") {
        std::process::exit(code);
    }
}

pub(crate) fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    let state = State::new(config, app, waker_of(AppId::current()));
    uikit::run(Box::new(state))
}
