//! The documents of a test, which are white.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Document, Error, PdfSource};

const A4: [f32; 2] = [595.0, 842.0];

type Opener = Rc<dyn Fn(&PdfSource, Option<&str>) -> Result<Document, Error>>;

thread_local! {
    static OPENER: RefCell<Option<Opener>> = const { RefCell::new(None) };
}

/// Opens the documents of a headless app, for tests: gets where one is and the password, and returns it or why it does
/// not open. Without it each has three white pages, unless its file is not there.
pub fn open_documents_with(
    open: impl Fn(&PdfSource, Option<&str>) -> Result<Document, Error> + 'static,
) {
    OPENER.set(Some(Rc::new(open)));
}

pub(crate) fn open(source: &PdfSource, password: Option<&str>) -> Result<Document, Error> {
    match (OPENER.with_borrow(Clone::clone), source) {
        (Some(open), _) => open(source, password),
        (None, PdfSource::File(path)) if !path.exists() => Err(Error::NotFound),
        (None, _) => Ok(Document::blank([A4; 3])),
    }
}
