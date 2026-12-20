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

#[cfg(test)]
mod tests {
    use super::*;
    use aratu_render::SyncStats;
    use aratu_scene::Rgba;

    #[derive(Default)]
    struct Recorder(Vec<Tick>);

    impl App for Recorder {
        fn start(&mut self, _: &mut Cx) {}

        fn frame(&mut self, _: &mut Cx, tick: Tick) -> bool {
            self.0.push(tick);
            true
        }
    }

    struct Renderer(FrameStart);

    impl WindowRenderer for Renderer {
        fn resize(&mut self, _: u32, _: u32) {}

        fn size(&self) -> (u32, u32) {
            (8, 8)
        }

        fn begin(&mut self) -> FrameStart {
            std::mem::replace(&mut self.0, FrameStart::Ready)
        }

        fn sync(&mut self, _: &mut Scene, _: f32) -> SyncStats {
            SyncStats {
                bytes: 32,
                writes: 1,
            }
        }

        fn render(&mut self, _: Rgba) -> u32 {
            3
        }

        fn present(&mut self) {}
    }

    const VIEW: View = View {
        width: 8.0,
        height: 8.0,
        scale: 1.0,
        safe_area: crate::Insets::all(0.0),
    };

    #[test]
    fn a_tick_reports_the_last_drawn_frame_across_retries() {
        let config = Config {
            max_frames: Some(2),
            ..Config::default()
        };
        let mut session = Session::new(config, Recorder::default());
        let mut renderer = Renderer(FrameStart::Ready);
        session.frame(&mut renderer, VIEW);
        assert!(session.app.0[0].previous.is_none());
        renderer.0 = FrameStart::Retry;
        assert!(matches!(session.frame(&mut renderer, VIEW), Step::Retry));
        renderer.0 = FrameStart::Skip;
        assert!(matches!(session.frame(&mut renderer, VIEW), Step::Skipped));
        assert!(matches!(session.frame(&mut renderer, VIEW), Step::Finished));
        let tick = session.app.0[1];
        assert_eq!(tick.frame, 1);
        let sample = tick.previous.expect("the first frame was drawn");
        assert_eq!(sample.work(), tick.work);
        assert_eq!(sample.bytes_uploaded, 32);
        assert_eq!(sample.draw_calls, 3);
    }

    #[test]
    fn unbounded_runs_keep_no_frame_samples() {
        let mut session = Session::new(Config::default(), Recorder::default());
        let mut renderer = Renderer(FrameStart::Ready);
        session.frame(&mut renderer, VIEW);
        session.frame(&mut renderer, VIEW);
        assert!(session.app.0[1].previous.is_none());
        assert!(session.samples.is_empty());
    }
}
