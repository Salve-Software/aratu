//! What the renderer asks of a GPU's API: memory to write to, and a pass to draw in.

use aratu_scene::{AtlasRegion, Placement, Rgba, Transform};
use bytemuck::{Pod, Zeroable};

use crate::{Look, Viewport};

/// A pair of functions of the shared module, for boxes of a look, whole or without what others
/// hide, for pictures, for glyphs and for the holes that guests show through. All are blended over
/// what is below but the last, which takes that away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shader {
    Plain,
    Rich,
    Whole,
    RichCut,
    WholeCut,
    Picture,
    Glyph,
    Hole,
}

impl Shader {
    /// Each at the place its number says.
    pub const ALL: [Self; 8] = [
        Self::Plain,
        Self::Rich,
        Self::Whole,
        Self::RichCut,
        Self::WholeCut,
        Self::Picture,
        Self::Glyph,
        Self::Hole,
    ];

    /// The names of the functions for vertices and for pixels.
    pub const fn functions(self) -> [&'static str; 2] {
        match self {
            Self::Plain => ["vs_plain", "fs_plain"],
            Self::Rich => ["vs_box", "fs_rich"],
            Self::Whole => ["vs_box", "fs_whole"],
            Self::RichCut => ["vs_cut", "fs_rich"],
            Self::WholeCut => ["vs_cut", "fs_whole"],
            Self::Picture => ["vs_picture", "fs_picture"],
            Self::Glyph => ["vs_glyph", "fs_glyph"],
            Self::Hole => ["vs_hole", "fs_rich"],
        }
    }

    /// Whether it takes away what is below by as much as it covers, and leaves nothing of its own.
    pub const fn takes_away(self) -> bool {
        matches!(self, Self::Hole)
    }

    /// Whether it samples a texture.
    pub const fn samples(self) -> bool {
        matches!(self, Self::Picture | Self::Glyph)
    }

    /// What draws boxes of a look, with another so many slots `ahead` hiding part of each, or zero.
    pub(crate) fn of(look: Look, ahead: u32) -> Self {
        match (look, ahead) {
            (Look::Rich, 1..) => Self::RichCut,
            (Look::Whole, 1..) => Self::WholeCut,
            (Look::Plain, _) => Self::Plain,
            (Look::Rich, 0) => Self::Rich,
            (Look::Whole, 0) => Self::Whole,
        }
    }
}

/// What the shaders take of a layer: the map from its points to the frame, how much it shows, and
/// how much larger its boxes are.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct LayerConstants {
    pub across: [f32; 2],
    pub down: [f32; 2],
    pub offset: [f32; 2],
    pub translate: [f32; 2],
    pub pixel: f32,
    pub opacity: f32,
    pub stretch: [f32; 2],
}

impl LayerConstants {
    /// For a frame that goes from -1 at the left and at the top to 1.
    pub(crate) fn new(place: &Placement, viewport: Viewport) -> Self {
        let clip = |side: u32| 2.0 * viewport.scale / side as f32;
        let (width, height) = (clip(viewport.width), clip(viewport.height));
        let Transform {
            matrix: [a, b, c, d],
            translate: [x, y],
        } = place.transform;
        let scale = viewport.scale * place.transform.scale();
        Self {
            across: [a * width, b * height],
            down: [c * width, d * height],
            offset: place.offset,
            translate: [x * width - 1.0, y * height - 1.0],
            pixel: 1.0 / scale.max(f32::MIN_POSITIVE),
            opacity: place.opacity,
            stretch: place.stretch,
        }
    }

    /// The same for a frame laid out otherwise, by what is done to a vector from its center.
    pub fn mapped(self, map: impl Fn([f32; 2]) -> [f32; 2]) -> Self {
        Self {
            across: map(self.across),
            down: map(self.down),
            translate: map(self.translate),
            ..self
        }
    }

    /// The same for a frame that has 1 at the top.
    pub fn upwards(self) -> Self {
        self.mapped(|[x, y]| [x, -y])
    }
}

/// What a texture holds: coverage in a byte, or premultiplied colors in four.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Texels {
    Mask,
    Color,
}

/// A GPU's API. Frames are numbered from 1 on, in the order the GPU gets them.
pub trait Gpu {
    type Error;
    /// Memory that shaders read slots from: rectangles in its first half, styles in the other.
    type Columns;
    /// An image that shaders sample.
    type Texture;
    /// What a frame is drawn in.
    type Target;
    type Pass<'a>: Pass<Self>
    where
        Self: 'a;

    /// The number of the frame that will be drawn next.
    fn next(&self) -> u64;

    /// Whether the GPU may still be drawing a frame.
    fn uses(&self, frame: u64) -> bool;

    fn columns(&mut self, bytes: u64) -> Result<Self::Columns, Self::Error>;

    /// Writes where no frame on the GPU reads.
    fn write(&mut self, columns: &Self::Columns, at: u64, bytes: &[u8]);

    /// Has the next frame write as it starts, once those before it are through with the memory.
    fn write_next(
        &mut self,
        columns: &Self::Columns,
        at: u64,
        bytes: &[u8],
    ) -> Result<(), Self::Error>;

    fn texture(&mut self, size: [u32; 2], texels: Texels) -> Result<Self::Texture, Self::Error>;

    /// Brings texels, row after row, to a part of a texture that no frame on the GPU samples.
    fn fill(
        &mut self,
        texture: &mut Self::Texture,
        region: AtlasRegion,
        rows: &[u8],
    ) -> Result<(), Self::Error>;

    /// Draws in a target cleared to a color, after what was left for the next frame.
    fn pass(
        &mut self,
        target: &Self::Target,
        clear: Rgba,
        draw: impl FnOnce(&mut Self::Pass<'_>),
    ) -> Result<(), Self::Error>;
}

/// The draws of a frame, and the state between them, of which only what changes is told.
pub trait Pass<G: Gpu + ?Sized> {
    /// Keeps the draws inside a part of the frame, which is all of it before.
    fn clip(&mut self, area: [u32; 4]);

    fn layer(&mut self, layer: &LayerConstants);

    fn shader(&mut self, shader: Shader);

    fn columns(&mut self, columns: &G::Columns);

    fn texture(&mut self, texture: &G::Texture);

    /// Draws the first so many corners of `triangles`, counted from a vertex on, as the instance of
    /// number `ahead`.
    fn draw(&mut self, vertex: i32, corners: u32, ahead: u32);
}
