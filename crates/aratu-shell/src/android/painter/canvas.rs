//! What draws the scene. The compositor of the system moves surfaces that the processor drew, which
//! is enough for most screens. One with too much to draw again in each frame goes to Vulkan, which
//! starts beside the surfaces, and comes back once it is calm (ADR-0078).

use std::io;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use aratu_android::{ForeignLooper, SharedBuffer, Window, release_unused_memory};
use aratu_render::SceneChanges;
use aratu_scene::Rgba;
use aratu_surfaces::{SurfaceTree, tile_size};
use aratu_vulkan::{Frame, QuadRenderer, RenderSurface};

use super::compositor::WindowCompositor;
use super::load::Load;
use super::state::{KeyboardSync, Screen, Shared, ViewEvent, lock};
use super::takeover::{Hole, Prepared, TakeOver, acquire, open_holes, start_vulkan};
use crate::trace::{self, in_span};
use crate::{Backend, Error};

const BUFFERS_AHEAD: usize = 4;
const REST_AFTER: Duration = Duration::from_secs(1);
const PAUSE: Duration = Duration::from_millis(100);
const PIXELS_THAT_LEAVE_UNUSED_MEMORY: u64 = 300_000;
const START_POLL: Duration = Duration::from_millis(2);

#[derive(Default)]
enum Vulkan {
    #[default]
    Off,
    Starting(Receiver<Result<Prepared, Error>>),
    Drawing(Box<QuadRenderer>),
    Broken,
}

pub(super) struct Canvas {
    shared: Arc<Shared>,
    looper: ForeignLooper,
    window: Option<(Window, (u32, u32))>,
    message: SceneChanges,
    buffers_ahead: Vec<SharedBuffer>,
    tree: Option<SurfaceTree<WindowCompositor>>,
    vulkan: Vulkan,
    native_views: Vec<Hole>,
    is_shown_off_screen: bool,
    is_window_read: bool,
    lacks_blank_buffer: bool,
    load: Load,
    clear: Rgba,
    drawn_at: Instant,
    has_rested: bool,
    has_unused_memory: bool,
    expects_a_change: bool,
}

pub(super) fn draws_surfaces(backend: Backend) -> bool {
    let is_asked = matches!(backend, Backend::Auto | Backend::Adaptive | Backend::Layers);
    is_asked && WindowCompositor::is_supported()
}

impl Canvas {
    pub(super) fn new(shared: Arc<Shared>, looper: ForeignLooper) -> Self {
        Self {
            shared,
            looper,
            window: None,
            message: SceneChanges::default(),
            buffers_ahead: Vec::new(),
            tree: None,
            vulkan: Vulkan::Off,
            native_views: Vec::new(),
            is_shown_off_screen: false,
            is_window_read: false,
            lacks_blank_buffer: false,
            load: Load::default(),
            clear: Rgba::TRANSPARENT,
            drawn_at: Instant::now(),
            has_rested: false,
            has_unused_memory: false,
            expects_a_change: false,
        }
    }

    pub(super) fn prepare_before_the_window(&mut self, display: Option<[u32; 2]>) {
        if !WindowCompositor::is_supported() {
            self.vulkan = start_vulkan().map_or(Vulkan::Broken, Vulkan::Drawing);
        } else if let Some(display) = display {
            let make = || SharedBuffer::allocate(tile_size(display)).ok();
            let buffers = std::iter::repeat_with(make).take(BUFFERS_AHEAD);
            in_span(c"prepare", || self.buffers_ahead.extend(buffers.flatten()));
        }
    }

    pub(super) fn attach(&mut self, window: Window, size: (u32, u32)) -> Result<(), Error> {
        self.window = Some((window.clone(), size));
        self.make_tree();
        let Some(tree) = &mut self.tree else {
            return self.attach_vulkan();
        };
        let compositor = tree.compositor_mut();
        lock(&self.shared.screen).surfaces = Some(compositor.transaction());
        if compositor.set_window(&window).is_err() {
            return self.draw_without_surfaces();
        }
        self.lacks_blank_buffer = true;
        Ok(())
    }

    fn make_tree(&mut self) {
        if self.tree.is_some() || !draws_surfaces(lock(&self.shared.state).backend) {
            return;
        }
        let mut tree = WindowCompositor::new(self.looper.clone()).map(SurfaceTree::new);
        for buffer in std::mem::take(&mut self.buffers_ahead) {
            if let Some(tree) = &mut tree {
                tree.stock(buffer.size(), buffer);
            }
        }
        self.tree = tree;
    }

    pub(super) fn has_window(&self) -> bool {
        self.window.is_some()
    }

    // The surfaces do not need it, and the first frame does not wait for it.
    pub(super) fn show_blank_buffer(&mut self) {
        let is_due = std::mem::take(&mut self.lacks_blank_buffer) && !self.draws_in_window();
        if let Some((window, _)) = self.window.as_ref().filter(|_| is_due) {
            in_span(c"blank", || window.show_blank());
        }
    }

    fn attach_vulkan(&mut self) -> Result<(), Error> {
        if let Vulkan::Drawing(quads) = &self.vulkan
            && let Ok(swapchain) = self.swapchain_of(quads)
        {
            lock(&self.shared.screen).swapchain = Some(swapchain);
            return Ok(());
        }
        let mut fresh = start_vulkan()?;
        open_holes(&mut fresh, &self.native_views);
        let swapchain = self.swapchain_of(&fresh)?;
        self.vulkan = Vulkan::Drawing(fresh);
        self.request_full_scene();
        lock(&self.shared.screen).swapchain = Some(swapchain);
        Ok(())
    }

    fn swapchain_of(&self, quads: &QuadRenderer) -> Result<RenderSurface, Error> {
        let Some((window, (width, height))) = self.window.clone() else {
            return Err(Error::Painter);
        };
        let made = in_span(c"attach", || {
            RenderSurface::new(quads, window, width, height)
        });
        let mut swapchain = made?;
        swapchain.set_translucent(!self.native_views.is_empty());
        Ok(swapchain)
    }

    pub(super) fn detach(&mut self) {
        *lock(&self.shared.screen) = Screen::default();
        self.window = None;
        if self.tree.take().is_some() {
            self.vulkan = Vulkan::Off;
        } else if let Vulkan::Drawing(quads) = &mut self.vulkan {
            quads.free_memory();
        }
        self.request_full_scene();
    }

    fn request_full_scene(&self) {
        let content = &mut *lock(&self.shared.content);
        content.changes.clear();
        content.needs_full_scene = true;
    }

    pub(super) fn draws_in_window(&self) -> bool {
        matches!(self.vulkan, Vulkan::Drawing(_))
    }

    pub(super) fn resize(&mut self, size: (u32, u32)) {
        let is_blank = !self.draws_in_window();
        if let Some((window, known)) = &mut self.window
            && std::mem::replace(known, size) != size
            && is_blank
        {
            window.show_blank();
        }
        if let Some(swapchain) = &mut lock(&self.shared.screen).swapchain {
            swapchain.resize(size.0, size.1);
            swapchain.set_translucent(!self.native_views.is_empty());
        }
    }

    pub(super) fn set_native_view(&mut self, number: u32, event: ViewEvent) {
        self.native_views.retain(|(hosted, _)| *hosted != number);
        if event != ViewEvent::Removed {
            self.native_views.push((number, event == ViewEvent::Drawn));
        }
        if let Vulkan::Drawing(quads) = &mut self.vulkan {
            quads.set_hole(number, event == ViewEvent::Drawn);
        }
    }

    pub(super) fn set_window_read(&mut self, is_read: bool) {
        self.is_window_read = is_read;
    }

    pub(super) fn expect_a_change(&mut self) {
        if !self.draws_in_window() {
            self.expects_a_change = true;
            self.has_rested = false;
            self.drawn_at = Instant::now();
        }
    }

    pub(super) fn is_playing(&self) -> bool {
        match (&self.vulkan, &self.tree) {
            _ if self.window.is_none() => false,
            (Vulkan::Drawing(quads), _) => quads.is_playing(),
            (_, Some(tree)) => tree.scene().is_playing(),
            _ => false,
        }
    }

    pub(super) fn is_helped(&self) -> bool {
        self.tree.as_ref().is_some_and(SurfaceTree::is_helped)
    }

    pub(super) fn wait_for_gpu(&self) -> Result<(), Error> {
        match &self.vulkan {
            Vulkan::Drawing(quads) => Ok(quads.last_frame().wait()?),
            _ => Ok(()),
        }
    }

    fn take_message(&mut self) -> KeyboardSync {
        let content = &mut *lock(&self.shared.content);
        std::mem::swap(&mut content.changes, &mut self.message);
        self.clear = content.clear;
        std::mem::take(&mut content.keyboard)
    }

    pub(super) fn draw(&mut self) -> Result<KeyboardSync, Error> {
        self.drawn_at = Instant::now();
        self.has_rested = false;
        if self.draws_in_window() {
            return self.draw_with_vulkan();
        }
        self.make_tree();
        let with = self.take_message();
        let Some(tree) = &mut self.tree else {
            return Ok(with);
        };
        let began = Instant::now();
        let drawn = tree.draw(&mut self.message, self.clear, began);
        if self.window.is_none() {
            if drawn.and_then(|_| self.show_off_screen_once()).is_err() {
                self.tree = None;
                self.request_full_scene();
            }
            return Ok(with);
        }
        let shown = drawn.and_then(|work| tree.show().map(|()| work));
        let Ok(work) = shown else {
            self.draw_without_surfaces()?;
            return Ok(with);
        };
        self.has_unused_memory |= work.pixels >= PIXELS_THAT_LEAVE_UNUSED_MEMORY;
        self.load.add(began, work.drawing, work.first_uses > 0);
        if matches!(with, KeyboardSync::None) {
            self.start_vulkan_if_needed()?;
        }
        Ok(with)
    }

    fn show_off_screen_once(&mut self) -> io::Result<()> {
        let is_shown = std::mem::replace(&mut self.is_shown_off_screen, true);
        if let Some(tree) = self.tree.as_mut().filter(|_| !is_shown)
            && tree.compositor_mut().start_off_screen()
        {
            let _part = trace::span(c"off screen");
            tree.show()?;
            lock(&tree.compositor().transaction()).apply(None);
        }
        Ok(())
    }

    fn needs_vulkan(&self) -> bool {
        self.load.is_too_much() || !self.native_views.is_empty() || self.is_window_read
    }

    fn count_what_was_drawn_ahead(&mut self) {
        let tree = self.tree.as_mut();
        let took = tree.map(|tree| tree.compositor_mut().helper.take_drawing_time());
        if let Some(took) = took.filter(|took| !took.is_zero()) {
            self.load.add_tile_ahead(Instant::now(), took);
        }
    }

    fn start_vulkan_if_needed(&mut self) -> Result<(), Error> {
        self.count_what_was_drawn_ahead();
        let may_start = lock(&self.shared.state).backend != Backend::Layers;
        match &self.vulkan {
            Vulkan::Off if may_start && self.needs_vulkan() => {
                let coming = self.take_over().and_then(TakeOver::prepare_apart);
                self.vulkan = coming.map_or(Vulkan::Broken, Vulkan::Starting);
            }
            Vulkan::Starting(coming) => match coming.try_recv() {
                Ok(Ok(prepared)) => self.hand_over_to(prepared)?,
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => self.vulkan = Vulkan::Broken,
                Err(TryRecvError::Empty) => {}
            },
            _ => {}
        }
        Ok(())
    }

    fn take_over(&self) -> Option<TakeOver> {
        let (window, size) = self.window.clone()?;
        Some(TakeOver {
            window,
            size,
            holes: self.native_views.clone(),
            clear: self.clear,
            scene: self.tree.as_ref()?.scene().clone(),
        })
    }

    fn draw_without_surfaces(&mut self) -> Result<(), Error> {
        if !self.draws_in_window() {
            self.hand_over()?;
        }
        if let Some(changes) = lock(&self.shared.screen).surfaces.take() {
            lock(&changes).apply(None);
        }
        self.tree = None;
        Ok(())
    }

    fn hand_over(&mut self) -> Result<(), Error> {
        let prepared = match &self.vulkan {
            Vulkan::Starting(coming) => coming.recv().map_err(|_| Error::Painter)?,
            _ => self.take_over().ok_or(Error::Painter)?.prepare(),
        };
        self.hand_over_to(prepared?)
    }

    // The surfaces go once the frame that Vulkan drew under them is ready.
    fn hand_over_to(&mut self, mut prepared: Prepared) -> Result<(), Error> {
        let _part = trace::span(c"to Vulkan");
        self.shared.show()?;
        let (Some(tree), Some((_, (width, height)))) = (&mut self.tree, &self.window) else {
            return Ok(());
        };
        open_holes(&mut prepared.quads, &self.native_views);
        prepared.swapchain.resize(*width, *height);
        (prepared.swapchain).set_translucent(!self.native_views.is_empty());
        prepared.show(tree.scene(), self.clear)?;
        lock(&self.shared.placements).place(&prepared.quads);
        tree.clear();
        tree.compositor_mut().helper.go_home();
        lock(&self.shared.screen).swapchain = Some(prepared.swapchain);
        self.vulkan = Vulkan::Drawing(prepared.quads);
        self.has_unused_memory = true;
        Ok(())
    }

    fn draw_with_vulkan(&mut self) -> Result<KeyboardSync, Error> {
        let frame = in_span(c"acquire", || self.acquire_frame())?;
        let Some(frame) = frame else {
            return Ok(std::mem::take(&mut lock(&self.shared.content).keyboard));
        };
        let with = self.take_message();
        let Vulkan::Drawing(quads) = &mut self.vulkan else {
            return Ok(with);
        };
        if let Some(tree) = &mut self.tree {
            tree.follow(&self.message);
        }
        let (clear, message, seats) = (self.clear, &mut self.message, &self.shared.placements);
        let awaited = |quads: &QuadRenderer| {
            let moves = lock(seats).update(quads);
            moves || !matches!(with, KeyboardSync::None)
        };
        let drawn = in_span(c"record", || quads.render(&frame, clear, message, awaited))?;
        lock(&self.shared.content).draw_calls = drawn;
        Ok(with)
    }

    fn acquire_frame(&self) -> Result<Option<Frame>, aratu_vulkan::Error> {
        let Vulkan::Drawing(quads) = &self.vulkan else {
            return Ok(None);
        };
        let viewport = lock(&self.shared.content).changes.viewport();
        let viewport = viewport.or(quads.viewport());
        let size = viewport.map(|viewport| (viewport.width, viewport.height));
        let mut screen = lock(&self.shared.screen);
        let swapchain = screen.swapchain.as_mut();
        let Some(swapchain) = swapchain.filter(|surface| size == Some(surface.size())) else {
            return Ok(None);
        };
        quads.blocking_frame().wait()?;
        acquire(swapchain)
    }

    // Does a part of what can wait, and returns after how long there is more to do.
    pub(super) fn work_at_rest(&mut self) -> Result<Option<Duration>, Error> {
        match self.prepare_or_rest() {
            Err(Error::Surfaces(_)) => self.draw_without_surfaces().map(|()| None),
            done => done,
        }
    }

    fn prepare_or_rest(&mut self) -> Result<Option<Duration>, Error> {
        if self.tree.is_none() || self.window.is_none() {
            return Ok(None);
        }
        if self.draws_in_window() {
            return self.come_back_when_calm();
        }
        self.start_vulkan_if_needed()?;
        let sharpen_in = self.sharpen_if_due()?;
        let Some(tree) = &mut self.tree else {
            return Ok(None);
        };
        let is_helped = tree.prepare()? || self.expects_a_change && tree.stock_up()?;
        if matches!(self.vulkan, Vulkan::Starting(_)) {
            return Ok(Some(START_POLL));
        }
        if is_helped {
            return Ok(None);
        }
        self.expects_a_change = false;
        let left = REST_AFTER.saturating_sub(self.drawn_at.elapsed());
        if !left.is_zero() {
            let next = self.release_memory_in_a_pause().unwrap_or(left);
            return Ok(Some(sharpen_in.map_or(next, |sharpen| sharpen.min(next))));
        }
        if !std::mem::replace(&mut self.has_rested, true) {
            let has_drawn = tree.rest()?;
            tree.compositor_mut().helper.go_home();
            if has_drawn || lock(&tree.compositor().transaction()).frees_memory() {
                self.shared.show()?;
            }
            release_unused_memory();
        }
        Ok(None)
    }

    fn sharpen_if_due(&mut self) -> Result<Option<Duration>, Error> {
        let Some(tree) = &mut self.tree else {
            return Ok(None);
        };
        let left = (tree.sharpens_at()).map(|at| at.saturating_duration_since(Instant::now()));
        if left.is_some_and(|left| left.is_zero()) {
            in_span(c"sharpen", || tree.sharpen(Instant::now()))?;
            self.shared.show()?;
            return Ok(None);
        }
        Ok(left)
    }

    fn release_memory_in_a_pause(&mut self) -> Option<Duration> {
        if !self.has_unused_memory {
            return None;
        }
        let left = PAUSE.saturating_sub(self.drawn_at.elapsed());
        if left.is_zero() {
            self.has_unused_memory = false;
            release_unused_memory();
            return None;
        }
        Some(left)
    }

    fn come_back_when_calm(&mut self) -> Result<Option<Duration>, Error> {
        let pause = self.release_memory_in_a_pause();
        if pause.is_some() || !self.native_views.is_empty() || self.is_window_read {
            return Ok(pause);
        }
        let left = (self.load.rest_needed()).saturating_sub(self.drawn_at.elapsed());
        if left.is_zero() {
            self.hand_back()?;
            return Ok(Some(Duration::ZERO));
        }
        Ok(Some(left))
    }

    // The surfaces cover the last frame of Vulkan, which looks the same, and then it goes.
    fn hand_back(&mut self) -> Result<(), Error> {
        let _part = trace::span(c"to surfaces");
        let Some(tree) = &mut self.tree else {
            return Ok(());
        };
        tree.render(&mut SceneChanges::default(), self.clear, Instant::now())?;
        self.shared.show()?;
        lock(&self.shared.screen).swapchain = None;
        self.vulkan = Vulkan::Off;
        self.load.came_back();
        if let Some((window, _)) = &self.window {
            window.show_blank();
        }
        Ok(())
    }
}
