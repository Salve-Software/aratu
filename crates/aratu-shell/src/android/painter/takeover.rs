//! Prepares Vulkan to take over from the surfaces. The GPU takes long for the first frame of a
//! renderer, so another thread draws it in the window, where the surfaces cover it.

use std::sync::mpsc::{Receiver, channel};
use std::thread;

use aratu_android::{ThreadRole, Window};
use aratu_render::SceneMirror;
use aratu_scene::Rgba;
use aratu_vulkan::{Acquired, Frame, Gpu, QuadRenderer, RenderSurface};

use crate::Error;
use crate::trace::in_span;

const ACQUIRE_ATTEMPTS: usize = 3;

pub(super) type Hole = (u32, bool);

pub(super) struct TakeOver {
    pub(super) window: Window,
    pub(super) size: (u32, u32),
    pub(super) holes: Vec<Hole>,
    pub(super) clear: Rgba,
    pub(super) scene: SceneMirror,
}

pub(super) struct Prepared {
    pub(super) quads: Box<QuadRenderer>,
    pub(super) swapchain: RenderSurface,
    scene: SceneMirror,
}

pub(super) fn start_vulkan() -> Result<Box<QuadRenderer>, aratu_vulkan::Error> {
    in_span(c"prepare", || {
        let quads = Gpu::new().and_then(|gpu| QuadRenderer::new(&gpu));
        quads.map(Box::new)
    })
}

pub(super) fn open_holes(quads: &mut QuadRenderer, holes: &[Hole]) {
    for (number, is_drawn) in holes {
        quads.set_hole(*number, *is_drawn);
    }
}

pub(super) fn acquire(surface: &mut RenderSurface) -> Result<Option<Frame>, aratu_vulkan::Error> {
    for _ in 0..ACQUIRE_ATTEMPTS {
        match surface.acquire()? {
            Acquired::Frame(frame) => return Ok(Some(frame)),
            Acquired::Retry => {}
            Acquired::Skip => break,
        }
    }
    Ok(None)
}

impl TakeOver {
    pub(super) fn prepare(self) -> Result<Prepared, Error> {
        let mut quads = start_vulkan()?;
        let (width, height) = self.size;
        let window = self.window;
        let swapchain = in_span(c"attach", || {
            RenderSurface::new(&quads, window, width, height)
        });
        let mut swapchain = swapchain?;
        swapchain.set_translucent(!self.holes.is_empty());
        open_holes(&mut quads, &self.holes);
        let mut prepared = Prepared {
            quads,
            swapchain,
            scene: SceneMirror::default(),
        };
        in_span(c"first frame", || prepared.show(&self.scene, self.clear))?;
        prepared.scene = self.scene;
        Ok(prepared)
    }

    pub(super) fn prepare_apart(self) -> Option<Receiver<Result<Prepared, Error>>> {
        let (send, receive) = channel();
        let work = move || {
            ThreadRole::Works.take();
            let _is_awaited = send.send(self.prepare());
        };
        let thread = thread::Builder::new().name("aratu-vulkan".into());
        thread.spawn(work).ok().map(|_| receive)
    }
}

impl Prepared {
    pub(super) fn show(&mut self, scene: &SceneMirror, clear: Rgba) -> Result<(), Error> {
        let Some(frame) = acquire(&mut self.swapchain)? else {
            return Ok(());
        };
        let mut changes = scene.changes_since(&self.scene);
        (self.quads).render(&frame, clear, &mut changes, |_| false)?;
        self.swapchain.present()?;
        self.quads.last_frame().wait()?;
        Ok(())
    }
}
