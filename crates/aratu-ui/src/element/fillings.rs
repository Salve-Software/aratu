//! What fills the box of an element: an image, or a view of the system's.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use aratu_layout::Axis;
use aratu_scene::Image;
use aratu_shell::NativeView;

use super::props::{Fixed, IntoProp, Prop, PropBox};
use super::{Element, flex};

/// Where an image comes from; elements with the same bytes, file or address share one decoded image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageSource {
    Pixels(Image),
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
    File(PathBuf),
    Url(Arc<str>),
}

impl ImageSource {
    /// An image that is asked for over HTTP once it is near sight, and given up if it leaves before
    /// it came. What the server lets be kept is kept by the system.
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

/// How an image fills its box: cropped to it, whole inside it, or stretched to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Fill,
}

/// What fills the box of an element: an image, or a view of the system's.
pub(crate) enum Filling {
    Picture(PictureSpec),
    Guest(NativeView),
}

pub(crate) struct PictureSpec {
    pub(crate) source: Prop<ImageSource>,
    pub(crate) fit: Fit,
}

/// An image decoded at the size its box has; give it a size, or a side and an aspect ratio.
pub fn image<Kind>(source: impl IntoProp<ImageSource, Kind>) -> Element {
    let mut element = flex(Axis::Horizontal);
    element.filling = Some(Box::new(Filling::Picture(PictureSpec {
        source: source.into_prop().0,
        fit: Fit::Cover,
    })));
    element
}

impl Element {
    pub(crate) fn of_guest(view: NativeView) -> Self {
        let mut element = flex(Axis::Horizontal);
        element.filling = Some(Box::new(Filling::Guest(view)));
        element
    }

    pub fn fit(mut self, fit: Fit) -> Self {
        if let Some(Filling::Picture(picture)) = self.filling.as_deref_mut() {
            picture.fit = fit;
        }
        self
    }
}
