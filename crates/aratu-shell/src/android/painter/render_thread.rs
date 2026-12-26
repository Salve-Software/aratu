//! The render thread: when to draw, and when to show what was drawn.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use aratu_android::{Choreographer, ForeignLooper, Poll, ThreadLooper, ThreadRole};

use super::canvas::Canvas;
use super::frame_rate::FrameRate;
use super::state::{
    FrameState, HeldFrame, KeyboardSync, Shared, TimedFrame, WindowReader, WindowState, lock,
    notify_collected, once_taken, smoothed,
};
use crate::Error;
use crate::trace::{self, in_span};

const OWED_FRAME_GRACE: Duration = Duration::from_millis(4);
const MAX_COLLECT_WAIT: Duration = Duration::from_millis(100);
const COLLECT_MARGIN: Duration = Duration::from_millis(3);
const ISOLATED_AFTER: Duration = Duration::from_millis(100);

pub(super) struct RenderThread {
    pub(super) shared: Arc<Shared>,
    pub(super) looper: Receiver<ForeignLooper>,
    pub(super) thread: JoinHandle<()>,
}

pub(super) static PREWARMED: Mutex<Option<RenderThread>> = Mutex::new(None);

impl RenderThread {
    pub(super) fn new(display: Option<[u32; 2]>) -> Result<Self, Error> {
        let shared = Arc::<Shared>::default();
        let (ready, looper) = channel();
        let drawing = Arc::clone(&shared);
        let paint = move || {
            ThreadRole::Draws.take();
            let _leaving = Leaving(Arc::clone(&drawing));
            let looper = ThreadLooper::prepare();
            let _ = ready.send(looper.as_foreign().clone());
            let mut canvas = Canvas::new(Arc::clone(&drawing), looper.as_foreign().clone());
            canvas.prepare_before_the_window(display);
            let Some(clock) = Choreographer::new(|| ()) else {
                return;
            };
            let hand = PaintLoop {
                shared: drawing,
                canvas,
                clock,
                frame_rate: FrameRate::default(),
                is_playing: false,
                drew_this_refresh: false,
                is_frame_ahead: false,
                drawn_at: None,
                queued: 0,
                collect_timeout: MAX_COLLECT_WAIT,
                rest_work_in: None,
            };
            hand.run(&looper);
        };
        let thread = std::thread::Builder::new().name("aratu-render".into());
        let thread = thread.spawn(paint).map_err(|_| Error::Painter)?;
        Ok(Self {
            shared,
            looper,
            thread,
        })
    }
}

struct Leaving(Arc<Shared>);

impl Drop for Leaving {
    fn drop(&mut self) {
        lock(&self.0.state).is_gone = true;
        self.0.done.notify_all();
    }
}

struct PaintLoop {
    shared: Arc<Shared>,
    canvas: Canvas,
    clock: Choreographer,
    frame_rate: FrameRate,
    is_playing: bool,
    drew_this_refresh: bool,
    is_frame_ahead: bool,
    drawn_at: Option<Instant>,
    queued: usize,
    collect_timeout: Duration,
    rest_work_in: Option<Duration>,
}

impl PaintLoop {
    fn run(mut self, looper: &ThreadLooper) {
        let mut waiting: Option<Instant> = None;
        loop {
            let patience = if let Some(until) = waiting {
                Some(until.saturating_duration_since(Instant::now()))
            } else {
                let timers = [self.frame_rate.time_held(), self.rest_work_in];
                timers.into_iter().flatten().min()
            };
            let polled = match patience {
                Some(patience) => looper.poll_once_timeout(patience),
                None => looper.poll_once(),
            };
            let is_quiet = matches!(polled, Ok(Poll::Timeout) | Err(_));
            let late = waiting.is_some() && is_quiet;
            let refresh = self.clock.take_refresh();
            if let Some(refresh) = &refresh {
                self.shared.heard(refresh);
            }
            let ticked = refresh.is_some();
            let Some((brought, owed)) = self.take_requests() else {
                return;
            };
            self.frame_rate.release_when_still();
            let already = if ticked {
                std::mem::take(&mut self.drew_this_refresh)
            } else {
                self.drew_this_refresh
            };
            if brought {
                self.is_frame_ahead |= self.is_playing && already && !ticked;
                waiting = None;
                self.draw();
            } else if late || (ticked && self.is_playing) {
                let skipped = ticked && std::mem::take(&mut self.is_frame_ahead);
                let owed = owed.filter(|_| ticked && !skipped);
                waiting = owed.map(|begins| begins.max(Instant::now()) + OWED_FRAME_GRACE);
                if skipped || waiting.is_some() {
                    self.clock.request();
                } else {
                    self.draw();
                }
            } else if is_quiet || self.canvas.is_helped() {
                self.rest_work_in = self.work_at_rest();
            }
            self.answer_window_reader();
        }
    }

    fn answer_window_reader(&mut self) {
        let mut orders = lock(&self.shared.state);
        if !matches!(orders.window_reader, WindowReader::Waiting(_)) {
            return;
        }
        if !self.canvas.draws_in_window() {
            self.rest_work_in = self.rest_work_in.or(Some(Duration::ZERO));
            return;
        }
        let before = std::mem::replace(&mut orders.window_reader, WindowReader::Reading);
        drop(orders);
        if let WindowReader::Waiting(read) = before {
            read();
        }
    }

    fn work_at_rest(&mut self) -> Option<Duration> {
        match self.canvas.work_at_rest() {
            Ok(more) => more,
            Err(error) => {
                lock(&self.shared.state).failure = Some(error);
                None
            }
        }
    }

    fn take_requests(&mut self) -> Option<(bool, Option<Instant>)> {
        let mut orders = lock(&self.shared.state);
        loop {
            let coming = match &orders.window {
                WindowState::Attaching(window, rate) => Some((window.clone(), *rate)),
                WindowState::Detaching => None,
                WindowState::Detached | WindowState::Awaited | WindowState::Attached => break,
            };
            let size = orders.size;
            drop(orders);
            self.is_playing = false;
            self.rest_work_in = None;
            if self.canvas.has_window() {
                self.canvas.detach();
            }
            self.frame_rate = FrameRate::default();
            let attached = coming.map(|(window, highest_rate)| {
                self.canvas.attach(window.clone(), size)?;
                self.frame_rate = FrameRate::of(window, highest_rate);
                Ok::<_, Error>(())
            });
            orders = lock(&self.shared.state);
            match attached {
                Some(Ok(())) => {
                    if matches!(orders.window, WindowState::Attaching(..)) {
                        orders.window = WindowState::Attached;
                    }
                }
                Some(Err(error)) => {
                    orders.failure = Some(error);
                    orders.window = WindowState::Detached;
                }
                None => orders.window = WindowState::Detached,
            }
            self.shared.done.notify_all();
        }
        let size = orders.size;
        let next = (!orders.quit).then_some((orders.finished < orders.requested, orders.owed));
        let events = std::mem::take(&mut orders.view_events);
        let is_moving = std::mem::take(&mut orders.is_moving);
        let is_touched = std::mem::take(&mut orders.is_touched);
        let is_read = !matches!(orders.window_reader, WindowReader::None);
        drop(orders);
        self.canvas.set_window_read(is_read);
        if is_moving || is_touched || self.is_playing {
            self.frame_rate.hold();
        }
        if is_touched {
            self.canvas.expect_a_change();
            self.rest_work_in = Some(Duration::ZERO);
        }
        for (number, event) in events {
            self.canvas.set_native_view(number, event);
        }
        self.canvas.resize(size);
        next
    }

    fn draw(&mut self) {
        let _part = trace::span(c"draw");
        let (asked, began) = {
            let mut orders = lock(&self.shared.state);
            orders.started = orders.requested;
            (orders.requested, orders.began.take())
        };
        let drawn = in_span(c"render", || self.canvas.draw());
        let shown = if self.canvas.has_window() {
            drawn.and_then(|with| in_span(c"show", || self.present(with)))
        } else {
            drawn.map(|_| ())
        };
        self.is_playing = self.canvas.is_playing();
        self.rest_work_in = Some(Duration::ZERO);
        self.drew_this_refresh = true;
        let on_shown = {
            let mut orders = lock(&self.shared.state);
            orders.finished = asked;
            orders.draws_with_gpu = self.canvas.draws_in_window();
            orders.failure = shown.err().or(orders.failure.take());
            orders.on_shown.take_if(|(number, _)| *number <= asked)
        };
        self.shared.done.notify_all();
        if let Some((_, then)) = on_shown {
            once_taken(self.canvas.draws_in_window(), then);
        }
        if let Some(began) = began
            && self.canvas.wait_for_gpu().is_ok()
        {
            lock(&self.shared.state).timed = Some(TimedFrame {
                began,
                ready: Instant::now(),
                is_queued: self.canvas.draws_in_window(),
            });
        }
        self.canvas.show_blank_buffer();
        if self.is_playing {
            self.clock.request();
        }
    }

    fn present(&mut self, with: KeyboardSync) -> Result<(), Error> {
        let apart = self.drawn_at.replace(Instant::now());
        let apart =
            apart.is_none_or(|before| before.elapsed() > ISOLATED_AFTER) && !self.is_playing;
        let queued = std::mem::take(&mut self.queued);
        let moves = lock(&self.shared.placements).changed;
        if matches!(with, KeyboardSync::None) && !moves {
            self.queued = queued + 1;
            self.shared.show()?;
            return if apart { self.wait_for_gpu() } else { Ok(()) };
        }
        let most = lock(&self.shared.screen).max_queued();
        if queued.min(most) > 0 && !apart {
            self.mark_sent(queued.min(most));
        }
        self.wait_for_gpu()?;
        self.wait_for_collection();
        let patience = match with {
            KeyboardSync::None => {
                lock(&self.shared.state).held = Some(HeldFrame::NativeViews);
                Duration::ZERO
            }
            KeyboardSync::Driven { refresh, moves } => {
                self.avoid_collection(refresh);
                lock(&self.shared.state).held = Some(HeldFrame::Driven);
                moves();
                MAX_COLLECT_WAIT
            }
            KeyboardSync::Observed(from) => {
                let mut orders = lock(&self.shared.state);
                let from = from.checked_sub(orders.present_time).unwrap();
                orders.held = Some(HeldFrame::Observed(from));
                from.saturating_duration_since(Instant::now()) + MAX_COLLECT_WAIT
            }
        };
        self.wait_while(patience, |orders| orders.held.is_some());
        self.shared.present_held();
        self.mark_sent(1);
        Ok(())
    }

    fn mark_sent(&self, times: usize) {
        let sent = {
            let mut orders = lock(&self.shared.state);
            orders.marks_sent += 1;
            orders.marks_sent
        };
        notify_collected(Arc::clone(&self.shared), sent, times);
    }

    fn avoid_collection(&self, refresh: Duration) {
        let Some(collected) = lock(&self.shared.state).collected_at else {
            return;
        };
        let since = collected.elapsed().as_nanos() % refresh.as_nanos().max(1);
        let left = refresh.saturating_sub(Duration::from_nanos(since as u64));
        if left < COLLECT_MARGIN {
            std::thread::sleep(left + COLLECT_MARGIN / 4);
        }
    }

    fn wait_for_collection(&mut self) {
        let is_late = self.wait_while(self.collect_timeout, |orders| {
            orders.marks_collected < orders.marks_sent
        });
        self.collect_timeout = if is_late {
            MAX_COLLECT_WAIT
        } else {
            self.collect_timeout / 2
        };
    }

    fn wait_while(&self, patience: Duration, waits: impl Fn(&FrameState) -> bool) -> bool {
        let orders = lock(&self.shared.state);
        let held = |orders: &mut FrameState| {
            matches!(orders.window, WindowState::Attached) && !orders.quit && waits(orders)
        };
        let waited = self.shared.done.wait_timeout_while(orders, patience, held);
        !waited.unwrap_or_else(PoisonError::into_inner).1.timed_out()
    }

    fn wait_for_gpu(&self) -> Result<(), Error> {
        let _part = trace::span(c"gpu");
        self.canvas.wait_for_gpu()?;
        let mut orders = lock(&self.shared.state);
        if let Some(started) = orders.refresh.take() {
            orders.draw_time = smoothed(orders.draw_time, started.elapsed());
        }
        Ok(())
    }
}
