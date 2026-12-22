use std::hash::{BuildHasher, Hash};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use aratu_layout::Axis::{Across, Down};
use aratu_layout::{Align, Justify, Length, Side, Style};
use aratu_reactive::{Signal, signal};
use aratu_scene::{Corners, Image, Rgba};
use aratu_shell::{Insets, Keyboard, NativeView, Role};
use aratu_text::{Align as TextAlign, FontFamily, Icon, TextStyle, Weight};
use rustc_hash::{FxBuildHasher, FxHashMap};

use crate::Spring;
use crate::heights::Heights;
use crate::host::fields::CARET_WIDTH;
use crate::host::gestures::{DoubleTap, Pan, PanAxis, PanSpec, Press, Step, Tap, Tapped};
use crate::host::pinches::{Pinch, PinchHandler};
use crate::rich::Span;
use crate::transition::Passage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    Horizontal,
    Vertical,
}

pub(crate) enum Prop<T> {
    Fixed(T),
    Reactive(Box<dyn Fn() -> T>),
}

impl<T> Prop<T> {
    /// What it is, or `meanwhile` with what tells it from then on.
    pub(crate) fn split(self, meanwhile: T) -> (T, Option<Box<dyn Fn() -> T>>) {
        match self {
            Self::Fixed(value) => (value, None),
            Self::Reactive(read) => (meanwhile, Some(read)),
        }
    }
}

/// Marks a fixed value in `IntoProp`.
pub struct Fixed;

/// Marks a reactive closure in `IntoProp`.
pub struct Reactive;

/// Accepts a value or a closure that reads signals; the closure runs again when they change.
pub trait IntoProp<T, Kind> {
    #[doc(hidden)]
    fn into_prop(self) -> PropBox<T>;
}

#[doc(hidden)]
pub struct PropBox<T>(pub(crate) Prop<T>);

impl<T> IntoProp<T, Fixed> for T {
    fn into_prop(self) -> PropBox<T> {
        PropBox(Prop::Fixed(self))
    }
}

impl IntoProp<String, Fixed> for &str {
    fn into_prop(self) -> PropBox<String> {
        PropBox(Prop::Fixed(self.to_owned()))
    }
}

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

/// The shape of an element's box in one color, blurred, spread and moved from under it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shadow {
    pub color: Rgba,
    pub blur: f32,
    pub offset: [f32; 2],
    pub spread: f32,
}

/// A fill from one color to another along a line at `radians` from upwards, clockwise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gradient {
    pub from: Rgba,
    pub to: Rgba,
    pub radians: f32,
}

impl<T, F: Fn() -> T + 'static> IntoProp<T, Reactive> for F {
    fn into_prop(self) -> PropBox<T> {
        PropBox(Prop::Reactive(Box::new(self)))
    }
}

/// A reactive layout property: reads the signals and writes into the node's style.
pub(crate) type Restyle = Box<dyn Fn(&mut Style)>;

/// The description of an element and its children, consumed once when mounting the screen.
pub struct Element {
    pub(crate) layout: Style,
    pub(crate) restyles: Vec<Restyle>,
    pub(crate) background: Option<Prop<Rgba>>,
    pub(crate) round: (f32, Corners),
    pub(crate) border: (f32, Prop<Rgba>),
    pub(crate) text: Option<TextSpec>,
    pub(crate) overlay: bool,
    pub(crate) trim: Option<Box<TrimSpec>>,
    pub(crate) handlers: Option<Box<Handlers>>,
    pub(crate) motion: Option<Box<MotionSpec>>,
    pub(crate) access: Option<Box<AccessSpec>>,
    pub(crate) field: Option<Box<FieldSpec>>,
    pub(crate) filling: Option<Box<Filling>>,
    pub(crate) scroll: Option<Box<ScrollSpec>>,
    pub(crate) region: Option<Box<RegionSpec>>,
    pub(crate) keyed: Option<KeyedSpec>,
    pub(crate) children: Vec<Element>,
}

/// What an element does as it is touched, which few do.
#[derive(Default)]
pub(crate) struct Handlers {
    pub(crate) tap: Option<Tap>,
    pub(crate) press: Option<Press>,
    pub(crate) long_press: Option<Tap>,
    pub(crate) double_tap: Option<DoubleTap>,
    pub(crate) pan: Option<PanSpec>,
    pub(crate) pinch: Option<PinchHandler>,
    pub(crate) step: Option<Step>,
}

impl Handlers {
    /// Whether any of them needs a box for touches to land on.
    pub(crate) fn are_touched(&self) -> bool {
        self.tap.is_some()
            || self.press.is_some()
            || self.long_press.is_some()
            || self.double_tap.is_some()
            || self.pan.is_some()
            || self.pinch.is_some()
    }
}

/// How an element is moved, faded and turned with no layout, which few are.
#[derive(Default)]
pub(crate) struct MotionSpec {
    pub(crate) offset: Option<Prop<[f32; 2]>>,
    pub(crate) opacity: Option<Prop<f32>>,
    pub(crate) scale: Option<Prop<f32>>,
    pub(crate) rotation: Option<Prop<f32>>,
    pub(crate) slide: Option<Prop<[f32; 2]>>,
    pub(crate) stretch: Option<[Signal<f32>; 2]>,
    pub(crate) shift: Option<Shift>,
    pub(crate) passage: Option<Passage>,
}

/// How a scroll element goes, and the rows it builds when it is a list.
pub(crate) struct ScrollSpec {
    pub(crate) axis: Axis,
    pub(crate) elastic: bool,
    pub(crate) paged: bool,
    pub(crate) indicator: Option<Rgba>,
    pub(crate) position: Option<Signal<f64>>,
    pub(crate) rows: Option<RowSpec>,
}

impl ScrollSpec {
    fn new(axis: Axis) -> Option<Box<Self>> {
        Some(Box::new(Self {
            axis,
            elastic: cfg!(target_os = "ios"),
            paged: false,
            indicator: None,
            position: None,
            rows: None,
        }))
    }
}

/// What an element paints beyond a fill and a border all around, which few do.
#[derive(Default)]
pub(crate) struct TrimSpec {
    pub(crate) gradient: Option<Prop<Gradient>>,
    pub(crate) shadow: Option<Prop<Shadow>>,
    pub(crate) edges: Vec<(Insets, Prop<Rgba>)>,
}

/// How far across and down an element is from the place layout gave it, how much wider and taller
/// it is than that made it, and how it springs there.
#[derive(Clone, Copy)]
pub(crate) struct Shift {
    pub(crate) aside: [Signal<f32>; 2],
    pub(crate) stretch: [Signal<f32>; 2],
    pub(crate) model: Spring,
}

/// A keyed list as it should be now: each child's id, and how to build the ones that are new.
pub(crate) type KeyedList = Vec<(u32, Option<Box<dyn FnOnce() -> Element>>)>;

/// The children an `each` keeps in step with a list.
pub(crate) struct KeyedSpec {
    pub(crate) list: Box<dyn FnMut() -> KeyedList>,
}

/// What a `show` mounts, and the condition it mounts it on.
pub(crate) struct RegionSpec {
    pub(crate) when: Box<dyn Fn() -> bool>,
    pub(crate) build: Rc<dyn Fn() -> Element>,
}

/// What tells the rows of a list from one another: a number for what each index shows.
pub(crate) type Keys = Rc<dyn Fn(usize) -> u64>;

/// The rows of a `list`: how many, how tall, and how to build the one that shows an index.
pub(crate) struct RowSpec {
    pub(crate) heights: Prop<Heights>,
    pub(crate) keys: Option<Keys>,
    pub(crate) build: Rc<dyn Fn(Signal<usize>) -> Element>,
    pub(crate) heads: Option<Rc<[usize]>>,
    pub(crate) sticky: bool,
}

/// What an element tells assistive technologies beyond what it is, or that it is left out.
#[derive(Default)]
pub(crate) struct AccessSpec {
    pub(crate) label: Option<String>,
    pub(crate) role: Option<Role>,
    pub(crate) hidden: bool,
    pub(crate) checked: Option<Box<dyn Fn() -> bool>>,
    pub(crate) off: Option<Box<dyn Fn() -> bool>>,
    pub(crate) picked: Option<Box<dyn Fn() -> bool>>,
    pub(crate) value: Option<Box<dyn Fn() -> String>>,
}

/// What Enter calls in a `text_input`, with its text.
pub(crate) type Submit = Box<dyn FnMut(&str)>;

/// What a field shows and writes to, if anywhere, what it shows while empty, and what Enter calls.
pub(crate) struct FieldSpec {
    pub(crate) shows: Prop<String>,
    pub(crate) writes: Option<Signal<String>>,
    pub(crate) focused: Option<Signal<bool>>,
    pub(crate) placeholder: String,
    pub(crate) on_submit: Option<Submit>,
    pub(crate) keyboard: Keyboard,
    pub(crate) secure: bool,
    pub(crate) multiline: bool,
    pub(crate) min_lines: u32,
    pub(crate) ink: Rgba,
    pub(crate) inks: Option<Box<dyn Fn() -> Rgba>>,
    pub(crate) tint: Option<Rgba>,
}

impl FieldSpec {
    fn new(shows: Prop<String>, writes: Option<Signal<String>>) -> Self {
        Self {
            shows,
            writes,
            focused: None,
            placeholder: String::new(),
            on_submit: None,
            keyboard: Keyboard::Text,
            secure: false,
            multiline: false,
            min_lines: 1,
            ink: Rgba::BLACK,
            inks: None,
            tint: None,
        }
    }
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

/// What a text shows: words, or what fewer do, an icon in their place or parts set apart.
pub(crate) enum Content {
    Words(Prop<String>),
    Icon(Box<Prop<Icon>>),
    Spans(Box<Prop<Vec<Span>>>),
}

pub(crate) struct TextSpec {
    pub(crate) content: Content,
    pub(crate) size: f32,
    pub(crate) line_height: Option<f32>,
    pub(crate) color: Prop<Rgba>,
    pub(crate) weight: Weight,
    pub(crate) italic: bool,
    pub(crate) align: TextAlign,
    pub(crate) max_lines: Option<u32>,
    pub(crate) face: Option<Box<FaceSpec>>,
}

/// How a text is set beyond its size, weight and color, which few are.
#[derive(Default)]
pub(crate) struct FaceSpec {
    pub(crate) font: Option<&'static FontFamily>,
    pub(crate) letter_spacing: f32,
    pub(crate) tabular: bool,
    pub(crate) tint: Option<Rgba>,
}

fn flex(direction: aratu_layout::Axis) -> Element {
    Element {
        layout: Style::new(direction),
        restyles: Vec::new(),
        background: None,
        round: (0.0, Corners::ALL),
        border: (0.0, Prop::Fixed(Rgba::TRANSPARENT)),
        text: None,
        overlay: false,
        trim: None,
        handlers: None,
        motion: None,
        access: None,
        field: None,
        filling: None,
        scroll: None,
        region: None,
        keyed: None,
        children: Vec::new(),
    }
}

pub fn row() -> Element {
    flex(Across)
}

pub fn column() -> Element {
    flex(Down)
}

/// A column that scrolls: its children keep their height and show only inside its box.
pub fn scroll() -> Element {
    let mut element = flex(Down);
    (element.layout.scrolls, element.layout.shrink) = (Some(Down), 1.0);
    element.scroll = ScrollSpec::new(Axis::Vertical);
    element
}

/// A row that scrolls horizontally while its children keep their widths.
pub fn horizontal_scroll() -> Element {
    let mut element = flex(Across);
    (element.layout.scrolls, element.layout.shrink) = (Some(Across), 1.0);
    element.scroll = ScrollSpec::new(Axis::Horizontal);
    element
}

/// Mounts what `child` builds while `when` is true, and disposes of all of it when it is not.
pub fn show(when: impl Fn() -> bool + 'static, child: impl Fn() -> Element + 'static) -> Element {
    let mut element = flex(Down);
    element.layout.hidden = true;
    element.region = Some(Box::new(RegionSpec {
        when: Box::new(when),
        build: Rc::new(child),
    }));
    element
}

/// A scroll element over `count` rows of one height, which builds only the ones near its box.
pub fn list<Kind>(
    count: impl IntoProp<usize, Kind>,
    row_height: f32,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    let uniform = move |count| Heights::Uniform {
        count,
        height: row_height,
    };
    rows(count.into_prop().0, uniform, row)
}

/// A virtualized list with one positive finite height per index, supplied directly or by a signal read.
pub fn variable_list<Kind>(
    heights: impl IntoProp<Vec<f32>, Kind>,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    rows(heights.into_prop().0, Heights::variable, row)
}

/// A virtualized list that measures rows as they mount and uses an estimate for unseen rows.
pub fn measured_list<Kind>(
    count: impl IntoProp<usize, Kind>,
    estimated_height: f32,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    assert!(
        estimated_height.is_finite() && estimated_height >= 1.0,
        "estimated row height must be finite and at least one point"
    );
    rows(
        count.into_prop().0,
        move |count| Heights::Measured(crate::heights::Measured::new(count, estimated_height)),
        row,
    )
}

fn rows<T: 'static>(
    sizes: Prop<T>,
    convert: impl Fn(T) -> Heights + 'static,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    let heights = match sizes {
        Prop::Fixed(value) => Prop::Fixed(convert(value)),
        Prop::Reactive(read) => Prop::Reactive(Box::new(move || convert(read()))),
    };
    let mut element = scroll();
    if let Some(scroll) = &mut element.scroll {
        scroll.rows = Some(RowSpec {
            heights,
            keys: None,
            build: Rc::new(row),
            heads: None,
            sticky: false,
        });
    }
    element
}

/// An image decoded at the size its box has; give it a size, or a side and an aspect ratio.
pub fn image<Kind>(source: impl IntoProp<ImageSource, Kind>) -> Element {
    let mut element = flex(Across);
    element.filling = Some(Box::new(Filling::Picture(PictureSpec {
        source: source.into_prop().0,
        fit: Fit::Cover,
    })));
    element
}

/// A one-line field that shows and writes `value`, with the text properties of `text`.
pub fn text_input(value: Signal<String>) -> Element {
    let mut element = text(String::new());
    let shows = Prop::Reactive(Box::new(move || value.get()));
    element.field = Some(Box::new(FieldSpec::new(shows, Some(value))));
    element
}

/// A field that wraps `value` and grows with it, up to `max_lines`, where Enter breaks the line.
pub fn text_area(value: Signal<String>) -> Element {
    let mut element = text_input(value);
    if let Some(field) = &mut element.field {
        field.multiline = true;
    }
    element
}

pub fn text<Kind>(content: impl IntoProp<String, Kind>) -> Element {
    written(Content::Words(content.into_prop().0), 16.0)
}

/// Shows an icon in one `color`, as wide and as tall as its `font_size`, which is 24 if not set.
pub fn icon<Kind>(icon: impl IntoProp<Icon, Kind>) -> Element {
    written(Content::Icon(Box::new(icon.into_prop().0)), 24.0)
}

pub(crate) fn written(content: Content, size: f32) -> Element {
    let mut element = flex(Across);
    element.text = Some(TextSpec {
        content,
        size,
        line_height: None,
        color: Prop::Fixed(Rgba::BLACK),
        weight: Weight::REGULAR,
        italic: false,
        align: TextAlign::Start,
        max_lines: None,
        face: None,
    });
    element
}

impl Element {
    /// Takes how the element springs to its place, and leaves what that moves it by in its offset.
    /// Whether it needs a box for a finger to land on, or for the links in its text to.
    pub(crate) fn is_hit(&self) -> bool {
        let handlers = self.handlers.as_ref();
        let text = self.text.as_ref();
        handlers.is_some_and(|handlers| handlers.are_touched())
            || text.is_some_and(|text| matches!(text.content, Content::Spans(_)))
    }

    /// Whether it has something that few elements do, which is kept apart.
    pub(crate) fn is_noted(&self) -> bool {
        let shows_view = matches!(self.filling.as_deref(), Some(Filling::Guest(_)));
        self.motion.is_some() || self.handlers.is_some() || self.access.is_some() || shows_view
    }

    pub(crate) fn take_shift(&mut self) -> Option<Shift> {
        let motion = self.motion.as_mut()?;
        let shift = motion.shift.take()?;
        motion.stretch = Some(shift.stretch);
        let offset = motion.offset.take();
        let [across, down] = shift.aside;
        motion.offset = Some(Prop::Reactive(Box::new(move || {
            let [x, y] = match &offset {
                Some(Prop::Fixed(by)) => *by,
                Some(Prop::Reactive(by)) => by(),
                None => [0.0, 0.0],
            };
            [x + across.get(), y + down.get()]
        })));
        Some(shift)
    }

    pub(crate) fn of_guest(view: NativeView) -> Self {
        let mut element = flex(Across);
        element.filling = Some(Box::new(Filling::Guest(view)));
        element
    }

    /// Takes a field out of its element and leaves its text inside, in a scroll element if it scrolls.
    pub(crate) fn take_field(&mut self) -> Option<Box<FieldSpec>> {
        let mut field = self.field.take()?;
        let mut text = self.text.take()?;
        match std::mem::replace(&mut text.color, Prop::Fixed(field.ink)) {
            Prop::Fixed(ink) => (field.ink, text.color) = (ink, Prop::Fixed(ink)),
            Prop::Reactive(inks) => field.inks = Some(inks),
        }
        field.tint = text.face.as_ref().and_then(|face| face.tint);
        let natural = || TextStyle::new(text.size, field.ink).line_height;
        let line = text.line_height.unwrap_or_else(natural);
        let rows =
            move |count: u32| Length::Points((line * crate::text_scale()).round() * count as f32);
        let (least, most) = (field.min_lines, text.max_lines.take());
        let mut words = flex(Across);
        words.text = Some(text);
        words.background = Some(Prop::Fixed(Rgba::TRANSPARENT));
        if field.writes.is_some() {
            words.layout.padding[2] = CARET_WIDTH;
        }
        if field.multiline && most.is_none() {
            let layout = &mut words.layout;
            (layout.grow, layout.shrink) = (1.0, 1.0);
            layout.set(Side::LeastWidth, Length::Points(0.0));
            let lines = move |style: &mut Style| style.set(Side::LeastHeight, rows(least));
            words.restyles.push(Box::new(lines));
            self.children.push(words);
            return Some(field);
        }
        let mut inside = match field.multiline {
            true => scroll(),
            false => horizontal_scroll(),
        };
        let layout = &mut inside.layout;
        layout.grow = 1.0;
        if field.multiline {
            layout.set(Side::LeastWidth, Length::Points(0.0));
            let most = most.map(|most| most.max(least));
            inside.restyles.push(Box::new(move |style: &mut Style| {
                style.set(Side::LeastHeight, rows(least));
                if let Some(most) = most {
                    style.set(Side::MostHeight, rows(most));
                }
            }));
        } else {
            layout.align = Align::Center;
            words.layout.set(Side::LeastWidth, Length::Part(1.0));
            inside = inside.overscroll(false);
        }
        inside.children.push(words);
        self.children.push(inside);
        Some(field)
    }

    fn layout_prop<T: 'static, Kind>(
        mut self,
        value: impl IntoProp<T, Kind>,
        apply: fn(&mut Style, T),
    ) -> Self {
        match value.into_prop().0 {
            Prop::Fixed(value) => apply(&mut self.layout, value),
            Prop::Reactive(value) => self
                .restyles
                .push(Box::new(move |style| apply(style, value()))),
        }
        self
    }

    fn face(mut self, change: impl FnOnce(&mut FaceSpec)) -> Self {
        if let Some(text) = &mut self.text {
            change(text.face.get_or_insert_default());
        }
        self
    }

    fn length<Kind>(
        mut self,
        side: Side,
        length: fn(f32) -> Length,
        value: impl IntoProp<f32, Kind>,
    ) -> Self {
        match value.into_prop().0 {
            Prop::Fixed(value) => self.layout.set(side, length(value)),
            Prop::Reactive(value) => self
                .restyles
                .push(Box::new(move |style| style.set(side, length(value())))),
        }
        self
    }

    pub fn width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Width, Length::Points, pixels)
    }

    pub fn height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Height, Length::Points, pixels)
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        self.width(width).height(height)
    }

    /// As wide as a part of the parent, from 0 to 1.
    pub fn width_fraction<Kind>(self, part: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Width, Length::Part, part)
    }

    /// As tall as a part of the parent, from 0 to 1.
    pub fn height_fraction<Kind>(self, part: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Height, Length::Part, part)
    }

    pub fn min_width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::LeastWidth, Length::Points, pixels)
    }

    pub fn max_width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::MostWidth, Length::Points, pixels)
    }

    pub fn min_height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::LeastHeight, Length::Points, pixels)
    }

    pub fn max_height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::MostHeight, Length::Points, pixels)
    }

    /// Takes up all of the parent's space.
    pub fn fill(self) -> Self {
        self.width_fraction(1.0).height_fraction(1.0)
    }

    pub fn grow<Kind>(self, factor: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(factor, |style, factor| style.grow = factor)
    }

    /// How much the element yields when its siblings do not fit; the default is zero, as in Yoga.
    pub fn shrink<Kind>(self, factor: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(factor, |style, factor| style.shrink = factor)
    }

    /// Takes a share of the parent's room among the siblings that do, whatever is in each one.
    pub fn flex<Kind>(self, share: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(share, |style, share| {
            (style.grow, style.shrink) = (share, 1.0);
            style.set(Side::Basis, Length::Points(0.0));
            for least in [Side::LeastWidth, Side::LeastHeight] {
                if style.length(least) == Length::Auto {
                    style.set(least, Length::Points(0.0));
                }
            }
        })
    }

    /// While true, the element and its children leave the layout and the screen.
    pub fn hidden<Kind>(self, hidden: impl IntoProp<bool, Kind>) -> Self {
        self.layout_prop(hidden, |style, hidden| style.hidden = hidden)
    }

    pub fn wrap(mut self) -> Self {
        self.layout.wraps = true;
        self
    }

    pub fn padding<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.padding = [pixels; 4])
    }

    /// Padding with its own amount on each side.
    pub fn padding_edges<Kind>(self, insets: impl IntoProp<Insets, Kind>) -> Self {
        self.layout_prop(insets, |style, insets| {
            style.padding = [insets.left, insets.top, insets.right, insets.bottom];
        })
    }

    /// The lines a `text_area` has room for even when its text has fewer.
    pub fn min_lines(mut self, lines: u32) -> Self {
        if let Some(field) = &mut self.field {
            field.min_lines = lines.max(1);
        }
        self
    }

    /// What a field shows, fainter, while it is empty.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        if let Some(field) = &mut self.field {
            field.placeholder = text.into();
        }
        self
    }

    /// Called with the text of a field on Enter, which takes command as well in a `text_area`.
    pub fn on_submit(mut self, handler: impl FnMut(&str) + 'static) -> Self {
        if let Some(field) = &mut self.field {
            field.on_submit = Some(Box::new(handler));
        }
        self
    }

    /// Gives a field the focus, or takes it, as `focused` is set; it follows as the user moves it.
    pub fn focused(mut self, focused: Signal<bool>) -> Self {
        if let Some(field) = &mut self.field {
            field.focused = Some(focused);
        }
        self
    }

    /// The kind of text a field takes, for the soft keyboard of the platform.
    pub fn keyboard(mut self, keyboard: Keyboard) -> Self {
        if let Some(field) = &mut self.field {
            field.keyboard = keyboard;
        }
        self
    }

    /// The color of a field's caret, of what is selected and of its handles; its text's, if not set.
    pub fn tint(self, color: Rgba) -> Self {
        self.face(|face| face.tint = Some(color))
    }

    /// Shows a mark per character of a `text_input`, which is then neither copied nor read out.
    pub fn secure(mut self) -> Self {
        if let Some(field) = &mut self.field {
            field.secure = true;
        }
        self
    }

    /// Keeps the header of the section at the top of a `section_list` there, until the next pushes it.
    pub fn sticky_headers(mut self) -> Self {
        if let Some(rows) = self.scroll.as_mut().and_then(|scroll| scroll.rows.as_mut()) {
            rows.sticky = true;
        }
        self
    }

    /// Has a field take no writing: it is selected and copied, and brings no keyboard nor caret.
    pub fn read_only(mut self) -> Self {
        if let Some(field) = &mut self.field {
            field.writes = None;
        }
        self
    }

    /// Lets a `text` be selected and copied, as a `text_area` that is `read_only`.
    pub fn selectable(mut self) -> Self {
        let text = self.text.as_mut().filter(|_| self.field.is_none());
        let Some(Content::Words(words)) = text.map(|text| &mut text.content) else {
            return self;
        };
        let shows = std::mem::replace(words, Prop::Fixed(String::new()));
        self.field = Some(Box::new(FieldSpec {
            multiline: true,
            ..FieldSpec::new(shows, None)
        }));
        self
    }

    pub fn fit(mut self, fit: Fit) -> Self {
        if let Some(Filling::Picture(picture)) = self.filling.as_deref_mut() {
            picture.fit = fit;
        }
        self
    }

    /// Width over height: with one side set, the other follows.
    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.layout.ratio = ratio;
        self
    }

    /// What assistive technologies call the element, in place of the text inside it.
    pub fn accessibility_label(mut self, label: impl Into<String>) -> Self {
        self.access.get_or_insert_default().label = Some(label.into());
        self
    }

    /// What assistive technologies take the element for, when it is not what it looks like.
    pub fn accessibility_role(mut self, role: Role) -> Self {
        self.access.get_or_insert_default().role = Some(role);
        self
    }

    /// Has assistive technologies read the element as a switch, on while `checked` reads true.
    pub fn accessibility_checked(mut self, checked: impl Fn() -> bool + 'static) -> Self {
        self.access.get_or_insert_default().checked = Some(Box::new(checked));
        self
    }

    /// Has assistive technologies read the element as off, and not activate it, while `off` is true.
    pub fn accessibility_off(mut self, off: impl Fn() -> bool + 'static) -> Self {
        self.access.get_or_insert_default().off = Some(Box::new(off));
        self
    }

    /// Has assistive technologies read the element as the one picked, as a tab, while `picked` is.
    pub fn accessibility_picked(mut self, picked: impl Fn() -> bool + 'static) -> Self {
        self.access.get_or_insert_default().picked = Some(Box::new(picked));
        self
    }

    /// What assistive technologies read as the element's value, as a slider's.
    pub fn accessibility_value(mut self, value: impl Fn() -> String + 'static) -> Self {
        self.access.get_or_insert_default().value = Some(Box::new(value));
        self
    }

    /// Has assistive technologies step the element's value up, `true`, or down, as a slider's.
    pub fn on_step(mut self, step: impl FnMut(bool) + 'static) -> Self {
        self.handlers.get_or_insert_default().step = Some(Box::new(step));
        self
    }

    /// Leaves the element and everything in it out of what assistive technologies read.
    pub fn accessibility_hidden(mut self) -> Self {
        self.access.get_or_insert_default().hidden = true;
        self
    }

    /// Places the element by its insets inside its parent, above everything in the flow.
    pub fn absolute(mut self) -> Self {
        self.layout.absolute = true;
        self.overlay = true;
        self
    }

    pub fn top<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Top, Length::Points, pixels)
    }

    pub fn right<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Right, Length::Points, pixels)
    }

    pub fn bottom<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Bottom, Length::Points, pixels)
    }

    pub fn left<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Left, Length::Points, pixels)
    }

    /// The same distance from every edge of the parent, for an absolute element that covers it.
    pub fn inset(self, pixels: f32) -> Self {
        self.top(pixels).right(pixels).bottom(pixels).left(pixels)
    }

    pub fn margin_auto(mut self) -> Self {
        self.layout.margin_auto = true;
        self
    }

    pub fn gap<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.gap = pixels)
    }

    /// Where the children sit across the row or the column, which they fill by default.
    pub fn align(mut self, align: Align) -> Self {
        self.layout.align = align;
        self
    }

    /// Where the element sits across its parent, whatever that says of its children.
    pub fn align_self(mut self, align: Align) -> Self {
        self.layout.align_self = Some(align);
        self
    }

    /// Where the children sit along the row or the column, when they leave room.
    pub fn justify(mut self, justify: Justify) -> Self {
        self.layout.justify = justify;
        self
    }

    /// Puts the children in the middle, both ways.
    pub fn center(self) -> Self {
        self.align(Align::Center).justify(Justify::Center)
    }

    pub fn background<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.background = Some(color.into_prop().0);
        self
    }

    /// Fills the element with a gradient, in place of a background.
    pub fn gradient<Kind>(mut self, gradient: impl IntoProp<Gradient, Kind>) -> Self {
        self.trim.get_or_insert_default().gradient = Some(gradient.into_prop().0);
        self
    }

    /// Paints a shadow of the element's box under it, which taps go through.
    pub fn shadow<Kind>(mut self, shadow: impl IntoProp<Shadow, Kind>) -> Self {
        self.trim.get_or_insert_default().shadow = Some(shadow.into_prop().0);
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.round.0 = radius;
        self
    }

    /// Rounds only `corners` by the radius, and leaves the others square.
    pub fn corners(mut self, corners: Corners) -> Self {
        self.round.1 = corners;
        self
    }

    pub fn border<Kind>(mut self, width: f32, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.border = (width, color.into_prop().0);
        self
    }

    /// Paints a line inside each side as wide as `widths` say, besides the ones it already has.
    pub fn border_edges<Kind>(mut self, widths: Insets, color: impl IntoProp<Rgba, Kind>) -> Self {
        let edges = &mut self.trim.get_or_insert_default().edges;
        edges.push((widths, color.into_prop().0));
        self
    }

    /// Sets the text in fonts the app brings, and what those lack in the system's.
    pub fn font(self, family: &'static FontFamily) -> Self {
        self.face(|face| face.font = Some(family))
    }

    pub fn font_size(mut self, pixels: f32) -> Self {
        if let Some(text) = &mut self.text {
            text.size = pixels;
        }
        self
    }

    pub fn color<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        if let Some(text) = &mut self.text {
            text.color = color.into_prop().0;
        }
        self
    }

    /// Distance between baselines; a quarter more than the font size, rounded, when not set.
    pub fn line_height(mut self, pixels: f32) -> Self {
        if let Some(text) = &mut self.text {
            text.line_height = Some(pixels);
        }
        self
    }

    pub fn weight(mut self, weight: Weight) -> Self {
        if let Some(text) = &mut self.text {
            text.weight = weight;
        }
        self
    }

    pub fn bold(self) -> Self {
        self.weight(Weight::BOLD)
    }

    pub fn italic(mut self) -> Self {
        if let Some(text) = &mut self.text {
            text.italic = true;
        }
        self
    }

    /// Puts so many points more after each letter, or takes them away.
    pub fn letter_spacing(self, points: f32) -> Self {
        self.face(|face| face.letter_spacing = points)
    }

    /// Has every digit as wide as any other, so that a number that changes stays where it is.
    pub fn tabular_figures(self) -> Self {
        self.face(|face| face.tabular = true)
    }

    /// Where each line of the text sits across the element's width.
    pub fn text_align(mut self, align: TextAlign) -> Self {
        if let Some(text) = &mut self.text {
            text.align = align;
        }
        self
    }

    /// Shows at most `lines` lines, the last with an ellipsis for what is left out; a field scrolls.
    pub fn max_lines(mut self, lines: u32) -> Self {
        if let Some(text) = &mut self.text {
            text.max_lines = Some(lines.max(1));
        }
        self
    }

    /// Moves the element and what is in it by points across and down, with no layout.
    pub fn offset<Kind>(mut self, by: impl IntoProp<[f32; 2], Kind>) -> Self {
        self.motion.get_or_insert_default().offset = Some(by.into_prop().0);
        self
    }

    /// How much of the element and what is in it shows, from 0 to 1, with no layout.
    pub fn opacity<Kind>(mut self, opacity: impl IntoProp<f32, Kind>) -> Self {
        self.motion.get_or_insert_default().opacity = Some(opacity.into_prop().0);
        self
    }

    /// Grows the element and what is in it about its center, with no layout or new rasters.
    pub fn scale<Kind>(mut self, by: impl IntoProp<f32, Kind>) -> Self {
        self.motion.get_or_insert_default().scale = Some(by.into_prop().0);
        self
    }

    /// Turns the element and what is in it clockwise about its center, with no layout.
    pub fn rotation<Kind>(mut self, radians: impl IntoProp<f32, Kind>) -> Self {
        self.motion.get_or_insert_default().rotation = Some(radians.into_prop().0);
        self
    }

    /// Moves the element and what is in it by multiples of its own size, with no layout.
    pub fn slide<Kind>(mut self, by: impl IntoProp<[f32; 2], Kind>) -> Self {
        self.motion.get_or_insert_default().slide = Some(by.into_prop().0);
        self
    }

    /// Has the element spring to its place and its size whenever layout gives it others in what it
    /// is in. What is in it is where it will be at once, and cut where the box ends on the way.
    pub fn animate_layout(mut self, model: Spring) -> Self {
        let [aside, stretch] = [(); 2].map(|()| [signal(0.0), signal(0.0)]);
        self.motion.get_or_insert_default().shift = Some(Shift {
            aside,
            stretch,
            model,
        });
        self
    }

    /// Tells the rows of a list from one another by what `key` gives for each index, for each row to
    /// go with what it shows when the list changes. A row with `animate_layout` springs to its
    /// place, and one with `transition` comes and leaves; what is in sight stays where it is when
    /// rows come or go above it.
    pub fn keys<K: Hash>(mut self, key: impl Fn(usize) -> K + 'static) -> Self {
        let rows = self.scroll.as_mut().and_then(|scroll| scroll.rows.as_mut());
        if let Some(rows) = rows {
            rows.keys = Some(Rc::new(move |index| FxBuildHasher.hash_one(key(index))));
        }
        self
    }

    /// Shows how far content has scrolled at the trailing edge, while there is more than fits.
    pub fn scroll_indicator(mut self, color: Rgba) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.indicator = Some(color);
        }
        self
    }

    /// Enables the elastic touch response at scroll edges, on by default on iOS.
    pub fn overscroll(mut self, enabled: bool) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.elastic = enabled;
        }
        self
    }

    /// Has a scroll element come to rest a box at a time; a throw goes on to the next one.
    pub fn paged(mut self) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.paged = true;
        }
        self
    }

    /// Ties how far a scroll element has scrolled, in points, to a signal, both ways.
    pub fn position(mut self, position: Signal<f64>) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.position = Some(position);
        }
        self
    }

    pub fn on_tap(mut self, handler: impl FnMut() + 'static) -> Self {
        self.handlers.get_or_insert_default().tap = Some(Box::new(handler));
        self
    }

    /// Calls `handler` at the second of two taps in the same place; `on_tap` hears both.
    pub fn on_double_tap(mut self, handler: impl FnMut(Tapped) + 'static) -> Self {
        self.handlers.get_or_insert_default().double_tap = Some(Box::new(handler));
        self
    }

    /// Calls `handler` when a pointer goes down on the element, and when it lifts or drags away.
    pub fn on_press(mut self, handler: impl FnMut(bool) + 'static) -> Self {
        self.handlers.get_or_insert_default().press = Some(Box::new(handler));
        self
    }

    /// Calls `handler` once a pointer has stayed down and still for half a second; no tap follows.
    pub fn on_long_press(mut self, handler: impl FnMut() + 'static) -> Self {
        self.handlers.get_or_insert_default().long_press = Some(Box::new(handler));
        self
    }

    /// Calls `handler` as a pointer drags the element along `axis`, in place of a tap or a scroll.
    pub fn on_pan(self, axis: PanAxis, handler: impl FnMut(Pan) + 'static) -> Self {
        self.on_pan_while(axis, |_| true, handler)
    }

    /// As `on_pan`, for a pointer that sets off as far as `when` takes, which only reads signals.
    pub(crate) fn on_pan_while(
        mut self,
        axis: PanAxis,
        when: impl Fn([f32; 2]) -> bool + 'static,
        handler: impl FnMut(Pan) + 'static,
    ) -> Self {
        self.handlers.get_or_insert_default().pan = Some(PanSpec {
            axis,
            when: Box::new(when),
            handler: Box::new(handler),
        });
        self
    }

    /// Calls `handler` as two fingers move, enlarge or turn the element, in place of all else.
    pub fn on_pinch(mut self, handler: impl FnMut(Pinch) + 'static) -> Self {
        self.handlers.get_or_insert_default().pinch = Some(Box::new(handler));
        self
    }

    /// Keeps one child per item, by key and in order, after the element's other children.
    pub fn each<T: 'static, K: Eq + Hash + 'static>(
        mut self,
        items: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        child: impl Fn(T) -> Element + 'static,
    ) -> Self {
        let child = Rc::new(child);
        let mut ids: FxHashMap<K, u32> = FxHashMap::default();
        let mut next = 0_u32;
        let list = move || {
            let items = items();
            let mut seen = FxHashMap::with_capacity_and_hasher(items.len(), Default::default());
            let mut list: KeyedList = Vec::with_capacity(items.len());
            for item in items {
                let key = key(&item);
                if seen.contains_key(&key) {
                    continue;
                }
                let id = match ids.get(&key) {
                    Some(id) => {
                        list.push((*id, None));
                        *id
                    }
                    None => {
                        let child = Rc::clone(&child);
                        list.push((next, Some(Box::new(move || child(item)))));
                        next += 1;
                        next - 1
                    }
                };
                seen.insert(key, id);
            }
            ids = seen;
            list
        };
        self.keyed = Some(KeyedSpec {
            list: Box::new(list),
        });
        self
    }

    pub fn child(mut self, child: Element) -> Self {
        self.children.push(child);
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = Element>) -> Self {
        self.children.extend(children);
        self
    }
}
