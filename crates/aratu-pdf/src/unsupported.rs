//! Linux and Windows, which have no reader of their own.

use aratu_ui::Image;

use crate::worker::Part;
use crate::{Error, PdfSource, worker};

pub(crate) struct Engine;

impl worker::Engine for Engine {
    fn open(_source: &PdfSource, _password: Option<&str>) -> Result<Self, Error> {
        Err(Error::Unsupported)
    }

    fn sizes(&self) -> Vec<[f32; 2]> {
        Vec::new()
    }

    fn draw(&self, _part: Part) -> Option<Image> {
        None
    }

    fn text(&self, _page: usize) -> Option<String> {
        None
    }
}
