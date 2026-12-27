//! What each element paints, and what is over what.

use aratu_scene::{LayerId, Placement, QuadKind, QuadStyle, Rect, Rgba, Scene};

use crate::host::Host;
use crate::host::labels::LabelPlace;

const LEAST_TO_HIDE: f32 = 0.9;

/// What an element paints in the scene, which only `inspect_screen` knows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looks {
    /// What has a higher level is painted over what has a lower one.
    pub level: usize,
    /// Whether it has a background, a border or a shadow that is seen.
    pub is_box: bool,
    /// Whether what is under it may not be seen.
    pub may_hide: bool,
    /// Whether a picture of its own shows, or a drawing with something in it.
    pub is_drawn: bool,
    /// How round it is at the top left, top right, bottom left and bottom right.
    pub radii: [f32; 4],
    /// The lines of a text that are near sight, each in as many parts as it has colors.
    pub lines: Vec<InspectedLine>,
}

/// A part of a line of text in one color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InspectedLine {
    /// What its letters take in the window, also where they are cut off.
    pub ink: Rect,
    /// With the opacity of what it is in, or `None` for letters with colors of their own, as emoji.
    pub color: Option<Rgba>,
    /// The byte of the text that the line begins with.
    pub start: usize,
}

pub(super) struct Painting<'a> {
    scene: &'a Scene,
    levels: Vec<usize>,
}

impl<'a> Painting<'a> {
    pub(super) fn of(scene: &'a Scene) -> Self {
        let mut levels = vec![0; scene.layers().len()];
        for (level, layer) in scene.order().iter().enumerate() {
            levels[layer.index()] = level;
        }
        Self { scene, levels }
    }
}

fn opacity_of(color: Rgba) -> f32 {
    f32::from(color.0[3]) / 255.0
}

fn hides(style: &QuadStyle, opacity: f32) -> bool {
    let least = match style.kind() {
        QuadKind::Box => opacity_of(style.fill),
        QuadKind::Gradient { .. } => opacity_of(style.fill).min(opacity_of(style.border_color)),
        QuadKind::Ramp { .. } | QuadKind::Image { .. } => 1.0,
        QuadKind::Shadow { .. } | QuadKind::InnerShadow { .. } => 0.0,
    };
    least * opacity >= LEAST_TO_HIDE
}

impl Host {
    fn layer_painted_by(&self, node: usize) -> Option<LayerId> {
        let label = self.labels.of_node.get(node);
        let of_text = || self.labels.spots[label?].place.map(|place| place.layer);
        let of_box = self.layer_of_quads(node);
        of_box
            .or_else(of_text)
            .or_else(|| self.layer_of_image(node))
    }

    pub(super) fn looks_of(&self, node: usize, painting: &Painting<'_>) -> Looks {
        let Some(layer) = self.layer_painted_by(node) else {
            return Looks::default();
        };
        let opacity = painting.scene[layer].opacity();
        let quads = &painting.scene[layer].quads;
        let own = self.boxes.quads[node].and_then(|(_, quad)| quads.style(quad));
        let trim = self.boxes.decorations.get(node);
        let has_trim = trim.is_some_and(|trim| {
            !trim.casts.is_empty() || trim.border.is_some() || !trim.edges.is_empty()
        });
        let is_seen = own.is_some_and(|style| !style.is_transparent());
        let is_picture = self.pictures.of_node.get(node).is_some();
        let is_of_system = self.native_views.has(node);
        Looks {
            level: painting.levels[layer.index()],
            is_box: opacity > 0.0 && (has_trim || is_seen),
            may_hide: is_picture || is_of_system || own.is_some_and(|own| hides(&own, opacity)),
            is_drawn: self.has_mark(node),
            radii: own.map_or([0.0; 4], |style| style.radii().to_array()),
            lines: self.lines_of(node, painting),
        }
    }

    fn lines_of(&self, node: usize, painting: &Painting<'_>) -> Vec<InspectedLine> {
        let index = self.labels.of_node.get(node);
        let label = index.and_then(|at| {
            let place = self.labels.spots[at].place?;
            Some((self.labels.all[at].as_ref()?, place))
        });
        let Some((label, LabelPlace { layer, .. })) = label else {
            return Vec::new();
        };
        let layer = &painting.scene[layer];
        let whole = Placement {
            clip: None,
            ..layer.placement()
        };
        let letters = label.glyphs.iter().filter_map(|letter| {
            let color = layer.glyphs.style(letter.slot)?.color;
            let color = color.with_opacity(opacity_of(color) * whole.opacity);
            Some((letter.row, Some(color), layer.glyphs.rect(letter.slot)?))
        });
        let pictures = label.pictures.iter().filter_map(|picture| {
            let rect = layer.pictures.rect(picture.slot)?;
            Some((picture.row, None, rect))
        });
        let mut lines: Vec<InspectedLine> = Vec::new();
        for (row, color, rect) in letters.chain(pictures) {
            let is_seen = rect.w > 0.0 && rect.h > 0.0;
            let Some(ink) = whole.visible_bounds(rect).filter(|_| is_seen) else {
                continue;
            };
            let start = label.paragraph.start_of_row(row as usize);
            let mut parts = lines.iter_mut().rev();
            match parts.find(|part| (part.start, part.color) == (start, color)) {
                Some(part) => part.ink = part.ink.union(ink),
                None => lines.push(InspectedLine { ink, color, start }),
            }
        }
        lines
    }
}
