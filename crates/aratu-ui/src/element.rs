use std::collections::HashMap;
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use aratu_reactive::{Signal, signal};
use aratu_scene::{Corners, Image, Rgba};
use aratu_shell::Role;
use aratu_shell::{Insets, Keyboard};
use aratu_text::{Align as TextAlign, TextStyle, Weight};
use taffy::Overflow;
use taffy::prelude::{
    AlignItems, Display, FlexDirection, JustifyContent, Style, TaffyAuto, length, percent,
};

use crate::Spring;
use crate::heights::Heights;
use crate::host::{
    CARET_WIDTH, DoubleTap, Pan, PanAxis, PanSpec, Pinch, PinchHandler, Press, Step, Tap, Tapped,
};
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

/// Where an image comes from; elements with the same bytes or file share one decoded image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageSource {
    Pixels(Image),
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
    File(PathBuf),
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

/// Where the children of a row or a column sit across it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Baseline,
    #[default]
    Stretch,
}

/// Where the children of a row or a column sit along it, when they leave room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    Between,
    Around,
    Evenly,
}

impl From<Align> for AlignItems {
    fn from(align: Align) -> Self {
        match align {
            Align::Start => Self::FLEX_START,
            Align::Center => Self::CENTER,
            Align::End => Self::FLEX_END,
            Align::Baseline => Self::BASELINE,
            Align::Stretch => Self::STRETCH,
        }
    }
}

impl From<Justify> for JustifyContent {
    fn from(justify: Justify) -> Self {
        match justify {
            Justify::Start => Self::FLEX_START,
            Justify::Center => Self::CENTER,
            Justify::End => Self::FLEX_END,
            Justify::Between => Self::SPACE_BETWEEN,
            Justify::Around => Self::SPACE_AROUND,
            Justify::Evenly => Self::SPACE_EVENLY,
        }
    }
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
    pub(crate) trim: Option<Box<TrimSpec>>,
    pub(crate) on_tap: Option<Tap>,
    pub(crate) on_press: Option<Press>,
    pub(crate) on_long_press: Option<Tap>,
    pub(crate) on_double_tap: Option<DoubleTap>,
    pub(crate) on_pan: Option<PanSpec>,
    pub(crate) on_pinch: Option<PinchHandler>,
    pub(crate) on_step: Option<Step>,
    pub(crate) text: Option<TextSpec>,
    pub(crate) field: Option<FieldSpec>,
    pub(crate) tint: Option<Rgba>,
    pub(crate) picture: Option<PictureSpec>,
    pub(crate) scrolls: Option<Axis>,
    pub(crate) elastic: bool,
    pub(crate) paged: bool,
    pub(crate) indicator: Option<Rgba>,
    pub(crate) offset: Option<Prop<[f32; 2]>>,
    pub(crate) opacity: Option<Prop<f32>>,
    pub(crate) scale: Option<Prop<f32>>,
    pub(crate) rotation: Option<Prop<f32>>,
    pub(crate) slide: Option<Prop<[f32; 2]>>,
    pub(crate) shift: Option<Shift>,
    pub(crate) passage: Option<Passage>,
    pub(crate) overlay: bool,
    pub(crate) access: Option<AccessSpec>,
    pub(crate) position: Option<Signal<f64>>,
    pub(crate) rows: Option<RowSpec>,
    pub(crate) region: Option<RegionSpec>,
    pub(crate) keyed: Option<KeyedSpec>,
    pub(crate) children: Vec<Element>,
}

/// What an element paints beyond a fill and a border all around, which few do.
#[derive(Default)]
pub(crate) struct TrimSpec {
    pub(crate) gradient: Option<Prop<Gradient>>,
    pub(crate) shadow: Option<Prop<Shadow>>,
    pub(crate) edges: Vec<(Insets, Prop<Rgba>)>,
}

/// How far across and down an element is from the place layout gave it, and how it springs there.
#[derive(Clone, Copy)]
pub(crate) struct Shift {
    pub(crate) aside: [Signal<f32>; 2],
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

/// The rows of a `list`: how many, how tall, and how to build the one that shows an index.
pub(crate) struct RowSpec {
    pub(crate) heights: Prop<Heights>,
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

pub(crate) struct PictureSpec {
    pub(crate) source: Prop<ImageSource>,
    pub(crate) fit: Fit,
}

pub(crate) struct TextSpec {
    pub(crate) content: Prop<String>,
    pub(crate) size: f32,
    pub(crate) line_height: Option<f32>,
    pub(crate) color: Prop<Rgba>,
    pub(crate) weight: Weight,
    pub(crate) italic: bool,
    pub(crate) align: TextAlign,
    pub(crate) max_lines: Option<u32>,
    pub(crate) letter_spacing: f32,
    pub(crate) tabular: bool,
}

fn flex(direction: FlexDirection) -> Element {
    Element {
        layout: Style {
            display: Display::Flex,
            position: taffy::Position::Relative,
            flex_direction: direction,
            flex_shrink: 0.0,
            ..Style::default()
        },
        restyles: Vec::new(),
        background: None,
        round: (0.0, Corners::ALL),
        border: (0.0, Prop::Fixed(Rgba::TRANSPARENT)),
        trim: None,
        on_tap: None,
        on_press: None,
        on_long_press: None,
        on_double_tap: None,
        on_pan: None,
        on_pinch: None,
        on_step: None,
        text: None,
        field: None,
        tint: None,
        picture: None,
        scrolls: None,
        elastic: cfg!(target_os = "ios"),
        paged: false,
        indicator: None,
        offset: None,
        opacity: None,
        scale: None,
        rotation: None,
        slide: None,
        shift: None,
        passage: None,
        overlay: false,
        access: None,
        position: None,
        rows: None,
        region: None,
        keyed: None,
        children: Vec::new(),
    }
}

pub fn row() -> Element {
    flex(FlexDirection::Row)
}

pub fn column() -> Element {
    flex(FlexDirection::Column)
}

/// A column that scrolls: its children keep their height and show only inside its box.
pub fn scroll() -> Element {
    let mut element = flex(FlexDirection::Column);
    element.layout.overflow.y = Overflow::Scroll;
    element.layout.flex_shrink = 1.0;
    element.scrolls = Some(Axis::Vertical);
    element
}

/// A row that scrolls horizontally while its children keep their widths.
pub fn horizontal_scroll() -> Element {
    let mut element = flex(FlexDirection::Row);
    element.layout.overflow.x = Overflow::Scroll;
    element.layout.flex_shrink = 1.0;
    element.scrolls = Some(Axis::Horizontal);
    element
}

/// Mounts what `child` builds while `when` is true, and disposes of all of it when it is not.
pub fn show(when: impl Fn() -> bool + 'static, child: impl Fn() -> Element + 'static) -> Element {
    let mut element = flex(FlexDirection::Column);
    element.layout.display = Display::None;
    element.region = Some(RegionSpec {
        when: Box::new(when),
        build: Rc::new(child),
    });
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
    element.rows = Some(RowSpec {
        heights,
        build: Rc::new(row),
        heads: None,
        sticky: false,
    });
    element
}

/// An image decoded at the size its box has; give it a size, or a side and an aspect ratio.
pub fn image<Kind>(source: impl IntoProp<ImageSource, Kind>) -> Element {
    let mut element = flex(FlexDirection::Row);
    element.picture = Some(PictureSpec {
        source: source.into_prop().0,
        fit: Fit::Cover,
    });
    element
}

/// A one-line field that shows and writes `value`, with the text properties of `text`.
pub fn text_input(value: Signal<String>) -> Element {
    let mut element = text(String::new());
    let shows = Prop::Reactive(Box::new(move || value.get()));
    element.field = Some(FieldSpec::new(shows, Some(value)));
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
    let mut element = flex(FlexDirection::Row);
    element.text = Some(TextSpec {
        content: content.into_prop().0,
        size: 16.0,
        line_height: None,
        color: Prop::Fixed(Rgba::BLACK),
        weight: Weight::REGULAR,
        italic: false,
        align: TextAlign::Start,
        max_lines: None,
        letter_spacing: 0.0,
        tabular: false,
    });
    element
}

impl Element {
    /// Takes how the element springs to its place, and leaves what that moves it by in its offset.
    pub(crate) fn take_shift(&mut self) -> Option<Shift> {
        let shift = self.shift.take()?;
        let offset = self.offset.take();
        let [across, down] = shift.aside;
        self.offset = Some(Prop::Reactive(Box::new(move || {
            let [x, y] = match &offset {
                Some(Prop::Fixed(by)) => *by,
                Some(Prop::Reactive(by)) => by(),
                None => [0.0, 0.0],
            };
            [x + across.get(), y + down.get()]
        })));
        Some(shift)
    }

    /// Takes a field out of its element and leaves its text inside, in a scroll element if it scrolls.
    pub(crate) fn take_field(&mut self) -> Option<FieldSpec> {
        let mut field = self.field.take()?;
        let mut text = self.text.take()?;
        match std::mem::replace(&mut text.color, Prop::Fixed(field.ink)) {
            Prop::Fixed(ink) => (field.ink, text.color) = (ink, Prop::Fixed(ink)),
            Prop::Reactive(inks) => field.inks = Some(inks),
        }
        field.tint = self.tint.take();
        let natural = || TextStyle::new(text.size, field.ink).line_height;
        let line = text.line_height.unwrap_or_else(natural);
        let rows = move |count: u32| length((line * crate::text_scale()).round() * count as f32);
        let (least, most) = (field.min_lines, text.max_lines.take());
        let mut words = flex(FlexDirection::Row);
        words.text = Some(text);
        words.background = Some(Prop::Fixed(Rgba::TRANSPARENT));
        if field.writes.is_some() {
            words.layout.padding.right = length(CARET_WIDTH);
        }
        if field.multiline && most.is_none() {
            let layout = &mut words.layout;
            (layout.flex_grow, layout.flex_shrink) = (1.0, 1.0);
            layout.min_size.width = length(0.0);
            let lines = move |style: &mut Style| style.min_size.height = rows(least);
            words.restyles.push(Box::new(lines));
            self.children.push(words);
            return Some(field);
        }
        let mut inside = match field.multiline {
            true => scroll(),
            false => horizontal_scroll(),
        };
        let layout = &mut inside.layout;
        layout.flex_grow = 1.0;
        if field.multiline {
            layout.min_size.width = length(0.0);
            let most = most.map(|most| most.max(least));
            inside.restyles.push(Box::new(move |style: &mut Style| {
                style.min_size.height = rows(least);
                if let Some(most) = most {
                    style.max_size.height = rows(most);
                }
            }));
        } else {
            layout.align_items = AlignItems::CENTER;
            words.layout.min_size.width = percent(1.0);
            inside.elastic = false;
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

    pub fn width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.size.width = length(pixels))
    }

    pub fn height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.size.height = length(pixels))
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        self.width(width).height(height)
    }

    /// As wide as a part of the parent, from 0 to 1.
    pub fn width_fraction<Kind>(self, part: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(part, |style, part| style.size.width = percent(part))
    }

    /// As tall as a part of the parent, from 0 to 1.
    pub fn height_fraction<Kind>(self, part: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(part, |style, part| style.size.height = percent(part))
    }

    pub fn min_width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| {
            style.min_size.width = length(pixels)
        })
    }

    pub fn max_width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| {
            style.max_size.width = length(pixels)
        })
    }

    pub fn min_height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| {
            style.min_size.height = length(pixels)
        })
    }

    pub fn max_height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| {
            style.max_size.height = length(pixels)
        })
    }

    /// Takes up all of the parent's space.
    pub fn fill(mut self) -> Self {
        self.layout.size.width = percent(1.0);
        self.layout.size.height = percent(1.0);
        self
    }

    pub fn grow<Kind>(self, factor: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(factor, |style, factor| style.flex_grow = factor)
    }

    /// How much the element yields when its siblings do not fit; the default is zero, as in Yoga.
    pub fn shrink<Kind>(self, factor: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(factor, |style, factor| style.flex_shrink = factor)
    }

    /// Takes a share of the parent's room among the siblings that do, whatever is in each one.
    pub fn flex<Kind>(self, share: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(share, |style, share| {
            (style.flex_grow, style.flex_shrink) = (share, 1.0);
            style.flex_basis = length(0.0);
            for least in [&mut style.min_size.width, &mut style.min_size.height] {
                if least.is_auto() {
                    *least = length(0.0);
                }
            }
        })
    }

    /// While true, the element and its children leave the layout and the screen.
    pub fn hidden<Kind>(self, hidden: impl IntoProp<bool, Kind>) -> Self {
        self.layout_prop(hidden, |style, hidden| {
            style.display = if hidden { Display::None } else { Display::Flex }
        })
    }

    pub fn wrap(mut self) -> Self {
        self.layout.flex_wrap = taffy::FlexWrap::Wrap;
        self
    }

    pub fn padding<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| {
            style.padding = taffy::Rect::length(pixels)
        })
    }

    /// Padding with its own amount on each side.
    pub fn padding_edges<Kind>(self, insets: impl IntoProp<Insets, Kind>) -> Self {
        self.layout_prop(insets, |style, insets| {
            style.padding = taffy::Rect {
                left: length(insets.left),
                right: length(insets.right),
                top: length(insets.top),
                bottom: length(insets.bottom),
            };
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
    pub fn tint(mut self, color: Rgba) -> Self {
        self.tint = Some(color);
        self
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
        if let Some(rows) = &mut self.rows {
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
        let Some(text) = self.text.as_mut().filter(|_| self.field.is_none()) else {
            return self;
        };
        let shows = std::mem::replace(&mut text.content, Prop::Fixed(String::new()));
        self.field = Some(FieldSpec {
            multiline: true,
            ..FieldSpec::new(shows, None)
        });
        self
    }

    pub fn fit(mut self, fit: Fit) -> Self {
        if let Some(picture) = &mut self.picture {
            picture.fit = fit;
        }
        self
    }

    /// Width over height: with one side set, the other follows.
    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.layout.aspect_ratio = Some(ratio);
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
        self.on_step = Some(Box::new(step));
        self
    }

    /// Leaves the element and everything in it out of what assistive technologies read.
    pub fn accessibility_hidden(mut self) -> Self {
        self.access.get_or_insert_default().hidden = true;
        self
    }

    /// Places the element by its insets inside its parent, above everything in the flow.
    pub fn absolute(mut self) -> Self {
        self.layout.position = taffy::Position::Absolute;
        self.overlay = true;
        self
    }

    pub fn top<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.inset.top = length(pixels))
    }

    pub fn right<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.inset.right = length(pixels))
    }

    pub fn bottom<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.inset.bottom = length(pixels))
    }

    pub fn left<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.inset.left = length(pixels))
    }

    /// The same distance from every edge of the parent, for an absolute element that covers it.
    pub fn inset(self, pixels: f32) -> Self {
        self.top(pixels).right(pixels).bottom(pixels).left(pixels)
    }

    pub fn margin_auto(mut self) -> Self {
        self.layout.margin = taffy::Rect::AUTO;
        self
    }

    pub fn gap<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| {
            style.gap = taffy::Size::length(pixels)
        })
    }

    /// Where the children sit across the row or the column, which they fill by default.
    pub fn align(mut self, align: Align) -> Self {
        self.layout.align_items = align.into();
        self
    }

    /// Where the element sits across its parent, whatever that says of its children.
    pub fn align_self(mut self, align: Align) -> Self {
        self.layout.align_self = Some(align.into());
        self
    }

    /// Where the children sit along the row or the column, when they leave room.
    pub fn justify(mut self, justify: Justify) -> Self {
        self.layout.justify_content = justify.into();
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
    pub fn letter_spacing(mut self, points: f32) -> Self {
        if let Some(text) = &mut self.text {
            text.letter_spacing = points;
        }
        self
    }

    /// Has every digit as wide as any other, so that a number that changes stays where it is.
    pub fn tabular_figures(mut self) -> Self {
        if let Some(text) = &mut self.text {
            text.tabular = true;
        }
        self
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
        self.offset = Some(by.into_prop().0);
        self
    }

    /// How much of the element and what is in it shows, from 0 to 1, with no layout.
    pub fn opacity<Kind>(mut self, opacity: impl IntoProp<f32, Kind>) -> Self {
        self.opacity = Some(opacity.into_prop().0);
        self
    }

    /// Grows the element and what is in it about its center, with no layout or new rasters.
    pub fn scale<Kind>(mut self, by: impl IntoProp<f32, Kind>) -> Self {
        self.scale = Some(by.into_prop().0);
        self
    }

    /// Turns the element and what is in it clockwise about its center, with no layout.
    pub fn rotation<Kind>(mut self, radians: impl IntoProp<f32, Kind>) -> Self {
        self.rotation = Some(radians.into_prop().0);
        self
    }

    /// Moves the element and what is in it by multiples of its own size, with no layout.
    pub fn slide<Kind>(mut self, by: impl IntoProp<[f32; 2], Kind>) -> Self {
        self.slide = Some(by.into_prop().0);
        self
    }

    /// Has the element spring to its place whenever layout gives it another in what it is in.
    pub fn animate_layout(mut self, model: Spring) -> Self {
        let aside = [signal(0.0), signal(0.0)];
        self.shift = Some(Shift { aside, model });
        self
    }

    /// Shows how far content has scrolled at the trailing edge, while there is more than fits.
    pub fn scroll_indicator(mut self, color: Rgba) -> Self {
        self.indicator = Some(color);
        self
    }

    /// Enables the elastic touch response at scroll edges, on by default on iOS.
    pub fn overscroll(mut self, enabled: bool) -> Self {
        self.elastic = enabled;
        self
    }

    /// Has a scroll element come to rest a box at a time; a throw goes on to the next one.
    pub fn paged(mut self) -> Self {
        self.paged = true;
        self
    }

    /// Ties how far a scroll element has scrolled, in points, to a signal, both ways.
    pub fn position(mut self, position: Signal<f64>) -> Self {
        self.position = Some(position);
        self
    }

    pub fn on_tap(mut self, handler: impl FnMut() + 'static) -> Self {
        self.on_tap = Some(Box::new(handler));
        self
    }

    /// Calls `handler` at the second of two taps in the same place; `on_tap` hears both.
    pub fn on_double_tap(mut self, handler: impl FnMut(Tapped) + 'static) -> Self {
        self.on_double_tap = Some(Box::new(handler));
        self
    }

    /// Calls `handler` when a pointer goes down on the element, and when it lifts or drags away.
    pub fn on_press(mut self, handler: impl FnMut(bool) + 'static) -> Self {
        self.on_press = Some(Box::new(handler));
        self
    }

    /// Calls `handler` once a pointer has stayed down and still for half a second; no tap follows.
    pub fn on_long_press(mut self, handler: impl FnMut() + 'static) -> Self {
        self.on_long_press = Some(Box::new(handler));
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
        self.on_pan = Some(PanSpec {
            axis,
            when: Box::new(when),
            handler: Box::new(handler),
        });
        self
    }

    /// Calls `handler` as two fingers move, enlarge or turn the element, in place of all else.
    pub fn on_pinch(mut self, handler: impl FnMut(Pinch) + 'static) -> Self {
        self.on_pinch = Some(Box::new(handler));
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
        let mut ids: HashMap<K, u32> = HashMap::new();
        let mut next = 0_u32;
        let list = move || {
            let items = items();
            let mut seen = HashMap::with_capacity(items.len());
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
