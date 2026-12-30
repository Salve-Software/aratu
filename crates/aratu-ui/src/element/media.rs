//! Images and native views.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use aratu_image::Fit;
use aratu_layout::Axis;
use aratu_reactive::Signal;
use aratu_scene::{Image, Material, Rgba};
use aratu_shell::{HAS_MATERIALS, NativeView};
use aratu_text::Weight;
use rustc_hash::FxHashMap;

use super::decoration::{CastBy, Shadow};
use super::props::{Fixed, IntoProp, Prop, PropBox, copied};
use super::{Element, flex};
use crate::canvas::Sketch;
use crate::host::pictures::loading::ImageReader;

type SymbolSizes = FxHashMap<(Arc<str>, Weight, u32), Option<[f32; 2]>>;

thread_local! {
    // The system takes tens of microseconds to tell each.
    static SYMBOL_SIZES: RefCell<SymbolSizes> = RefCell::default();
}

/// The source of an image. Elements with an equal source share the decoded image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageSource {
    Pixels(Image),
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
    File(PathBuf),
    Url(Arc<str>),
    /// An icon of the system, by its name in SF Symbols. Only Apple's systems have them.
    System(Arc<str>, Weight),
    /// What was drawn on a `canvas`.
    Drawing(Sketch),
}

impl ImageSource {
    /// An image requested over HTTP when it is about to become visible. Its cache is the system's.
    pub fn url(address: impl Into<Arc<str>>) -> Self {
        Self::Url(address.into())
    }

    /// An icon of the system, in black or in the color of its `tint`.
    pub fn system(name: impl Into<Arc<str>>) -> Self {
        Self::System(name.into(), Weight::REGULAR)
    }

    /// Makes the lines of an icon of the system as heavy as those of a text. Others stay as they are.
    pub fn weight(self, weight: Weight) -> Self {
        match self {
            Self::System(name, _) => Self::System(name, weight),
            other => other,
        }
    }

    /// The size in points of an icon of the system beside a text of that size, for boxes that show
    /// several in one scale. `None` for other images.
    pub fn size_beside_text(&self, font_size: f32) -> Option<[f32; 2]> {
        let Self::System(name, weight) = self else {
            return None;
        };
        let measure = aratu_shell::text_platform().measure_symbol?;
        let key = (Arc::clone(name), *weight, font_size.to_bits());
        SYMBOL_SIZES.with_borrow_mut(|sizes| {
            let size = sizes.entry(key);
            *size.or_insert_with(|| measure(name, weight.0, font_size))
        })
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

#[diagnostic::do_not_recommend]
impl IntoProp<ImageSource, Fixed> for Image {
    fn into_prop(self) -> PropBox<ImageSource> {
        PropBox(Prop::Fixed(self.into()))
    }
}

#[diagnostic::do_not_recommend]
impl IntoProp<ImageSource, Fixed> for &'static [u8] {
    fn into_prop(self) -> PropBox<ImageSource> {
        PropBox(Prop::Fixed(self.into()))
    }
}

#[diagnostic::do_not_recommend]
impl<const N: usize> IntoProp<ImageSource, Fixed> for &'static [u8; N] {
    fn into_prop(self) -> PropBox<ImageSource> {
        PropBox(Prop::Fixed(self.into()))
    }
}

#[diagnostic::do_not_recommend]
impl IntoProp<ImageSource, Fixed> for Arc<[u8]> {
    fn into_prop(self) -> PropBox<ImageSource> {
        PropBox(Prop::Fixed(self.into()))
    }
}

#[diagnostic::do_not_recommend]
impl IntoProp<ImageSource, Fixed> for PathBuf {
    fn into_prop(self) -> PropBox<ImageSource> {
        PropBox(Prop::Fixed(self.into()))
    }
}

/// Whether an image is there, as `image_state` tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageState {
    /// It is on its way, or will be once it is about to become visible.
    #[default]
    Loading,
    Shown,
    /// It could not be loaded, or is no image. One that no server answered for loads again by itself
    /// once the system tells of a network.
    Failed,
}

pub(crate) enum Media {
    Image(ImageSpec),
    NativeView(NativeView),
    Material(MaterialSpec),
}

// The ground is the `background` of the element, for where nothing may shine through.
pub(crate) struct MaterialSpec {
    pub(crate) material: Prop<Material>,
    pub(crate) ground: Option<Prop<Rgba>>,
}

pub(crate) struct ImageSpec {
    pub(crate) source: Prop<ImageSource>,
    pub(crate) fit: Fit,
    pub(crate) pixels_per_point: f32,
    pub(crate) tint: Option<Prop<Rgba>>,
    pub(crate) state: Option<Signal<ImageState>>,
    pub(crate) is_kept_loaded: bool,
    pub(crate) reader: Option<ImageReader>,
    pub(crate) is_alike: Option<Rc<dyn Fn() -> bool>>,
}

impl Media {
    pub(crate) fn has_a_layer(&self) -> bool {
        matches!(self, Self::NativeView(_) | Self::Material(_))
    }

    pub(crate) fn is_material(&self) -> bool {
        matches!(self, Self::Material(_))
    }

    pub(crate) fn copied(&self) -> Result<Self, &'static str> {
        match self {
            Self::Image(picture) => Ok(Self::Image(ImageSpec {
                source: picture.source.copied()?,
                tint: copied(picture.tint.as_ref())?,
                is_alike: picture.is_alike.clone(),
                ..*picture
            })),
            Self::NativeView(_) => Err("a view of the system"),
            Self::Material(spec) => Ok(Self::Material(MaterialSpec {
                material: spec.material.copied()?,
                ground: copied(spec.ground.as_ref())?,
            })),
        }
    }
}

/// An image, decoded at the size of its box. Set its size, or one side and the aspect ratio. A GIF,
/// a WebP or a PNG with several frames moves while it is in sight.
#[track_caller]
pub fn image<Kind>(source: impl IntoProp<ImageSource, Kind>) -> Element {
    picture(source, Some(ImageReader::NEW))
}

/// An image that is made already, by a drawing or as pixels to show as they are. It brings nothing that
/// reads files.
#[doc(hidden)]
#[track_caller]
pub fn made_image<Kind>(source: impl IntoProp<ImageSource, Kind>) -> Element {
    picture(source, None)
}

#[track_caller]
fn picture<Kind>(source: impl IntoProp<ImageSource, Kind>, reader: Option<ImageReader>) -> Element {
    let mut element = flex(Axis::Horizontal);
    element.may_raise_children = true;
    element.media = Some(Box::new(Media::Image(ImageSpec {
        source: source.into_prop().0,
        fit: Fit::Cover,
        pixels_per_point: 1.0,
        tint: None,
        state: None,
        is_kept_loaded: false,
        reader,
        is_alike: None,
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

    /// Shows a material of the system behind what is in the element, as round as it is, in the place
    /// of its `background`. That shows where there is none: on Android, and with less transparency.
    pub fn material<Kind>(mut self, material: impl IntoProp<Material, Kind>) -> Self {
        if HAS_MATERIALS {
            self.media = Some(Box::new(Media::Material(MaterialSpec {
                material: material.into_prop().0,
                ground: None,
            })));
        }
        self
    }

    pub fn fit(self, fit: Fit) -> Self {
        self.with_picture("fit", |picture| picture.fit = fit)
    }

    /// Sets how many pixels of an image go in a point with `Fit::Center`: 3 for one that was made for
    /// screens with as many. It is 1 by default. Drawings and icons have their size in points.
    pub fn pixels_per_point(self, pixels: f32) -> Self {
        self.with_picture("pixels_per_point", |picture| {
            picture.pixels_per_point = pixels;
        })
    }

    /// Loads the image also while it is out of sight, and keeps it then, as for what comes in sight fast.
    pub fn keep_loaded(self) -> Self {
        self.with_picture("keep_loaded", |picture| picture.is_kept_loaded = true)
    }

    /// Tells a signal whether the image is there, for what to show in its place: a child of the image
    /// is over it. Setting `Loading` after it failed asks for it again.
    pub fn image_state(self, state: Signal<ImageState>) -> Self {
        self.with_picture("image_state", |picture| picture.state = Some(state))
    }

    /// Adds a shadow with the shape of what shows of an image, and not of its box as `shadow` does.
    /// The first one goes over the others. What it spreads does not count.
    pub fn drop_shadow<Kind>(self, shadow: impl IntoProp<Shadow, Kind>) -> Self {
        let shadow = shadow.into_prop().0;
        self.with_picture("drop_shadow", |_| ())
            .casting(CastBy::Shape, shadow)
    }

    /// Paints all that shows of an image in one color. In a field, it is the color of the caret, the
    /// selection and its handles, which is that of the text by default.
    pub fn tint<Kind>(self, color: impl IntoProp<Rgba, Kind>) -> Self {
        let color = Some(color.into_prop().0);
        if self.text.is_some() {
            self.with_typeface("tint", |face| face.tint = color)
        } else {
            self.with_picture("tint", |picture| picture.tint = color)
        }
    }
}
