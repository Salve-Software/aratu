use std::fmt;
use std::sync::Arc;

use aratu_ui::images::blank;
use aratu_ui::{Headless, Image, Reply, Rgba, ask_outside};

use crate::worker::{Part, Worker};
use crate::{Error, PdfSource, platform, test_phone};

/// A PDF that is open. Copies of it are the same document, which is closed with the last of them.
#[derive(Clone)]
pub struct Document(Arc<Inner>);

struct Inner {
    sizes: Vec<[f32; 2]>,
    worker: Option<Worker>,
}

impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Document({} pages)", self.pages())
    }
}

impl Document {
    /// Opens the document in a file, or in the bytes that a server sent.
    pub async fn open(source: impl Into<PdfSource>) -> Result<Self, Error> {
        Self::open_with(source.into(), None).await
    }

    /// Opens a document with the password that the user gave, after `open` said `Error::Locked`.
    pub async fn unlock(source: impl Into<PdfSource>, password: &str) -> Result<Self, Error> {
        Self::open_with(source.into(), Some(password.to_owned())).await
    }

    async fn open_with(source: PdfSource, password: Option<String>) -> Result<Self, Error> {
        if Headless::is_asked() {
            return test_phone::open(&source, password.as_deref());
        }
        let mut worker = None;
        let opened = ask_outside("a PDF", |sender| {
            worker = Some(Worker::start::<platform::Engine>(source, password, sender));
        });
        let sizes = opened.await.unwrap_or(Err(Error::Damaged))?;
        Ok(Self::new(sizes, worker))
    }

    pub(crate) fn new(sizes: Vec<[f32; 2]>, worker: Option<Worker>) -> Self {
        Self(Arc::new(Inner { sizes, worker }))
    }

    /// Makes a document of white pages with these sizes, for tests.
    pub fn blank(sizes: impl IntoIterator<Item = [f32; 2]>) -> Self {
        Self::new(sizes.into_iter().collect(), None)
    }

    pub fn pages(&self) -> usize {
        self.0.sizes.len()
    }

    /// Returns the width and the height of a page as it is seen, in points of 1/72 inch, or of the last one if there are
    /// fewer. The first is number 0.
    pub fn size_of(&self, page: usize) -> [f32; 2] {
        let sizes = &self.0.sizes;
        sizes
            .get(page)
            .or(sizes.last())
            .copied()
            .unwrap_or([1.0; 2])
    }

    /// Draws a page as an image, so many pixels wide, as to share it or to keep a small one for a list.
    pub async fn picture(&self, page: usize, width: u32) -> Option<Image> {
        let part = self.whole(page, width);
        let white = || Some(blank(part.pixels, Rgba::WHITE));
        match self.draw(part) {
            Some(drawn) => drawn.await,
            None => white(),
        }
    }

    /// Returns the words on a page, as for a search. A page that was scanned has none, and Android tells them since
    /// version 15.
    pub async fn text_of(&self, page: usize) -> String {
        let text = self.0.worker.as_ref().map(|worker| worker.read(page));
        match text {
            Some(text) => text.await.unwrap_or_default(),
            None => String::new(),
        }
    }

    pub(crate) fn whole(&self, page: usize, width: u32) -> Part {
        let [wide, high] = self.size_of(page);
        let width = width.max(1);
        let height = (width as f32 * high / wide).round().max(1.0);
        Part {
            page,
            area: [0.0, 0.0, wide, high],
            pixels: [width, height as u32],
        }
    }

    pub(crate) fn draw(&self, part: Part) -> Option<Reply<Image>> {
        self.0.worker.as_ref().map(|worker| worker.draw(part))
    }

    pub(crate) fn look_at(&self, page: usize) {
        if let Some(worker) = &self.0.worker {
            worker.look_at(page);
        }
    }
}
