use std::cell::RefCell;

use aratu_metal::appkit::{self, Field, Opening};
use aratu_metal::host::{FieldText, after_host};

use super::State;
use crate::mirror::Mirror;
use crate::stats::Report;
use crate::{App, Config, Error, TextInput};

pub(super) use aratu_metal::appkit::{
    access_changed, is_read_aloud, read_again, refresh, screen_changed,
};

thread_local! {
    static OUTCOME: RefCell<Option<Result<Report, Error>>> = const { RefCell::new(None) };
}

/// A Mac has no keyboard on its screen.
pub(super) fn keyboard_moves() -> bool {
    false
}

/// Has input methods write in the field that takes text now, if one does.
pub(super) fn follow(mirror: &mut Mirror, input: Option<TextInput>) {
    let field = input.filter(|input| !input.read_only).map(|input| {
        mirror.heard(&input.state);
        Field {
            holds: FieldText {
                selection: input.state.selection_in_utf16(),
                composing: input.state.composing_in_utf16(),
                text: input.state.text,
            },
            secure: input.secure,
            caret: input.caret,
        }
    });
    if field.is_none() {
        mirror.close();
    }
    after_host(move || appkit::edit(field));
}

/// Has `run` return `outcome`, unless it has one already.
pub(super) fn keep(outcome: Result<Report, Error>) {
    OUTCOME.with_borrow_mut(|kept| {
        kept.get_or_insert(outcome);
    });
}

/// Closes the window and has `run` return.
pub(super) fn end(outcome: Result<Report, Error>) {
    keep(outcome);
    appkit::stop();
}

pub(crate) fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    let opening = Opening {
        title: config.title.clone(),
        size: config.size.into(),
        resizable: config.resizable,
    };
    appkit::run(opening, Box::new(State::new(config, app)))?;
    OUTCOME.take().unwrap_or_else(|| Ok(Report::new(&[])))
}
