//! The interface a GPU API implements for the renderer.

use aratu_scene::{Clip, Corners, Image, Placement, Rgba, TexelRegion, Transform};
use bytemuck::{Pod, Zeroable};

use crate::{BoxShader, Viewport};

/// The shaders of the renderer: `InCorners` for layers whose clip has round corners, `Canvas` to
/// put a canvas over what is there, and `Cut` to leave of that as much as a canvas is opaque.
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
    Canvas,
    Cut,
}

/// How what a shader paints goes with what is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend {
    Over,
    /// Leaves what is there where the color is clear.
    Erase,
    /// Leaves what is there where the color is opaque.
    Keep,
}

impl Shader {
    /// Every shader, at the index of its number.
    pub const ALL: [Self; 14] = [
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
        Self::Canvas,
        Self::Cut,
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
            Self::Canvas | Self::Cut => ["vs_canvas", "fs_canvas"],
        }
    }

    pub const fn blend(self) -> Blend {
        match self {
            Self::Hole | Self::HoleInCorners => Blend::Erase,
            Self::Cut => Blend::Keep,
            _ => Blend::Over,
        }
    }

    /// Returns whether it samples a texture.
    pub const fn uses_texture(self) -> bool {
        matches!(
            self,
            Self::Picture | Self::Glyph | Self::PictureInCorners | Self::GlyphInCorners
        ) || !self.uses_columns()
    }

    /// Returns whether it reads the slots of a store.
    pub const fn uses_columns(self) -> bool {
        !matches!(self, Self::Canvas | Self::Cut)
    }

    pub(crate) fn for_box(shader: BoxShader, ahead: u32) -> Self {
        match (shader, ahead) {
            (BoxShader::Rich, 1..) => Self::RichCut,
            (BoxShader::Whole, 1..) => Self::WholeCut,
            (BoxShader::Plain, _) => Self::Plain,
            (BoxShader::Rich, 0) => Self::Rich,
            (BoxShader::Whole, 0) => Self::Whole,
            (BoxShader::Ramp, _) => Self::Picture,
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

    fn moved(self, [x, y]: [f32; 2]) -> Self {
        Self {
            x: self.x.map(|own| own + x),
            y: self.y.map(|own| own + y),
            ..self
        }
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

// The pixels of the window that a pass draws, and where they start in what it draws them in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sight {
    pub(crate) area: [u32; 4],
    pub(crate) at: [u32; 2],
    pub(crate) size: [u32; 2],
}

impl Sight {
    pub(crate) fn whole(viewport: Viewport) -> Self {
        let size = [viewport.width, viewport.height];
        let area = [0, 0, viewport.width, viewport.height];
        let at = [0, 0];
        Self { area, at, size }
    }

    fn corner(&self) -> [f32; 2] {
        [0, 1].map(|axis| self.area[axis] as f32 - self.at[axis] as f32)
    }
}

/// The constants of a layer: its transform to clip space, its opacity, its stretch, the arcs it is
/// cut along, and by how much more than its corners each axis grows.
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
    pub even: [f32; 2],
    pub padding: [f32; 2],
}

impl LayerConstants {
    pub(crate) fn new(place: &Placement, density: f32, sight: &Sight) -> Self {
        let to_clip = sight.size.map(|side| 2.0 / side as f32);
        let [width, height] = to_clip.map(|side| side * density);
        let [left, top] = sight.corner();
        let Transform {
            matrix: [a, b, c, d],
            translate: [x, y],
        } = place.transform;
        let (least, even) = place.transform.least_scale();
        let round = place.clip.filter(Clip::is_round);
        Self {
            across: [a * width, b * height],
            down: [c * width, d * height],
            offset: place.offset,
            translate: [
                x * width - left * to_clip[0] - 1.0,
                y * height - top * to_clip[1] - 1.0,
            ],
            pixel: 1.0 / (density * least),
            opacity: place.opacity,
            stretch: place.stretch,
            arcs: round.map_or(Arcs::NONE, |clip| {
                Arcs::of(&clip, density).moved([-left, -top])
            }),
            even,
            padding: [0.0, 0.0],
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

impl TexelFormat {
    pub(crate) fn bytes(self, [width, height]: [u32; 2]) -> u64 {
        let each = match self {
            Self::Mask => 1,
            Self::Color => 4,
        };
        each * u64::from(width) * u64::from(height)
    }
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

    /// Returns a texture that passes draw into, with the texels of a target.
    fn canvas(&mut self, size: [u32; 2]) -> Result<Self::Texture, Self::Error>;

    /// Runs a pass of the next frame that clears a canvas and draws into it. What it draws can be
    /// sampled in the passes after it, and those before may have sampled what was there.
    fn draw_apart(
        &mut self,
        target: &Self::Target,
        canvas: &Self::Texture,
        draw: impl FnOnce(&mut Self::Pass<'_>),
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
