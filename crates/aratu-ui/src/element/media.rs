//! Images and native views.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use aratu_layout::Axis;
use aratu_scene::Image;
use aratu_shell::NativeView;

use super::props::{Fixed, IntoProp, Prop, PropBox};
use super::{Element, flex};
use crate::canvas::Sketch;

/// The source of an image. Elements with an equal source share the decoded image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageSource {
    Pixels(Image),
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
    File(PathBuf),
    Url(Arc<str>),
    /// What was drawn on a `canvas`.
    Drawing(Sketch),
}

impl ImageSource {
    /// An image requested over HTTP when it is about to become visible. Its cache is the system's.
    pub fn url(address: impl Into<Arc<str>>) -> Self {
        Self::Url(address.into())
    }
}

impl From<Image> for ImageSource {
    fn from(image: Image) -> Self {
        Self::Pixels(image)
    }
}

impl From<&'static [u8]> for ImageSource {
    fn from(bytes: &'static [u8]) -> Self {
        Self::Static(bytes)
    }
}

impl<const N: usize> From<&'static [u8; N]> for ImageSource {
    fn from(bytes: &'static [u8; N]) -> Self {
        Self::Static(bytes)
    }
}

impl From<Arc<[u8]>> for ImageSource {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self::Bytes(bytes)
    }
}

impl From<PathBuf> for ImageSource {
    fn from(path: PathBuf) -> Self {
        Self::File(path)
    }
}

impl From<&Path> for ImageSource {
    fn from(path: &Path) -> Self {
        Self::File(path.to_owned())
    }
}

impl IntoProp<ImageSource, Fixed> for Image {
    fn into_prop(self) -> PropBox<ImageSource> {
        PropBox(Prop::Fixed(self.into()))
    }
}

impl IntoProp<ImageSource, Fixed> for &'static [u8] {
    fn into_prop(self) -> PropBox<ImageSource> {
        PropBox(Prop::Fixed(self.into()))
    }
}

impl<const N: usize> IntoProp<ImageSource, Fixed> for &'static [u8; N] {
    fn into_prop(self) -> PropBox<ImageSource> {
        PropBox(Prop::Fixed(self.into()))
    }
}

impl IntoProp<ImageSource, Fixed> for Arc<[u8]> {
    fn into_prop(self) -> PropBox<ImageSource> {
        PropBox(Prop::Fixed(self.into()))
    }
}

impl IntoProp<ImageSource, Fixed> for PathBuf {
    fn into_prop(self) -> PropBox<ImageSource> {
        PropBox(Prop::Fixed(self.into()))
    }
}

/// How an image is fitted to its box: cropped, letterboxed or stretched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Fill,
}

pub(crate) enum Media {
    Image(ImageSpec),
    NativeView(NativeView),
}

pub(crate) struct ImageSpec {
    pub(crate) source: Prop<ImageSource>,
    pub(crate) fit: Fit,
}

impl Media {
    pub(crate) fn copied(&self) -> Result<Self, &'static str> {
        match self {
            Self::Image(ImageSpec { source, fit }) => Ok(Self::Image(ImageSpec {
                source: source.copied()?,
                fit: *fit,
            })),
            Self::NativeView(_) => Err("a view of the system"),
        }
    }
}

/// An image, decoded at the size of its box. Set its size, or one side and the aspect ratio.
#[track_caller]
pub fn image<Kind>(source: impl IntoProp<ImageSource, Kind>) -> Element {
    let mut element = flex(Axis::Horizontal);
    element.media = Some(Box::new(Media::Image(ImageSpec {
        source: source.into_prop().0,
        fit: Fit::Cover,
    })));
    element
}

impl Element {
    #[track_caller]
    pub(crate) fn from_native_view(view: NativeView) -> Self {
        let mut element = flex(Axis::Horizontal);
        element.media = Some(Box::new(Media::NativeView(view)));
        element
    }

    pub fn fit(mut self, fit: Fit) -> Self {
        if let Some(Media::Image(picture)) = self.media.as_deref_mut() {
            picture.fit = fit;
        }
        self
    }
}
