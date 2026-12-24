//! The interface a GPU API implements for the renderer.

use aratu_scene::{Image, Placement, Rgba, TexelRegion, Transform};
use bytemuck::{Pod, Zeroable};

use crate::{BoxShader, Viewport};

/// The shaders of the renderer. All blend over the frame except `Hole`, which erases it.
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
    /// Every shader, at the index of its number.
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
        }
    }

    /// Returns whether it erases the frame instead of painting it.
    pub const fn erases(self) -> bool {
        matches!(self, Self::Hole)
    }

    /// Returns whether it samples a texture.
    pub const fn uses_texture(self) -> bool {
        matches!(self, Self::Picture | Self::Glyph)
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
}

/// The constants of a layer: its transform to clip space, its opacity and its stretch.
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

    /// Returns the constants with `map` applied to the axes, for rotated displays.
    pub fn map_axes(self, map: impl Fn([f32; 2]) -> [f32; 2]) -> Self {
        Self {
            across: map(self.across),
            down: map(self.down),
            translate: map(self.translate),
            ..self
        }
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
