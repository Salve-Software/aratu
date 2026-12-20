use std::time::{Duration, Instant};

use aratu_render::{FrameStart, WindowRenderer};
use aratu_scene::Scene;

use crate::stats::{FrameSample, Report};
use crate::{App, Config, Cx, Input, Tick, View};

/// How a call to `Session::frame` ended.
pub(crate) enum Step {
    Drawn { more: bool },
    Retry,
    Skipped,
    Finished,
}

/// The app, its scene and the bookkeeping of the frame loop, apart from any window system.
pub(crate) struct Session<A> {
    config: Config,
    app: A,
    scene: Scene,
    wants_frame: bool,
    epoch: Option<Instant>,
    last_frame: Option<Instant>,
    last_work: Duration,
    frames: u64,
    samples: Vec<FrameSample>,
}

impl<A: App> Session<A> {
    pub(crate) fn new(config: Config, app: A) -> Self {
        Self {
            config,
            app,
            scene: Scene::new(),
            wants_frame: false,
            epoch: None,
            last_frame: None,
            last_work: Duration::ZERO,
            frames: 0,
            samples: Vec::new(),
        }
    }

    pub(crate) fn config(&self) -> &Config {
        &self.config
    }

    pub(crate) fn report(&self) -> Report {
        Report::new(&self.samples)
    }

    pub(crate) fn start(&mut self, view: View) {
        let mut cx = Cx {
            scene: &mut self.scene,
            view,
            wants_frame: &mut self.wants_frame,
        };
        self.app.start(&mut cx);
    }

    /// Hands the input to the app and says whether a frame is now wanted.
    pub(crate) fn input(&mut self, view: View, input: Input) -> bool {
        let mut cx = Cx {
            scene: &mut self.scene,
            view,
            wants_frame: &mut self.wants_frame,
        };
        self.app.input(&mut cx, input);
        self.wants_frame || self.scene.is_dirty()
    }

    pub(crate) fn frame(&mut self, renderer: &mut dyn WindowRenderer, view: View) -> Step {
        let before_acquire = Instant::now();
        match renderer.begin() {
            FrameStart::Ready => {}
            FrameStart::Retry => return Step::Retry,
            FrameStart::Skip => return Step::Skipped,
        }

        let start = Instant::now();
        let tick = Tick {
            frame: self.frames,
            time: start - *self.epoch.get_or_insert(start),
            delta: self.last_frame.map_or(Duration::ZERO, |last| start - last),
            work: self.last_work,
            previous: self.samples.last().copied(),
        };
        self.last_frame = Some(start);

        self.wants_frame = false;
        let mut cx = Cx {
            scene: &mut self.scene,
            view,
            wants_frame: &mut self.wants_frame,
        };
        let animating = self.app.frame(&mut cx, tick);
        let updated = Instant::now();

        let sync = renderer.sync(&mut self.scene, view.scale);
        let uploaded = Instant::now();

        let draw_calls = renderer.render(self.config.background);
        let encoded = Instant::now();

        renderer.present();
        let presented = Instant::now();
        self.last_work = presented - start;

        if self.frames == 0
            && let Some(announce) = self.config.on_first_frame
        {
            announce();
        }

        if self.config.max_frames.is_some() {
            self.samples.push(FrameSample {
                at: start,
                acquire: start - before_acquire,
                update: updated - start,
                upload: uploaded - updated,
                encode: encoded - uploaded,
                present: presented - encoded,
                bytes_uploaded: sync.bytes,
                buffer_writes: sync.writes,
                draw_calls,
            });
        }

        self.frames += 1;
        if self.config.max_frames.is_some_and(|max| self.frames >= max) {
            return Step::Finished;
        }
        Step::Drawn {
            more: animating || self.wants_frame || self.scene.is_dirty(),
        }
    }
}
