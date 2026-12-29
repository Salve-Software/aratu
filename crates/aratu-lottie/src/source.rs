//! Lottie files that have been read, and the sources of animations.

use std::fmt;
use std::sync::Arc;

use aratu_ui::{Fixed, IntoProp, PropBox, net::fetch};

use crate::model::Movie;
use crate::read::{Error, peek_size, read};

/// A Lottie file that has been read, to look into it before it is shown, or in a test.
#[derive(Clone)]
pub struct LottieFile(pub(crate) Arc<Movie>);

/// Where a Lottie file comes from.
#[derive(Clone, Debug, Eq)]
pub enum LottieSource {
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
    /// Downloaded over HTTP, and kept in the cache of the system.
    Url(Arc<str>),
    File(LottieFile),
}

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
        match (self, other) {
            (Self::Static(one), Self::Static(other)) => std::ptr::eq(*one, *other) || one == other,
            (Self::Bytes(one), Self::Bytes(other)) => Arc::ptr_eq(one, other) || one == other,
            (Self::Url(one), Self::Url(other)) => one == other,
            (Self::File(one), Self::File(other)) => one == other,
            _ => false,
        }
    }
}

impl LottieSource {
    /// A file on a server.
    pub fn url(address: impl Into<Arc<str>>) -> Self {
        Self::Url(address.into())
    }

    // `None` before it is downloaded.
    pub(crate) fn len(&self) -> Option<usize> {
        match self {
            Self::Static(file) => Some(file.len()),
            Self::Bytes(file) => Some(file.len()),
            Self::File(file) => Some(file.0.bytes),
            Self::Url(_) => None,
        }
    }

    pub(crate) fn size(&self) -> Option<[f32; 2]> {
        match self {
            Self::Static(file) => peek_size(file),
            Self::Bytes(file) => peek_size(file),
            Self::File(file) => Some(file.size()),
            Self::Url(_) => None,
        }
    }

    pub(crate) fn said(&self) -> String {
        match (self, self.len()) {
            (Self::Url(url), _) => format!("the Lottie file {url}"),
            (Self::File(file), _) => {
                let [width, height] = file.size();
                format!("a Lottie file for {width} by {height} points")
            }
            (_, bytes) => format!("a Lottie file of {} bytes", bytes.unwrap_or_default()),
        }
    }

    pub(crate) fn read(&self) -> Result<Arc<Movie>, Error> {
        match self {
            Self::Static(file) => read(file).map(Arc::new),
            Self::Bytes(file) => read(file).map(Arc::new),
            Self::File(file) => Ok(Arc::clone(&file.0)),
            Self::Url(url) => Err(Error::Unreachable(url.to_string())),
        }
    }

    pub(crate) async fn fetched(&self) -> Result<Self, Error> {
        let Self::Url(url) = self else {
            return Ok(self.clone());
        };
        let response = fetch(&**url).wait_for_network().await;
        let response = response.and_then(aratu_ui::net::Response::ok);
        match response {
            Ok(response) => Ok(Self::Bytes(response.body.into())),
            Err(error) => Err(Error::Unreachable(error.to_string())),
        }
    }
}

impl From<&'static [u8]> for LottieSource {
    fn from(file: &'static [u8]) -> Self {
        Self::Static(file)
    }
}

impl<const N: usize> From<&'static [u8; N]> for LottieSource {
    fn from(file: &'static [u8; N]) -> Self {
        Self::Static(file)
    }
}

impl From<Arc<[u8]>> for LottieSource {
    fn from(file: Arc<[u8]>) -> Self {
        Self::Bytes(file)
    }
}

impl From<LottieFile> for LottieSource {
    fn from(file: LottieFile) -> Self {
        Self::File(file)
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
