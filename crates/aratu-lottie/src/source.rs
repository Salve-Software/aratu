//! Lottie files that have been read, and the sources of animations.

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;

use aratu_ui::{Fixed, IntoProp, PropBox, net::fetch};

use crate::model::Movie;
use crate::read::{Error, peek_size, read};

/// A Lottie file that has been read, to look into it before it is shown, or in a test.
#[derive(Clone)]
pub struct LottieFile(pub(crate) Arc<Movie>);

/// Where a Lottie file comes from: its JSON, by `include_bytes!` or in an `Arc<[u8]>`, a `LottieFile`, or a
/// server.
#[derive(Clone, Debug)]
pub struct LottieSource(Origin);

#[derive(Clone, Debug)]
enum Origin {
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
    Url(Arc<str>, Download),
    File(LottieFile),
}

// It comes with the address, for the linker to leave out all that downloads where there is none.
type Download = fn(Arc<str>) -> Pin<Box<dyn Future<Output = Result<LottieSource, Error>>>>;

impl LottieFile {
    /// Reads a file, which is JSON. A large one takes a millisecond or more, so read it in `background`.
    pub fn read(file: impl AsRef<[u8]>) -> Result<Self, Error> {
        read(file.as_ref()).map(|movie| Self(Arc::new(movie)))
    }

    /// Its width and height, in points.
    pub fn size(&self) -> [f32; 2] {
        self.0.size
    }

    /// How long it plays at normal speed.
    pub fn seconds(&self) -> f32 {
        let [from, to] = self.0.frames;
        (to - from) / self.0.rate
    }

    /// The names of its markers, for `between`.
    pub fn markers(&self) -> Vec<&str> {
        let marks = self.0.marks.iter();
        marks.map(|mark| mark.name.as_str()).collect()
    }

    /// The names of its layers, groups, fills and strokes, for `color`.
    pub fn names(&self) -> Vec<&str> {
        let names = self.0.names.iter().skip(1);
        names.map(String::as_str).collect()
    }

    /// The names with those around them, from the outside in, for a `color` of one shape among others of its name:
    /// `Boat/Hull/Fill 1`.
    pub fn paths(&self) -> Vec<String> {
        self.0.ways()
    }

    /// What it contains that is not drawn, such as an expression or an effect, and in which layer. For a test:
    /// `assert!(file.not_drawn().is_empty())`.
    pub fn not_drawn(&self) -> &[String] {
        &self.0.not_drawn
    }
}

impl fmt::Debug for LottieFile {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("LottieFile")
            .field("size", &self.size())
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl PartialEq for LottieFile {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for LottieFile {}

impl PartialEq for LottieSource {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Origin::Static(one), Origin::Static(other)) => {
                std::ptr::eq(*one, *other) || one == other
            }
            (Origin::Bytes(one), Origin::Bytes(other)) => Arc::ptr_eq(one, other) || one == other,
            (Origin::Url(one, _), Origin::Url(other, _)) => one == other,
            (Origin::File(one), Origin::File(other)) => one == other,
            _ => false,
        }
    }
}

impl Eq for LottieSource {}

async fn download(url: Arc<str>) -> Result<LottieSource, Error> {
    let response = fetch(&*url).wait_for_network().await;
    let response = response.and_then(aratu_ui::net::Response::ok);
    let unreachable = |error: aratu_ui::net::Error| Error::Unreachable(error.to_string());
    let file: Arc<[u8]> = response.map_err(unreachable)?.body.into();
    Ok(file.into())
}

impl LottieSource {
    /// A file on a server, downloaded over HTTP and kept in the cache of the system.
    pub fn url(address: impl Into<Arc<str>>) -> Self {
        Self(Origin::Url(address.into(), |url| Box::pin(download(url))))
    }

    // `None` before it is downloaded.
    pub(crate) fn len(&self) -> Option<usize> {
        match &self.0 {
            Origin::Static(file) => Some(file.len()),
            Origin::Bytes(file) => Some(file.len()),
            Origin::File(file) => Some(file.0.bytes),
            Origin::Url(..) => None,
        }
    }

    pub(crate) fn size(&self) -> Option<[f32; 2]> {
        match &self.0 {
            Origin::Static(file) => peek_size(file),
            Origin::Bytes(file) => peek_size(file),
            Origin::File(file) => Some(file.size()),
            Origin::Url(..) => None,
        }
    }

    pub(crate) fn said(&self) -> String {
        match (&self.0, self.len()) {
            (Origin::Url(url, _), _) => format!("the Lottie file {url}"),
            (Origin::File(file), _) => {
                let [width, height] = file.size();
                format!("a Lottie file for {width} by {height} points")
            }
            (_, bytes) => format!("a Lottie file of {} bytes", bytes.unwrap_or_default()),
        }
    }

    pub(crate) fn read(&self) -> Result<Arc<Movie>, Error> {
        match &self.0 {
            Origin::Static(file) => read(file).map(Arc::new),
            Origin::Bytes(file) => read(file).map(Arc::new),
            Origin::File(file) => Ok(Arc::clone(&file.0)),
            Origin::Url(url, _) => Err(Error::Unreachable(url.to_string())),
        }
    }

    pub(crate) async fn fetched(&self) -> Result<Self, Error> {
        match &self.0 {
            Origin::Url(url, download) => download(Arc::clone(url)).await,
            _ => Ok(self.clone()),
        }
    }
}

impl From<&'static [u8]> for LottieSource {
    fn from(file: &'static [u8]) -> Self {
        Self(Origin::Static(file))
    }
}

impl<const N: usize> From<&'static [u8; N]> for LottieSource {
    fn from(file: &'static [u8; N]) -> Self {
        Self(Origin::Static(file))
    }
}

impl From<Arc<[u8]>> for LottieSource {
    fn from(file: Arc<[u8]>) -> Self {
        Self(Origin::Bytes(file))
    }
}

impl From<LottieFile> for LottieSource {
    fn from(file: LottieFile) -> Self {
        Self(Origin::File(file))
    }
}

macro_rules! fixed_sources {
    ($($of:ty $(where const $count:ident)?),*) => {$(
        #[diagnostic::do_not_recommend]
        impl $(<const $count: usize>)? IntoProp<LottieSource, Fixed> for $of {
            fn into_prop(self) -> PropBox<LottieSource> {
                LottieSource::from(self).into_prop()
            }
        }
    )*};
}

fixed_sources!(&'static [u8], &'static [u8; N] where const N, Arc<[u8]>, LottieFile);
