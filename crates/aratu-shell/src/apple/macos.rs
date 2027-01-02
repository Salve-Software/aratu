use std::cell::RefCell;

use aratu_metal::appkit::{self, EditedField, WindowOptions};
use aratu_metal::host::turns::AppId;
use aratu_metal::host::{FieldText, after_host};

use super::{State, waker_of};
use crate::editor_mirror::EditorMirror;
use crate::session::Session;
use crate::stats::Report;
use crate::{App, Config, Error, TextInput};

thread_local! {
    static OUTCOME: RefCell<Option<Result<Report, Error>>> = const { RefCell::new(None) };
}

pub(super) fn pass_fields<A: App>(session: &mut Session<A>, mirror: &mut EditorMirror) {
    session.pass_input(mirror);
}

pub(super) fn set_text_input(mirror: &mut EditorMirror, input: Option<TextInput>) {
    let field = input.filter(|input| !input.read_only).map(|input| {
        mirror.heard(&input.state);
        EditedField {
            content: FieldText {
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

pub(super) fn set_outcome(outcome: Result<Report, Error>) {
    OUTCOME.with_borrow_mut(|kept| {
        kept.get_or_insert(outcome);
    });
}

pub(super) fn finish(outcome: Result<Report, Error>) {
    set_outcome(outcome);
    appkit::stop();
}

pub(crate) fn run(config: Config, app: impl App + 'static) -> Result<Report, Error> {
    let opening = WindowOptions {
        title: config.title.clone(),
        size: config.size_to_open_with().into(),
        min_size: config.min_size.map(Into::into),
        resizable: config.resizable,
    };
    let state = State::new(config, app, waker_of(AppId::current()));
    appkit::run(opening, Box::new(state))?;
    OUTCOME.take().unwrap_or_else(|| Ok(Report::new(&[])))
}
