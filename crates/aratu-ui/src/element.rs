use aratu_scene::Rgba;
use taffy::prelude::{
    AlignItems, Display, FlexDirection, JustifyContent, Style, TaffyAuto, length, percent,
};

pub(crate) enum Prop<T> {
    Fixed(T),
    Reactive(Box<dyn Fn() -> T>),
}

/// Marca um valor fixo em `IntoProp`.
pub struct Fixed;

/// Marca uma closure reativa em `IntoProp`.
pub struct Reactive;

/// Aceita um valor ou uma closure que lê signals; a closure roda de novo quando eles mudam.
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

impl<T, F: Fn() -> T + 'static> IntoProp<T, Reactive> for F {
    fn into_prop(self) -> PropBox<T> {
        PropBox(Prop::Reactive(Box::new(self)))
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Axis {
    Width,
    Height,
}

/// A descrição de um elemento e dos seus filhos, consumida uma vez ao montar a tela.
pub struct Element {
    pub(crate) layout: Style,
    pub(crate) extents: Vec<(Axis, Box<dyn Fn() -> f32>)>,
    pub(crate) background: Option<Prop<Rgba>>,
    pub(crate) radius: f32,
    pub(crate) border: (f32, Rgba),
    pub(crate) on_tap: Option<Box<dyn FnMut()>>,
    pub(crate) text: Option<TextSpec>,
    pub(crate) children: Vec<Element>,
}

pub(crate) struct TextSpec {
    pub(crate) content: Prop<String>,
    pub(crate) size: f32,
    pub(crate) color: Rgba,
}

fn flex(direction: FlexDirection) -> Element {
    Element {
        layout: Style {
            display: Display::Flex,
            flex_direction: direction,
            ..Style::default()
        },
        extents: Vec::new(),
        background: None,
        radius: 0.0,
        border: (0.0, Rgba::TRANSPARENT),
        on_tap: None,
        text: None,
        children: Vec::new(),
    }
}

pub fn row() -> Element {
    flex(FlexDirection::Row)
}

pub fn column() -> Element {
    flex(FlexDirection::Column)
}

/// Um bloco de texto; aceita um literal ou uma closure que lê signals.
pub fn text<Kind>(content: impl IntoProp<String, Kind>) -> Element {
    let mut element = flex(FlexDirection::Row);
    element.text = Some(TextSpec {
        content: content.into_prop().0,
        size: 16.0,
        color: Rgba::BLACK,
    });
    element
}

impl Element {
    pub fn width<Kind>(mut self, pixels: impl IntoProp<f32, Kind>) -> Self {
        match pixels.into_prop().0 {
            Prop::Fixed(pixels) => self.layout.size.width = length(pixels),
            Prop::Reactive(pixels) => self.extents.push((Axis::Width, pixels)),
        }
        self
    }

    pub fn height<Kind>(mut self, pixels: impl IntoProp<f32, Kind>) -> Self {
        match pixels.into_prop().0 {
            Prop::Fixed(pixels) => self.layout.size.height = length(pixels),
            Prop::Reactive(pixels) => self.extents.push((Axis::Height, pixels)),
        }
        self
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        self.width(width).height(height)
    }

    /// Ocupa todo o espaço do pai.
    pub fn fill(mut self) -> Self {
        self.layout.size.width = percent(1.0);
        self.layout.size.height = percent(1.0);
        self
    }

    pub fn grow(mut self, factor: f32) -> Self {
        self.layout.flex_grow = factor;
        self
    }

    pub fn wrap(mut self) -> Self {
        self.layout.flex_wrap = taffy::FlexWrap::Wrap;
        self
    }

    pub fn padding(mut self, pixels: f32) -> Self {
        self.layout.padding = taffy::Rect::length(pixels);
        self
    }

    pub fn margin_auto(mut self) -> Self {
        self.layout.margin = taffy::Rect::AUTO;
        self
    }

    pub fn gap(mut self, pixels: f32) -> Self {
        self.layout.gap = taffy::Size::length(pixels);
        self
    }

    pub fn center(mut self) -> Self {
        self.layout.align_items = AlignItems::CENTER;
        self.layout.justify_content = JustifyContent::CENTER;
        self
    }

    pub fn background<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.background = Some(color.into_prop().0);
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn border(mut self, width: f32, color: Rgba) -> Self {
        self.border = (width, color);
        self
    }

    pub fn font_size(mut self, pixels: f32) -> Self {
        if let Some(text) = &mut self.text {
            text.size = pixels;
        }
        self
    }

    pub fn color(mut self, color: Rgba) -> Self {
        if let Some(text) = &mut self.text {
            text.color = color;
        }
        self
    }

    pub fn on_tap(mut self, handler: impl FnMut() + 'static) -> Self {
        self.on_tap = Some(Box::new(handler));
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
