//! Images and native views.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use aratu_layout::Axis;
use aratu_scene::Image;
use aratu_shell::NativeView;

use super::props::{Fixed, IntoProp, Prop, PropBox};
use super::{Element, flex};

/// The source of an image. Elements with an equal source share the decoded image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageSource {
    Pixels(Image),
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
    File(PathBuf),
    Url(Arc<str>),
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

pub(crate) enum Filling {
    Picture(PictureSpec),
    Guest(NativeView),
}

pub(crate) struct PictureSpec {
    pub(crate) source: Prop<ImageSource>,
    pub(crate) fit: Fit,
}

/// An image, decoded at the size of its box. Set its size, or one side and the aspect ratio.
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
