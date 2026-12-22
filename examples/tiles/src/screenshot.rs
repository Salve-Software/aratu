//! Renders one frame offscreen, without a window.

use std::error::Error;
use std::path::Path;

use aratu_ui::Element;

#[cfg(target_vendor = "apple")]
pub(crate) fn save(path: &Path, root: Element) -> Result<(), Box<dyn Error>> {
    use aratu_metal::{Gpu, Offscreen, QuadRenderer};
    use aratu_render::Viewport;
    use aratu_scene::Scene;

    use crate::BACKGROUND;

    let viewport = Viewport {
        width: 864,
        height: 1_800,
        scale: 2.0,
    };
    let mut scene = Scene::new();
    aratu_ui::mount(&mut scene, root, 432.0, 900.0, viewport.scale);

    let gpu = Gpu::new()?;
    let mut renderer = QuadRenderer::new(&gpu, Offscreen::FORMAT)?;
    let target = Offscreen::new(&gpu, viewport.width, viewport.height)?;
    renderer.sync(&mut scene, viewport);
    let (pixels, _) = target.screenshot(&gpu, &mut renderer, BACKGROUND);
    support::save_png(path, viewport.width, viewport.height, &pixels)?;
    Ok(())
}

#[cfg(not(target_vendor = "apple"))]
pub(crate) fn save(_path: &Path, _root: Element) -> Result<(), Box<dyn Error>> {
    Err("--screenshot needs Metal".into())
}
