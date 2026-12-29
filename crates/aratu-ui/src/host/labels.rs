//! The mounted texts.

use std::any::Any;
use std::ops::Range;

use aratu_layout::{AvailableWidth, Measure, round_height_up};
use aratu_scene::{GlyphStyle, ImageStyle, LayerId, RareVec, Rect, Rgba, Scene};
use aratu_text::{EmittedGlyph, FontFamily, Icon, Paragraph, TextStyle, TextSystem};

use super::Host;
use super::bindings::{Binding, ColorOf};
use super::culling::{CulledItem, Instance, is_empty};
use super::environment::{UserLetters, current_display_scale, current_letters, font_of_app};
use super::nodes::ROOT;
use super::places::Places;
use super::text_grounds::Grounds;
use super::with;
use crate::element::texts::{MaxTextScale, TextContent, TextSpec};
use crate::rich::Parts;
use crate::{display_scale, system, text_scale, work};

pub(super) const VACANT_LABEL_BYTES: usize = 4096;
const WIDEST_WORD_KEPT_WHOLE: f32 = 200.0;

// What the app wrote, before the scale that the user chose, and whether that was a color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct WrittenStyle {
    size: f32,
    line_height: Option<f32>,
    letter_spacing: f32,
    max_scale: MaxTextScale,
    has_color: bool,
}

impl WrittenStyle {
    fn of(style: TextStyle, max_scale: MaxTextScale, has_color: bool) -> Self {
        Self {
            size: style.size,
            line_height: style.line_height,
            letter_spacing: style.letter_spacing,
            max_scale,
            has_color,
        }
    }

    pub(super) fn scaled(self, style: TextStyle, by: f32) -> TextStyle {
        let by = self.max_scale.limit(by);
        TextStyle {
            size: self.size * by,
            line_height: self.line_height.map(|height| height * by),
            letter_spacing: self.letter_spacing * by,
            ..style
        }
    }
}

struct TextMeasurer<'a> {
    label_of: &'a Places,
    labels: &'a mut [Option<Label>],
    spots: &'a mut [Spot],
    text: Option<&'a mut TextSystem>,
}

impl TextMeasurer<'_> {
    fn measure(
        &mut self,
        node: usize,
        ask: impl FnOnce(&mut TextSystem, &mut Paragraph) -> f32,
    ) -> f32 {
        let (Some(index), Some(text)) = (self.label_of.get(node), self.text.as_deref_mut()) else {
            return 0.0;
        };
        let Some(label) = &mut self.labels[index] else {
            return 0.0;
        };
        let answer = ask(text, &mut label.paragraph);
        self.spots[index].is_settled &= label.paragraph.wraps_at() == Some(label.width);
        answer
    }
}

impl Measure for TextMeasurer<'_> {
    fn width(&mut self, node: usize, room: AvailableWidth) -> f32 {
        self.measure(node, |text, paragraph| {
            let limit = match room {
                AvailableWidth::MinContent => {
                    Some(paragraph.min_width().min(WIDEST_WORD_KEPT_WHOLE))
                }
                AvailableWidth::MaxContent => None,
                AvailableWidth::Definite(width) => Some(width),
            };
            text.size_at(paragraph, limit).0
        })
    }

    fn height(&mut self, node: usize, width: f32) -> f32 {
        self.measure(node, |text, paragraph| {
            text.size_at(paragraph, Some(width)).1
        })
    }

    fn baseline(&mut self, node: usize, height: f32) -> f32 {
        self.measure(node, |_, paragraph| {
            paragraph.top_in(height) + paragraph.baseline()
        })
    }
}

pub(super) struct Label {
    written: WrittenStyle,
    pub(super) width: f32,
    pub(super) paragraph: Paragraph,
    pub(super) glyphs: Vec<Instance<GlyphStyle>>,
    pub(super) pictures: RareVec<Instance<ImageStyle>>,
    pub(super) rows: Range<usize>,
    pub(super) shown_for: Option<(Option<f32>, f32)>,
    pub(super) drawn_at: [f32; 2],
}

#[derive(Clone, Copy)]
pub(super) struct LabelPlace {
    pub(super) layer: LayerId,
    pub(super) pane: usize,
}

// What is asked of every label that moves or may come near sight, apart from the rest of it, which is
// large. `above` is how far its letters go over where it begins.
#[derive(Clone, Copy, Default)]
#[repr(align(64))]
pub(super) struct Spot {
    pub(super) place: Option<LabelPlace>,
    pub(super) bounds: Rect,
    pub(super) origin: [f32; 2],
    within: [f32; 2],
    above: f32,
    is_settled: bool,
    pub(super) is_drawn: bool,
}

const _: () = assert!(size_of::<Spot>() == 64, "a line of the cache");

struct DefaultColor(Rgba);

impl Default for DefaultColor {
    fn default() -> Self {
        Self(Rgba::BLACK)
    }
}

#[derive(Default)]
pub(super) struct Labels {
    pub(super) of_node: Places,
    pub(super) all: Vec<Option<Label>>,
    pub(super) spots: Vec<Spot>,
    pub(super) free: Vec<usize>,
    pub(super) system: Option<TextSystem>,
    default_color: DefaultColor,
    pub(super) font: Option<&'static FontFamily>,
    pub(super) emitted: Vec<EmittedGlyph>,
    pub(super) recolored: Vec<usize>,
    pub(super) grounds: Option<&'static Grounds>,
    pub(super) ground_quads: Option<Box<dyn Any>>,
}

impl Labels {
    pub(super) fn default_color(&self) -> Rgba {
        self.default_color.0
    }

    pub(super) fn origin_in(&self, node: usize) -> [f32; 2] {
        let label = self.of_node.get(node);
        label.map_or([0.0; 2], |label| self.spots[label].origin)
    }
}

impl Label {
    pub(super) fn new(paragraph: Paragraph, written: WrittenStyle) -> Self {
        Self {
            paragraph,
            written,
            width: 0.0,
            glyphs: Vec::new(),
            pictures: RareVec::default(),
            rows: 0..0,
            shown_for: None,
            drawn_at: [0.0, 0.0],
        }
    }

    pub(super) fn written(&self) -> WrittenStyle {
        self.written
    }
}

impl Host {
    pub(super) fn text(&mut self) -> &mut TextSystem {
        let font = self.labels.font;
        (self.labels.system).get_or_insert_with(|| text_system_of_screen(font))
    }

    fn vacant_label(&mut self) -> usize {
        self.labels.free.pop().unwrap_or_else(|| {
            self.labels.all.push(None);
            self.labels.spots.push(Spot::default());
            self.labels.all.len() - 1
        })
    }

    pub(super) fn copy_label(&mut self, node: usize, paragraph: &Paragraph, written: WrittenStyle) {
        let index = self.vacant_label();
        if let Some(vacant) = &mut self.labels.all[index] {
            vacant.paragraph.copy_from(paragraph);
            (vacant.written, vacant.shown_for) = (written, None);
        } else {
            self.labels.all[index] = Some(Label::new(paragraph.clone(), written));
        }
        let is_mirrored = self.is_app_mirrored();
        let copied = self.labels.all[index].as_mut();
        if let Some((label, text)) = copied.zip(self.labels.system.as_mut()) {
            text.mirror(&mut label.paragraph, is_mirrored);
        }
        self.labels.of_node.set(node, index);
    }

    pub(super) fn shape_label(&mut self, node: usize, spec: TextSpec) -> Option<Box<Parts>> {
        let (mut content, mut icon, mut parts) = (String::new(), None, None);
        let style = spec.style();
        let written = WrittenStyle::of(style, spec.max_scale, spec.has_color);
        let drafts = &mut self.drafts;
        match spec.content {
            TextContent::Text(words) => {
                let (words, read) = words.split(String::new());
                content = words;
                drafts.bind(node, read.map(|read| Binding::Text(node, read)));
            }
            TextContent::Icon(shown) => {
                let (shown, read) = shown.split(Icon::system(""));
                icon = Some(shown);
                drafts.bind(node, read.map(|read| Binding::Icon(node, read)));
            }
            TextContent::Parts(shown) => parts = Some(shown),
        }
        let (color, read) = spec.color.split(Rgba::TRANSPARENT);
        let color = if spec.has_color {
            color
        } else {
            self.labels.default_color()
        };
        drafts.bind(
            node,
            read.map(|read| Binding::Color(node, ColorOf::Text, read)),
        );
        let style = TextStyle {
            color,
            ..written.scaled(style, current_letters().scale)
        };
        let index = self.vacant_label();
        let (font, is_mirrored) = (self.labels.font, self.is_app_mirrored());
        let text = (self.labels.system).get_or_insert_with(|| text_system_of_screen(font));
        let label = self.labels.all[index]
            .get_or_insert_with(|| Label::new(Paragraph::new(style), written));
        label.paragraph.set_mirrored(is_mirrored);
        debug_assert!(label.glyphs.is_empty() && label.pictures.is_empty());
        if !content.is_empty() {
            work::note_text();
        }
        match icon {
            Some(icon) => text.set_icon(&mut label.paragraph, icon, style),
            None => text.reset(&mut label.paragraph, content, style),
        }
        label.written = written;
        label.shown_for = None;
        self.labels.of_node.set(node, index);
        parts
    }

    // Shows in a label what was just shaped for its element in another.
    pub(super) fn rewrite_label(&mut self, node: usize, label: usize) {
        let Some(new) = self.labels.of_node.get(node) else {
            return;
        };
        self.labels.of_node.set(node, label);
        if let Ok([Some(shown), Some(next)]) = self.labels.all.get_disjoint_mut([label, new]) {
            let (one, other) = (&shown.paragraph, &next.paragraph);
            let has_words = one.text() == other.text() && one.icon() == other.icon();
            let is_plain = !(one.has_spans() || other.has_spans());
            shown.written = next.written;
            if !(is_plain && has_words && one.style() == other.style()) {
                std::mem::swap(&mut shown.paragraph, &mut next.paragraph);
                shown.shown_for = None;
                self.nodes.tree.mark_dirty(node);
                self.touch(node);
                self.pending.layout = true;
            }
        }
        self.drop_label(new);
    }

    pub(super) fn add_label(&mut self, scene: &mut Scene, pane: usize, node: usize) {
        let Some(index) = self.labels.of_node.get(node) else {
            return;
        };
        let layer = self.layer_for(scene, pane);
        self.labels.spots[index].place = Some(LabelPlace { layer, pane });
        self.track_item(pane, CulledItem::Text(index));
    }

    pub(super) fn fit_text_to_pixels(&mut self, scale: f32) {
        let text = self.labels.system.as_mut();
        if text.is_some_and(|text| text.set_scale(scale)) {
            self.restyle_texts(current_letters());
        }
    }

    pub(super) fn restyle_texts(&mut self, letters: UserLetters) {
        let Some(text) = self.labels.system.as_mut() else {
            return;
        };
        text.set_added_weight(letters.added_weight);
        let mut laid = Vec::new();
        for (node, label) in self.labels.of_node.iter().enumerate() {
            let Some(label) = label.and_then(|label| self.labels.all[label].as_mut()) else {
                continue;
            };
            let style = label.written.scaled(label.paragraph.style(), letters.scale);
            text.restyle(&mut label.paragraph, style);
            label.shown_for = None;
            laid.push(node);
        }
        for node in laid {
            self.nodes.tree.mark_dirty(node);
            self.touch(node);
        }
        self.pending.layout = true;
    }

    pub(super) fn move_label(
        &mut self,
        scene: &mut Scene,
        node: usize,
        layer: LayerId,
    ) -> Option<LayerId> {
        let index = self.labels.of_node.get(node)?;
        let label = self.labels.all[index].as_mut()?;
        let place = self.labels.spots[index].place.as_mut()?;
        let from = std::mem::replace(&mut place.layer, layer);
        label.remove_glyphs(&mut scene[from]);
        label.shown_for = None;
        if let Some(grounds) = self.labels.grounds {
            (grounds.remove)(self, scene, index, from);
        }
        self.pending.unculled.push(CulledItem::Text(index));
        Some(from)
    }

    pub(super) fn remove_label(&mut self, scene: &mut Scene, node: usize) {
        let Some(index) = self.labels.of_node.get(node) else {
            return;
        };
        let Some(LabelPlace { layer, .. }) = self.labels.spots[index].place.take() else {
            return;
        };
        if let Some(label) = &mut self.labels.all[index] {
            label.remove_glyphs(&mut scene[layer]);
        }
        if let Some(grounds) = self.labels.grounds {
            (grounds.remove)(self, scene, index, layer);
        }
        self.free_label(node);
        self.leave_layer(scene, layer);
    }

    pub(super) fn free_label(&mut self, node: usize) {
        if let Some(index) = self.labels.of_node.take(node) {
            self.drop_label(index);
        }
    }

    fn drop_label(&mut self, index: usize) {
        self.labels.spots[index] = Spot::default();
        if let Some(label) = &mut self.labels.all[index] {
            label.glyphs.clear();
            label.pictures.clear();
            if label.byte_size() > VACANT_LABEL_BYTES {
                self.labels.all[index] = None;
            }
        }
        self.labels.free.push(index);
    }

    pub(super) fn set_default_text_color(&mut self, color: Rgba) {
        if std::mem::replace(&mut self.labels.default_color.0, color) == color {
            return;
        }
        for label in 0..self.labels.all.len() {
            let known = self.labels.all[label].as_ref();
            if known.is_some_and(|label| !label.written.has_color) {
                self.recolor_label(label, color);
            }
        }
        self.recolor_fields_by_default(color);
    }

    pub(super) fn set_text_color(&mut self, node: usize, color: Rgba) {
        let Some(index) = self.labels.of_node.get(node) else {
            return;
        };
        if let Some(label) = &mut self.labels.all[index] {
            label.written.has_color = true;
        }
        self.recolor_label(index, color);
    }

    fn recolor_label(&mut self, label: usize, color: Rgba) {
        let Some(text) = &self.labels.system else {
            return;
        };
        let mounted = self.labels.all[label].as_mut().expect("mounted label");
        if mounted.paragraph.color() == color {
            return;
        }
        if text.recolor(&mut mounted.paragraph, color) {
            mounted.shown_for = None;
            self.pending.unculled.push(CulledItem::Text(label));
        } else {
            self.labels.recolored.push(label);
        }
    }

    pub(super) fn recolor_spans(&mut self, node: usize, colors: &[(usize, [Option<Rgba>; 2])]) {
        let Some(index) = self.labels.of_node.get(node) else {
            return;
        };
        let mounted = self.labels.all[index].as_mut().expect("mounted label");
        let mut has_other = false;
        for (span, inks) in colors {
            has_other |= mounted.paragraph.recolor_span(*span, *inks);
        }
        if has_other {
            mounted.shown_for = None;
            self.pending.unculled.push(CulledItem::Text(index));
        }
    }

    pub(super) fn set_text(&mut self, node: usize, content: String) {
        let Some(label) = self.labels.of_node.get(node) else {
            return;
        };
        let label = self.labels.all[label].as_mut().expect("mounted label");
        if label.paragraph.text() != content {
            if let Some(text) = self.labels.system.as_mut() {
                text.set_text(&mut label.paragraph, content);
                work::note_text();
            }
            self.text_changed(node);
        }
    }

    pub(super) fn max_lines_of(&self, node: usize) -> Option<u32> {
        let label = self.labels.of_node.get(node)?;
        self.labels.all[label].as_ref()?.paragraph.style().max_lines
    }

    pub(super) fn reset_text(&mut self, node: usize, content: String, max_lines: Option<u32>) {
        let label = self.labels.of_node.get(node);
        let label = label.and_then(|label| self.labels.all[label].as_mut());
        if let (Some(label), Some(text)) = (label, self.labels.system.as_mut()) {
            let style = label.paragraph.style();
            let style = TextStyle { max_lines, ..style };
            text.reset(&mut label.paragraph, content, style);
            work::note_text();
            self.text_changed(node);
        }
    }

    fn text_changed(&mut self, node: usize) {
        if self.nodes.noted[node] {
            self.handlers.links.remove(&node);
        }
        self.pending.layout = true;
        self.nodes.tree.mark_dirty(node);
        self.touch(node);
    }

    pub(super) fn set_icon(&mut self, node: usize, icon: Icon) {
        let label = self
            .labels
            .of_node
            .get(node)
            .and_then(|label| self.labels.all[label].as_mut());
        let (Some(label), Some(text)) = (label, self.labels.system.as_mut()) else {
            return;
        };
        if label.paragraph.icon() != Some(icon) {
            let style = label.paragraph.style();
            text.set_icon(&mut label.paragraph, icon, style);
            self.pending.layout = true;
            self.nodes.tree.mark_dirty(node);
            self.touch(node);
        }
    }

    pub(super) fn lay_out(&mut self) {
        let mut texts = TextMeasurer {
            label_of: &self.labels.of_node,
            labels: &mut self.labels.all,
            spots: &mut self.labels.spots,
            text: self.labels.system.as_mut(),
        };
        for root in [Some(ROOT), self.overlays.root_node()]
            .into_iter()
            .flatten()
        {
            self.nodes.lay_out(root, self.view, &mut texts);
        }
    }

    pub(super) fn place_label(
        &mut self,
        index: usize,
        (element, content): (Rect, Rect),
        scale: f32,
    ) {
        let label = self.labels.all[index].as_mut().expect("mounted label");
        if let Some(text) = &mut self.labels.system
            && content.w > 0.0
            && content.h > 0.0
        {
            text.set_width(&mut label.paragraph, Some(content.w));
            label.width = content.w;
        }
        let over = (label.paragraph.top_in(content.h) * scale).round() / scale;
        let spot = &mut self.labels.spots[index];
        spot.within = [content.x - element.x, content.y - element.y + over];
        spot.above = label.paragraph.overhang()[0];
        spot.bounds = label.bounds_in(content);
        spot.is_settled = !is_empty(spot.bounds) && label.paragraph.wraps_at() == Some(label.width);
        spot.move_to(element, scale);
    }

    // For an element that is as large as it was, with the same in it. Returns whether that is enough.
    pub(super) fn take_label_along(&mut self, index: usize, element: Rect, scale: f32) -> bool {
        let spot = &mut self.labels.spots[index];
        if spot.is_settled {
            spot.move_to(element, scale);
        }
        spot.is_settled
    }
}

impl Spot {
    fn move_to(&mut self, element: Rect, scale: f32) {
        let origin = [element.x + self.within[0], element.y + self.within[1]];
        self.origin = origin.map(|side| (side * scale).round() / scale);
        if !is_empty(self.bounds) {
            (self.bounds.x, self.bounds.y) = (self.origin[0], self.origin[1] - self.above);
        }
    }
}

// Reactive, as what the user and the display ask for may change.
pub(crate) fn height_of_rows(written: TextStyle, max_scale: MaxTextScale, count: u32) -> f32 {
    let (by, pixels) = (text_scale(), display_scale());
    let style = WrittenStyle::of(written, max_scale, true).scaled(written, by);
    let row = with(|host| host.text().line_height(style));
    round_height_up(row * count as f32, pixels)
}

pub(crate) fn with_text_system<R>(f: impl FnOnce(&mut TextSystem) -> R) -> R {
    with(|host| f(host.text()))
}

pub(crate) fn forget_text_system() {
    with(|host| host.labels.system = None);
}

pub(crate) fn text_system_apart(scale: f32) -> TextSystem {
    let mut text = text_system(font_of_app());
    text.set_scale(scale);
    text
}

fn text_system_of_screen(font: Option<&'static FontFamily>) -> TextSystem {
    let mut text = text_system(font);
    text.set_added_weight(current_letters().added_weight);
    text
}

fn text_system(font: Option<&'static FontFamily>) -> TextSystem {
    let mut text = system::text_system();
    text.set_family(font);
    text.set_scale(current_display_scale());
    text.with_picture_decoder(|png, [width, height]| {
        aratu_image::decode_png(png, aratu_image::Size::Covering(width, height)).ok()
    })
}
