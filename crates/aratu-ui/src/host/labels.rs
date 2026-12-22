//! The texts of the screen: what they say, and how they are measured and broken into rows.

use std::ops::Range;

use aratu_layout::{AvailableWidth, Measure};
use aratu_scene::{GlyphStyle, ImageStyle, LayerId, Rect, Rgba, Scene};
use aratu_text::{EmittedGlyph, FontFamily, Icon, Paragraph, TextStyle, TextSystem};

use super::Host;
use super::bindings::Binding;
use super::light::{Kept, Thing};
use super::surroundings::scale_now;
use crate::element::props::Prop;
use crate::element::texts::{Content, FaceSpec, TextSpec};

/// Maximum combined string and glyph capacity kept by a vacant label slot.
pub(super) const VACANT_LABEL_BYTES: usize = 4096;

/// The texts of a screen, as its layout measures them.
struct Texts<'a> {
    label_of: &'a [Option<usize>],
    labels: &'a mut [Option<Label>],
    text: Option<&'a mut TextSystem>,
}

impl Texts<'_> {
    fn measure(
        &mut self,
        node: usize,
        ask: impl FnOnce(&mut TextSystem, &mut Paragraph) -> f32,
    ) -> f32 {
        let label = self.label_of[node].and_then(|label| self.labels[label].as_mut());
        match (label, self.text.as_deref_mut()) {
            (Some(label), Some(text)) => ask(text, &mut label.paragraph),
            _ => 0.0,
        }
    }
}

impl Measure for Texts<'_> {
    fn width(&mut self, node: usize, room: AvailableWidth) -> f32 {
        self.measure(node, |text, paragraph| {
            let limit = match room {
                AvailableWidth::MinContent => Some(paragraph.min_width()),
                AvailableWidth::MaxContent => None,
                AvailableWidth::Definite(width) => Some(width),
            };
            text.size_at(paragraph, limit).0.ceil()
        })
    }

    fn height(&mut self, node: usize, width: f32) -> f32 {
        self.measure(node, |text, paragraph| {
            text.size_at(paragraph, Some(width)).1
        })
    }

    fn baseline(&mut self, node: usize, width: f32) -> f32 {
        self.measure(node, |text, paragraph| {
            text.baseline_at(paragraph, Some(width))
        })
    }
}

/// A block of text: its content and box, and the glyphs some rows of it have in the scene.
pub(super) struct Label {
    pub(super) content: String,
    written: [f32; 3],
    pub(super) paragraph: Paragraph,
    pub(super) glyphs: Vec<Kept<GlyphStyle>>,
    pub(super) pictures: Vec<Kept<ImageStyle>>,
    pub(super) rows: Range<usize>,
    pub(super) shown_for: Option<(Option<f32>, f32)>,
    pub(super) drawn_at: [f32; 2],
    pub(super) origin: [f32; 2],
    pub(super) frame: Rect,
    pub(super) layer: LayerId,
    pub(super) pane: Option<usize>,
}

/// The texts that are mounted, and what shapes and measures them.
#[derive(Default)]
pub(super) struct Labels {
    pub(super) of_node: Vec<Option<usize>>,
    pub(super) all: Vec<Option<Label>>,
    pub(super) free: Vec<usize>,
    pub(super) system: Option<TextSystem>,
    pub(super) font: Option<&'static FontFamily>,
    pub(super) emitted: Vec<EmittedGlyph>,
    pub(super) recolored: Vec<usize>,
}

impl Host {
    /// Gives a node the text its spec tells of, in a slot that is free or new.
    pub(super) fn add_label(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        spec: TextSpec,
        bindings: &mut Vec<Binding>,
    ) {
        let (mut content, mut icon, mut spans) = (String::new(), None, None);
        match spec.content {
            Content::Words(Prop::Fixed(words)) => content = words,
            Content::Words(Prop::Reactive(words)) => bindings.push(Binding::Text(node, words)),
            Content::Icon(shown) => match *shown {
                Prop::Fixed(shown) => icon = Some(shown),
                Prop::Reactive(shown) => {
                    bindings.push(Binding::Icon(node, shown));
                    icon = Some(Icon::new(""));
                }
            },
            Content::Spans(shown) => spans = Some(*shown),
        }
        let color = match spec.color {
            Prop::Fixed(color) => color,
            Prop::Reactive(color) => {
                bindings.push(Binding::Ink(node, color));
                Rgba::TRANSPARENT
            }
        };
        let line_height = spec
            .line_height
            .unwrap_or_else(|| TextStyle::new(spec.size, color).line_height);
        let face = spec.face.map_or_else(FaceSpec::default, |face| *face);
        let written = [spec.size, line_height, face.letter_spacing];
        let style = TextStyle {
            family: face.font,
            weight: spec.weight,
            italic: spec.italic,
            align: spec.align,
            max_lines: spec.max_lines,
            tabular: face.tabular,
            ..scaled(TextStyle::new(spec.size, color), written, scale_now())
        };
        let layer = self.layer_in(scene, pane);
        let font = self.labels.font;
        let text = (self.labels.system).get_or_insert_with(|| text_system().with_family(font));
        let index = self.labels.free.pop().unwrap_or_else(|| {
            self.labels.all.push(None);
            self.labels.all.len() - 1
        });
        let label = self.labels.all[index].get_or_insert_with(|| Label {
            paragraph: Paragraph::new(style),
            content: String::new(),
            written,
            glyphs: Vec::new(),
            pictures: Vec::new(),
            rows: 0..0,
            shown_for: None,
            drawn_at: [0.0, 0.0],
            origin: [0.0, 0.0],
            frame: Rect::default(),
            layer,
            pane: None,
        });
        debug_assert!(label.glyphs.is_empty() && label.pictures.is_empty());
        match icon {
            Some(icon) => text.set_icon(&mut label.paragraph, icon, style),
            None => text.reset(&mut label.paragraph, &content, style),
        }
        (label.content, label.written) = (content, written);
        (label.layer, label.pane) = (layer, Some(pane));
        label.shown_for = None;
        self.hold(pane, Thing::Text(index));
        self.labels.of_node[node] = Some(index);
        if let Some(spans) = spans {
            self.show_spans(node, spans, bindings);
        }
    }

    /// Lays every text out again as much larger than written as `scale` says.
    pub(super) fn rescale_text(&mut self, scale: f32) {
        let Some(text) = self.labels.system.as_mut() else {
            return;
        };
        let mut laid = Vec::new();
        for (node, label) in self.labels.of_node.iter().enumerate() {
            let Some(label) = label.and_then(|label| self.labels.all[label].as_mut()) else {
                continue;
            };
            let style = scaled(label.paragraph.style(), label.written, scale);
            text.restyle(&mut label.paragraph, &label.content, style);
            label.shown_for = None;
            laid.push(node);
        }
        for node in laid {
            self.nodes.tree.mark_dirty(node);
            self.touch(node);
        }
        self.due.layout = true;
    }

    /// Takes the text of a node out of the scene, and keeps its slot for another.
    pub(super) fn remove_label(&mut self, scene: &mut Scene, node: usize) {
        let Some(index) = self.labels.of_node[node].take() else {
            return;
        };
        let label = self.labels.all[index].as_mut().expect("mounted label");
        let layer = label.layer;
        label.leave(&mut scene[layer]);
        label.pane = None;
        if label.bytes() > VACANT_LABEL_BYTES {
            self.labels.all[index] = None;
        }
        self.labels.free.push(index);
        self.leave_layer(scene, layer);
    }

    pub(super) fn set_ink(&mut self, node: usize, color: Rgba) {
        let Some(label) = self.labels.of_node[node] else {
            return;
        };
        let mounted = self.labels.all[label].as_mut().expect("mounted label");
        if mounted.paragraph.color() != color {
            mounted.paragraph.set_color(color);
            if mounted.paragraph.has_spans() {
                mounted.shown_for = None;
                return self.due.unlit.push(Thing::Text(label));
            }
            self.labels.recolored.push(label);
        }
    }

    pub(super) fn set_text(&mut self, node: usize, content: String) {
        let Some(label) = self.labels.of_node[node] else {
            return;
        };
        let label = self.labels.all[label].as_mut().expect("mounted label");
        if label.content != content {
            if let Some(text) = self.labels.system.as_mut() {
                text.set_text(&mut label.paragraph, &label.content, &content);
            }
            label.content = content;
            self.due.layout = true;
            self.nodes.tree.mark_dirty(node);
            self.touch(node);
        }
    }

    pub(super) fn set_icon(&mut self, node: usize, icon: Icon) {
        let label = self.labels.of_node[node].and_then(|label| self.labels.all[label].as_mut());
        let (Some(label), Some(text)) = (label, self.labels.system.as_mut()) else {
            return;
        };
        if label.paragraph.icon() != Some(icon) {
            let style = label.paragraph.style();
            text.set_icon(&mut label.paragraph, icon, style);
            self.due.layout = true;
            self.nodes.tree.mark_dirty(node);
            self.touch(node);
        }
    }

    pub(super) fn lay_out(&mut self, width: f32, height: f32) {
        let mut texts = Texts {
            label_of: &self.labels.of_node,
            labels: &mut self.labels.all,
            text: self.labels.system.as_mut(),
        };
        self.nodes.tree.compute(0, [width, height], &mut texts);
    }

    /// Gives a text its box, on whole pixels, and breaks it into rows there.
    pub(super) fn place_label(&mut self, label: usize, frame: Rect, scale: f32) {
        let label = self.labels.all[label].as_mut().expect("mounted label");
        label.origin = [frame.x, frame.y].map(|side| (side * scale).round() / scale);
        label.frame = frame;
        if let Some(text) = &mut self.labels.system
            && frame.w > 0.0
            && frame.h > 0.0
        {
            text.set_width(&mut label.paragraph, Some(frame.w));
        }
    }
}

/// A text's style at `scale` times the size, line height and letter spacing it was written with.
fn scaled(
    style: TextStyle,
    [size, line_height, letter_spacing]: [f32; 3],
    scale: f32,
) -> TextStyle {
    TextStyle {
        size: size * scale,
        line_height: (line_height * scale).round(),
        letter_spacing: letter_spacing * scale,
        ..style
    }
}

/// A text system that asks the platform for fallback fonts and for color glyphs it cannot read.
fn text_system() -> TextSystem {
    let text = TextSystem::new().with_platform(aratu_shell::text_platform());
    text.with_picture_decoder(|png, [width, height]| {
        aratu_image::decode(png, aratu_image::Size::Covering(width, height), None).ok()
    })
}
