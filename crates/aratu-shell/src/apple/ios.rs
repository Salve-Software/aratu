use aratu_metal::host::{FieldText, after_host};
use aratu_metal::uikit::{self, FieldTraits};

use super::State;
use crate::mirror::{Aid, Mirror};
use crate::stats::Report;
use crate::{App, Config, Error, Keyboard, TextInput};

pub(super) use aratu_metal::uikit::{
    access_changed, announce_changes, announce_screen, is_keyboard_moving, is_screen_reader_on,
    refresh,
};

/// The `UIKeyboardType` of a kind of field.
fn keyboard_type(keyboard: Keyboard) -> isize {
    match keyboard {
        Keyboard::Text => 0,
        Keyboard::Url => 3,
        Keyboard::Number => 4,
        Keyboard::Phone => 5,
        Keyboard::Email => 7,
        Keyboard::Decimal => 8,
    }
}

/// Edits a field, or none any more, and shows what helps with it: UIKit tells the host meanwhile.
fn show_editing(edit: Option<Option<TextInput>>, aids: Vec<Aid>) {
    match edit {
        Some(Some(input)) => {
            let field = FieldText {
                text: input.state.text.clone(),
                selection: input.state.selection_in_utf16(),
                composing: None,
            };
            let kind = FieldTraits {
                keyboard: keyboard_type(input.keyboard),
                corrects: input.keyboard == Keyboard::Text && !input.secure,
                secure: input.secure,
                multiline: input.multiline,
                read_only: input.read_only,
            };
            uikit::edit(&field, kind, input.frame, input.size);
        }
        Some(None) => uikit::stop_editing(),
        None => {}
    }
    for aid in aids {
        match aid {
            Aid::Menu(Some(area)) => uikit::show_menu(area),
            Aid::Menu(None) => uikit::hide_menu(),
            Aid::Loupe(Some(caret)) => uikit::show_loupe(caret),
            Aid::Loupe(None) => uikit::hide_loupe(),
        }
    }
}

/// Has UIKit edit the field that takes text now, if one does, unless it holds it already.
pub(super) fn follow(mirror: &mut Mirror, input: Option<TextInput>) {
    let aids: Vec<Aid> = mirror.follow_aids(input.as_ref()).collect();
    let edit = match input {
        Some(input) => mirror.follow(&input).map(|input| Some(input.clone())),
        None => {
            mirror.close();
            Some(None)
        }
    };
    if edit.is_some() || !aids.is_empty() {
        after_host(move || show_editing(edit, aids));
    }
}

/// Ends the app, which on iOS has nowhere to return to: prints what its frames took.
pub(super) fn end(outcome: Result<Report, Error>) {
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
    std::process::exit(code);
}

pub(crate) fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    uikit::run(Box::new(State::new(config, app)))
}
