//! Renders one frame offscreen, without a window.

use std::error::Error;
use std::path::Path;

use aratu_render::Viewport;
use aratu_scene::Scene;
use aratu_wgpu::{Gpu, OFFSCREEN_FORMAT, Offscreen, QuadRenderer};
use rects::{BACKGROUND, Board, Size};
use support::Arguments;

const USAGE: &str = "\
  --screenshot P   render one frame to this PNG file and exit
  --count N        rectangles on the board (default 100000)
  --size WxH       size of the image in points (default 1200x800)
  --scale N        pixels per point (default 2)";

pub(crate) fn save(path: &Path, mut arguments: Arguments) -> Result<(), Box<dyn Error>> {
    let count = arguments.option("--count").unwrap_or(100_000);
    let Size { width, height } = arguments.option("--size").unwrap_or_default();
    let scale: f32 = arguments.option("--scale").unwrap_or(2.0);
    arguments.finish(USAGE);

    let viewport = Viewport {
        width: (width * scale) as u32,
        height: (height * scale) as u32,
        scale,
    };
    let mut scene = Scene::new();
    Board::new(&mut scene, count);

    let gpu = Gpu::headless()?;
    let target = Offscreen::new(&gpu, viewport.width, viewport.height);
    let mut renderer = QuadRenderer::new(&gpu, OFFSCREEN_FORMAT);
    renderer.sync(&mut scene, viewport);
    renderer.render(target.view(), BACKGROUND);
    let pixels = target.read(&gpu);
    support::save_png(path, viewport.width, viewport.height, &pixels)?;
    Ok(())
}
