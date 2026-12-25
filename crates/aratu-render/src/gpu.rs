//! The interface a GPU API implements for the renderer.

use aratu_scene::{Clip, Corners, Image, Placement, Rgba, TexelRegion, Transform};
use bytemuck::{Pod, Zeroable};

use crate::{BoxShader, Viewport};

/// The shaders of the renderer. All blend over the frame, but holes erase it. The ones for layers
/// whose clip has round corners are named `InCorners`.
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
    BoxInCorners,
    PictureInCorners,
    GlyphInCorners,
    HoleInCorners,
}

impl Shader {
    /// Every shader, at the index of its number.
    pub const ALL: [Self; 12] = [
        Self::Plain,
        Self::Rich,
        Self::Whole,
        Self::RichCut,
        Self::WholeCut,
        Self::Picture,
        Self::Glyph,
        Self::Hole,
        Self::BoxInCorners,
        Self::PictureInCorners,
        Self::GlyphInCorners,
        Self::HoleInCorners,
    ];

    /// Returns the names of the vertex and the fragment entry points.
    pub const fn entry_points(self) -> [&'static str; 2] {
        match self {
            Self::Plain => ["vs_plain", "fs_plain"],
            Self::Rich => ["vs_box", "fs_rich"],
            Self::Whole => ["vs_box", "fs_whole"],
            Self::RichCut => ["vs_cut", "fs_rich"],
            Self::WholeCut => ["vs_cut", "fs_whole"],
            Self::Picture => ["vs_picture", "fs_picture"],
            Self::Glyph => ["vs_glyph", "fs_glyph"],
            Self::Hole => ["vs_hole", "fs_rich"],
            Self::BoxInCorners => ["vs_box", "fs_box_in_corners"],
            Self::PictureInCorners => ["vs_picture", "fs_picture_in_corners"],
            Self::GlyphInCorners => ["vs_glyph", "fs_glyph_in_corners"],
            Self::HoleInCorners => ["vs_hole", "fs_box_in_corners"],
        }
    }

    /// Returns whether it erases the frame instead of painting it.
    pub const fn erases(self) -> bool {
        matches!(self, Self::Hole | Self::HoleInCorners)
    }

    /// Returns whether it samples a texture.
    pub const fn uses_texture(self) -> bool {
        matches!(
            self,
            Self::Picture | Self::Glyph | Self::PictureInCorners | Self::GlyphInCorners
        )
    }

    pub(crate) fn for_box(shader: BoxShader, ahead: u32) -> Self {
        match (shader, ahead) {
            (BoxShader::Rich, 1..) => Self::RichCut,
            (BoxShader::Whole, 1..) => Self::WholeCut,
            (BoxShader::Plain, _) => Self::Plain,
            (BoxShader::Rich, 0) => Self::Rich,
            (BoxShader::Whole, 0) => Self::Whole,
        }
    }

    pub(crate) fn in_corners(self) -> Self {
        match self {
            Self::Picture => Self::PictureInCorners,
            Self::Glyph => Self::GlyphInCorners,
            Self::Hole => Self::HoleInCorners,
            _ => Self::BoxInCorners,
        }
    }
}

/// The arcs of the top left, top right, bottom left and bottom right corners of a clip, in pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Arcs {
    pub x: [f32; 4],
    pub y: [f32; 4],
    pub radius: [f32; 4],
}

fn place_of_corner(is_right: bool, is_bottom: bool) -> usize {
    usize::from(is_right) + 2 * usize::from(is_bottom)
}

impl Arcs {
    /// Those of square corners, with every pixel inside.
    pub const NONE: Self = Self {
        x: [0.0; 4],
        y: [0.0; 4],
        radius: [1e9; 4],
    };

    fn of(clip: &Clip, scale: f32) -> Self {
        let mut arcs = Self::NONE;
        for round in clip.in_pixels(scale).round_corners() {
            let [is_right, is_bottom] =
                [Corners::RIGHT, Corners::BOTTOM].map(|side| side.contains(round.corner));
            let place = place_of_corner(is_right, is_bottom);
            [arcs.x[place], arcs.y[place]] = round.center;
            arcs.radius[place] = round.radius;
        }
        arcs
    }

    fn map(self, map: impl Fn([f32; 2]) -> [f32; 2]) -> Self {
        let mut mapped = Self::NONE;
        for (corner, radius) in self.radius.into_iter().enumerate() {
            let center = [self.x[corner], self.y[corner]];
            let toward = [corner % 2 == 1, corner >= 2].map(|is_after| f32::from(is_after) - 0.5);
            let [x, y] = map(center);
            let [past_x, past_y] = map([center[0] + toward[0], center[1] + toward[1]]);
            let place = place_of_corner(past_x > x, past_y > y);
            [mapped.x[place], mapped.y[place]] = [x, y];
            mapped.radius[place] = radius;
        }
        mapped
    }
}

/// The constants of a layer: its transform to clip space, its opacity, its stretch and the arcs it
/// is cut along.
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
    pub arcs: Arcs,
}

impl LayerConstants {
    pub(crate) fn new(place: &Placement, viewport: Viewport) -> Self {
        let clip = |side: u32| 2.0 * viewport.scale / side as f32;
        let (width, height) = (clip(viewport.width), clip(viewport.height));
        let Transform {
            matrix: [a, b, c, d],
            translate: [x, y],
        } = place.transform;
        let scale = viewport.scale * place.transform.scale();
        let round = place.clip.filter(Clip::is_round);
        Self {
            across: [a * width, b * height],
            down: [c * width, d * height],
            offset: place.offset,
            translate: [x * width - 1.0, y * height - 1.0],
            pixel: 1.0 / scale.max(f32::MIN_POSITIVE),
            opacity: place.opacity,
            stretch: place.stretch,
            arcs: round.map_or(Arcs::NONE, |clip| Arcs::of(&clip, viewport.scale)),
        }
    }

    /// Returns the constants with `map` applied to the axes, for rotated displays.
    pub fn map_axes(self, map: impl Fn([f32; 2]) -> [f32; 2]) -> Self {
        Self {
            across: map(self.across),
            down: map(self.down),
            translate: map(self.translate),
            ..self
        }
    }

    /// Returns the constants with `map` applied to the pixels that the arcs go around, for rotated
    /// displays.
    pub fn map_arcs(self, map: impl Fn([f32; 2]) -> [f32; 2]) -> Self {
        let arcs = self.arcs.map(map);
        Self { arcs, ..self }
    }

    /// Returns the constants for APIs whose clip space has y up.
    pub fn flip_y(self) -> Self {
        self.map_axes(|[x, y]| [x, -y])
    }
}

/// The format of a texture: one byte of coverage, or four of premultiplied color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexelFormat {
    Mask,
    Color,
}

/// A GPU API. Frames are numbered from 1, in submission order.
pub trait Gpu {
    type Error;
    /// A buffer with the rectangles of some slots in its first half and their styles in the second.
    type Columns;
    type Texture;
    type Target;
    type Pass<'a>: Pass<Self>
    where
        Self: 'a;

    /// Returns the number of the next frame.
    fn next_frame(&self) -> u64;

    /// Returns whether the GPU may still be drawing a frame.
    fn is_in_flight(&self, frame: u64) -> bool;

    fn columns(&mut self, bytes: u64) -> Result<Self::Columns, Self::Error>;

    /// Writes to memory that no frame in flight reads.
    fn write(&mut self, columns: &Self::Columns, at: u64, bytes: &[u8]);

    /// Writes to memory from the next frame, after the frames that still read it.
    fn stage_write(
        &mut self,
        columns: &Self::Columns,
        at: u64,
        bytes: &[u8],
    ) -> Result<(), Self::Error>;

    fn texture(
        &mut self,
        size: [u32; 2],
        texels: TexelFormat,
    ) -> Result<Self::Texture, Self::Error>;

    /// Returns a texture over the pixels of an image, if they are where this GPU reads them.
    fn texture_over(&self, _: &Image) -> Option<Self::Texture> {
        None
    }

    /// Uploads texels to a region that no frame in flight samples.
    fn upload_texels(
        &mut self,
        texture: &mut Self::Texture,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), Self::Error>;

    /// Uploads texels from the next frame, after the frames that still sample them.
    fn stage_texels(
        &mut self,
        texture: &mut Self::Texture,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), Self::Error>;

    /// Runs a render pass that clears the target, after the writes left for this frame.
    fn render_pass(
        &mut self,
        target: &Self::Target,
        clear: Rgba,
        draw: impl FnOnce(&mut Self::Pass<'_>),
    ) -> Result<(), Self::Error>;
}

/// The commands of a render pass; state is set only when it changes.
pub trait Pass<G: Gpu + ?Sized> {
    /// Sets the scissor; it starts as the whole target.
    fn clip(&mut self, area: [u32; 4]);

    fn layer(&mut self, layer: &LayerConstants);

    fn shader(&mut self, shader: Shader);

    fn columns(&mut self, columns: &G::Columns);

    fn texture(&mut self, texture: &G::Texture);

    /// Draws `corners` indices of `triangles` from a base vertex; `ahead` is passed as the
    /// instance.
    fn draw(&mut self, vertex: i32, corners: u32, ahead: u32);
}
