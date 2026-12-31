//! An app that is played again from the file of a session, call by call.

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{fs, io};

use aratu_scene::{Image, Scene};
use aratu_shell::stage::{Stage, Times};
use aratu_shell::{App, Cx, Error, Input, Pointer, Tick, TracePoint, View};

use super::Headless;
use super::pictures::write_picture;
use crate::host::inspector::touches::{self, Touched};
use crate::net::server;
use crate::screen::ScreenApp;
use crate::tape;
use crate::tape::arrivals::Arrival;
use crate::tape::calls::{At, Call};
use crate::tape::moments::{Taped, TapedCall, read};
use crate::tape::recorder::digest_of;
use crate::{background, clock, root, system};

const REFRESH: Duration = Duration::from_micros(8_333);
const TOO_NEAR: Duration = Duration::from_millis(1);
const LONGEST_WAIT: Duration = Duration::from_secs(20);
const LONGEST_WAIT_OF_ANOTHER: Duration = Duration::from_secs(1);
const SHORTEST_WAIT: Duration = Duration::from_millis(4);
const LONGEST_WAY_TO_REST: Duration = Duration::from_secs(1);

type OnFrame = fn(Tick) -> bool;
type Run = Rc<dyn Fn() -> Result<(), Error>>;

/// Where an app that is played again does something else than it did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub at: Duration,
    pub why: String,
}

#[derive(Clone, Copy)]
enum Finger {
    OfTool,
    Moved([f32; 2]),
}

struct Playing {
    headless: Headless,
    app: ScreenApp<OnFrame>,
    stage: Stage,
}

/// What somebody did in an app, played again without a window, with the clock and the answers of then. It
/// can be asked what a `Headless` app can. In another version, a touch finds its element by what it says.
pub struct Replay {
    playing: Option<Playing>,
    taped: Rc<Taped>,
    run: Run,
    next: usize,
    view: View,
    time: Duration,
    patience: Duration,
    due: Option<Duration>,
    difference: Option<Difference>,
    lost: Vec<Difference>,
    fingers: Vec<(Pointer, Finger)>,
}

// Those of a simulator are files of this computer. Those of another phone may be beside its session.
fn letters_of(taped: &Taped) -> Option<[PathBuf; 2]> {
    let letters = taped.letters.clone()?;
    letters.iter().all(|file| file.is_file()).then_some(letters)
}

fn why_it_looks_other(taped: &Taped) -> &'static str {
    if taped.letters.is_some() && letters_of(taped).is_none() {
        "words are wider or narrower, as the letters of its phone are not beside the file. What was touched is \
         found by what it says"
    } else {
        "the screen shows something else"
    }
}

// An iPhone tells an app something before it has a window.
fn has_room(view: &View) -> bool {
    view.width > 0.0 && view.height > 0.0
}

impl Deref for Replay {
    type Target = Headless;

    fn deref(&self) -> &Headless {
        &self.playing().headless
    }
}

impl Playing {
    fn begin(taped: &Taped, view: View, run: &Run) -> Self {
        system::do_as_on(Some(&taped.system), letters_of(taped));
        let mut headless = Headless::begin((view.width, view.height, view.scale));
        tape::play();
        tape::learn(&taped.before, &Headless::directory());
        let opened = root::opened_by(|| run());
        let (config, build) = opened.unwrap_or_else(|error| panic!("{error}"));
        let app = ScreenApp::new(build, config.font, (|_| false) as OnFrame);
        headless.config = Some(config);
        Self {
            headless,
            app,
            stage: Stage::default(),
        }
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.app.end(&mut self.headless.scene);
        }
        tape::stop();
        Headless::forget_the_phone();
        system::do_as_on(None, None);
    }
}

impl Replay {
    /// Opens the file of a session with the app that it is of: `Replay::open("lost.aratu", notes::run)`.
    #[track_caller]
    pub fn open(file: impl AsRef<Path>, run: impl Fn() -> Result<(), Error> + 'static) -> Self {
        let file = file.as_ref();
        let replay = Self::try_open(file, run);
        replay.unwrap_or_else(|error| panic!("{}: {error}", file.display()))
    }

    /// Does as `open`, and returns why it cannot.
    #[doc(hidden)]
    pub fn try_open(
        file: &Path,
        run: impl Fn() -> Result<(), Error> + 'static,
    ) -> Result<Self, String> {
        let tape = fs::read(file).map_err(|error| error.to_string())?;
        Self::with_letters_in(file.parent(), &tape, run)
    }

    /// Does as `open` for what is in such a file.
    #[doc(hidden)]
    pub fn of(tape: &[u8], run: impl Fn() -> Result<(), Error> + 'static) -> Result<Self, String> {
        Self::with_letters_in(None, tape, run)
    }

    fn with_letters_in(
        folder: Option<&Path>,
        tape: &[u8],
        run: impl Fn() -> Result<(), Error> + 'static,
    ) -> Result<Self, String> {
        let mut taped = read(tape)?;
        if let (Some(folder), Some(letters)) = (folder, &mut taped.letters) {
            for file in letters {
                *file = folder.join(&*file);
            }
        }
        let taped = Rc::new(taped);
        let mut views = taped.moments.iter().filter_map(|moment| moment.view);
        let view = views
            .find(has_room)
            .ok_or("the app ended before it was shown")?;
        let run: Run = Rc::new(run);
        Ok(Self {
            playing: Some(Playing::begin(&taped, view, &run)),
            taped,
            run,
            next: 0,
            view,
            time: Duration::ZERO,
            patience: LONGEST_WAIT,
            due: None,
            difference: None,
            lost: Vec::new(),
            fingers: Vec::new(),
        })
    }

    fn playing(&self) -> &Playing {
        self.playing.as_ref().expect("an app that is played")
    }

    fn playing_mut(&mut self) -> &mut Playing {
        self.playing.as_mut().expect("an app that is played")
    }

    fn begin_again(&mut self) {
        self.playing = None;
        *self = Self {
            playing: Some(Playing::begin(&self.taped, self.view, &self.run)),
            taped: Rc::clone(&self.taped),
            run: Rc::clone(&self.run),
            next: 0,
            view: self.view,
            time: Duration::ZERO,
            patience: LONGEST_WAIT,
            due: None,
            difference: None,
            lost: Vec::new(),
            fingers: Vec::new(),
        };
    }

    /// Returns how long the session is.
    pub fn length(&self) -> Duration {
        let last = self.taped.moments.last();
        last.map_or(Duration::ZERO, |last| Duration::from_nanos(last.at))
    }

    /// Returns how far it is played.
    pub fn time(&self) -> Duration {
        self.time
    }

    /// Plays to the end. It fails if a finger does not find what it touched.
    #[track_caller]
    pub fn play(&mut self) {
        while self.step() {}
        self.come_to_rest();
        if let Some(Difference { at, why }) = self.lost.first() {
            panic!("at {:.2} s {why}", at.as_secs_f64());
        }
    }

    /// Plays to a time of the session. To one before it is played from the start, which takes some
    /// milliseconds, as nothing that an app did can be undone.
    pub fn go_to(&mut self, time: Duration) {
        if time < self.time {
            self.begin_again();
        }
        let is_before = |moment: &TapedCall| Duration::from_nanos(moment.at) <= time;
        while self.taped.moments.get(self.next).is_some_and(is_before) {
            self.step();
        }
        self.play_frames_until(time);
        self.set_time(time);
    }

    /// Returns where the app first did something else than in the session, as another version does, or the
    /// same on a phone with other letters.
    pub fn difference(&self) -> Option<&Difference> {
        self.difference.as_ref()
    }

    /// Returns what the app shows.
    pub fn picture(&mut self) -> Image {
        self.playing_mut().headless.picture_as_it_is()
    }

    /// Writes what the app shows to a PNG file, and makes its folder.
    pub fn save_picture(&mut self, path: impl AsRef<Path>) -> io::Result<()> {
        write_picture(path.as_ref(), &self.picture())
    }

    #[doc(hidden)]
    pub fn calls(&self) -> usize {
        self.taped.moments.len()
    }

    #[doc(hidden)]
    pub fn arrivals(&self) -> usize {
        let moments = self.taped.moments.iter();
        moments.map(|moment| moment.arrivals.len()).sum()
    }

    pub(super) fn taped(&self) -> &Rc<Taped> {
        &self.taped
    }

    pub(super) fn next(&self) -> usize {
        self.next
    }

    pub(super) fn take_lost(&mut self) -> Vec<Difference> {
        std::mem::take(&mut self.lost)
    }

    fn is_another(&self) -> bool {
        self.difference.is_some()
    }

    fn note_difference(&mut self, why: String) {
        if !self.is_another() {
            self.patience = LONGEST_WAIT_OF_ANOTHER;
            self.difference = Some(Difference { at: self.time, why });
        }
    }

    fn set_time(&mut self, time: Duration) {
        self.time = time;
        let headless = &mut self.playing_mut().headless;
        headless.clock = time.as_secs_f64();
        clock::set_override(Some(headless.epoch + time));
    }

    /// Plays what the shell called next. Returns `false` at the end.
    #[doc(hidden)]
    pub fn step(&mut self) -> bool {
        let taped = Rc::clone(&self.taped);
        let Some(moment) = taped.moments.get(self.next) else {
            return false;
        };
        let at = Duration::from_nanos(moment.at);
        self.play_frames_until(at);
        self.set_time(at);
        tape::learn(&moment.told, &Headless::directory());
        self.let_in(&moment.arrivals);
        self.view = moment.view.unwrap_or(self.view);
        if let Some(view) = moment.view.filter(has_room) {
            self.playing_mut().headless.show_as_on_a_phone(&view);
        }
        let epoch = self.playing().headless.epoch;
        let time_of = |at: At| epoch + Duration::from_nanos(at);
        let times = Times {
            input: moment.input.map(time_of),
            seen: moment.seen.map(time_of),
        };
        let call = self.call_for(moment);
        let is_shown = self.make(call, times);
        let was = moment.digest.filter(|_| is_shown);
        if was.is_some_and(|was| was != digest_of(self.scene())) {
            self.note_difference(why_it_looks_other(&taped).into());
        }
        self.next += 1;
        true
    }

    fn let_in(&mut self, arrivals: &[Arrival]) {
        let began = Instant::now();
        for arrival in arrivals {
            if !tape::let_in(arrival.clone(), self.patience) {
                let what = self.name_of(arrival);
                self.note_difference(format!("nobody awaits {what}"));
                self.patience = (self.patience / 2).max(SHORTEST_WAIT);
            }
        }
        if self.is_another() {
            background::wait_until_done(self.patience);
            if background::is_any_pending() && began.elapsed() >= self.patience {
                self.patience = (self.patience / 2).max(SHORTEST_WAIT);
            }
            tape::let_in_what_is_made();
            server::answer_due();
        }
    }

    fn name_of(&self, arrival: &Arrival) -> String {
        let Some(door) = arrival.door() else {
            return "an image that is ready".into();
        };
        let moments = self.taped.moments[..self.next].iter();
        let told = [&self.taped.before].into_iter();
        let mut doors = told.chain(moments.map(|moment| &moment.told));
        let name = doors.find_map(|told| {
            let mut doors = told.doors.iter();
            doors.find_map(|(number, name)| (*number == door).then_some(name))
        });
        name.map_or_else(|| "what arrives".into(), |name| format!("`{name}`"))
    }

    // What had ended on the tape may take another app a little longer.
    pub(super) fn come_to_rest(&mut self) {
        self.play_frames_until(self.time + LONGEST_WAY_TO_REST);
    }

    // An app that does something else has frames that the tape has not, as a phone would give it.
    pub(super) fn play_frames_until(&mut self, until: Duration) {
        while self.is_another()
            && let Some(due) = self.due
            && due + TOO_NEAR < until
        {
            let delta = due.saturating_sub(self.time);
            self.set_time(due.max(self.time));
            self.let_in(&[]);
            self.make(Call::Frame(delta), Times::default());
        }
    }

    // A finger on a tool for who made the app touches nothing of the app.
    fn call_for(&mut self, moment: &TapedCall) -> Call {
        const NOTHING: Call = Call::Input(Input::Resize);
        let moved = |by: [f32; 2], x: f32, y: f32| (x + by[0], y + by[1]);
        match &moment.call {
            Call::Input(Input::Down { x, y, pointer }) => {
                let finger = if moment.is_of_tool {
                    Finger::OfTool
                } else {
                    Finger::Moved(self.away_from(moment.touched.as_ref(), [*x, *y]))
                };
                self.fingers.retain(|(other, _)| other != pointer);
                self.fingers.push((*pointer, finger));
                let Finger::Moved(by) = finger else {
                    return NOTHING;
                };
                let ((x, y), pointer) = (moved(by, *x, *y), *pointer);
                Call::Input(Input::Down { x, y, pointer })
            }
            Call::Input(Input::Move { x, y, pointer }) => match self.finger(*pointer) {
                Finger::OfTool => NOTHING,
                Finger::Moved(by) => {
                    let ((x, y), pointer) = (moved(by, *x, *y), *pointer);
                    Call::Input(Input::Move { x, y, pointer })
                }
            },
            Call::Input(Input::Up { x, y, pointer }) => {
                let finger = self.finger(*pointer);
                self.fingers.retain(|(other, _)| other != pointer);
                match finger {
                    Finger::OfTool => NOTHING,
                    Finger::Moved(by) => {
                        let ((x, y), pointer) = (moved(by, *x, *y), *pointer);
                        Call::Input(Input::Up { x, y, pointer })
                    }
                }
            }
            Call::Traced(pointer, points) => match self.finger(*pointer) {
                Finger::OfTool => NOTHING,
                Finger::Moved(by) => {
                    let points = points.iter();
                    let points = points.map(|([x, y], at)| (moved(by, *x, *y).into(), *at));
                    Call::Traced(*pointer, points.collect())
                }
            },
            Call::Act(id, action) => {
                let id = self.number_now(*id, moment.touched.as_ref());
                Call::Act(id, action.clone())
            }
            other => other.clone(),
        }
    }

    fn number_now(&mut self, id: u64, acted_on: Option<&Touched>) -> u64 {
        let Some(acted_on) = acted_on else { return id };
        touches::find_id_again(acted_on, id).unwrap_or_else(|| {
            let why = format!("a screen reader was on {acted_on}, which is no longer in sight");
            self.lost.push(Difference { at: self.time, why });
            id
        })
    }

    fn finger(&self, pointer: Pointer) -> Finger {
        let mut fingers = self.fingers.iter();
        let known = fingers.find_map(|(other, finger)| (*other == pointer).then_some(*finger));
        known.unwrap_or(Finger::Moved([0.0; 2]))
    }

    pub(super) fn find_again(&self, touched: Option<&Touched>, at: [f32; 2]) -> Option<[f32; 2]> {
        match touched.filter(|_| self.is_another()) {
            Some(touched) => touches::find_again(self.scene(), touched, at),
            None => Some(at),
        }
    }

    fn away_from(&mut self, touched: Option<&Touched>, at: [f32; 2]) -> [f32; 2] {
        if let Some([x, y]) = self.find_again(touched, at) {
            return [x - at[0], y - at[1]];
        }
        let Some(touched) = touched else {
            return [0.0; 2];
        };
        let why = format!("a finger touched {touched}, which is no longer in sight");
        self.lost.push(Difference { at: self.time, why });
        [0.0; 2]
    }

    fn make(&mut self, call: Call, times: Times) -> bool {
        let epoch = self.playing().headless.epoch;
        let traced = match &call {
            Call::Traced(_, points) => points.as_slice(),
            _ => &[],
        };
        let traced = traced.iter().map(|(place, at)| TracePoint {
            at: *place,
            time: epoch + Duration::from_nanos(*at),
        });
        let traced: Vec<TracePoint> = traced.collect();
        let view = self.view;
        let Playing {
            headless,
            app,
            stage,
        } = self.playing_mut();
        let scene = &mut headless.scene;
        let mut show = |call: &mut dyn FnMut(&mut ScreenApp<OnFrame>, &mut Cx)| {
            stage.call(scene, view, times, |cx| call(app, cx));
        };
        match call {
            Call::Start => show(&mut |app, cx| app.start(cx)),
            Call::Input(input) => show(&mut |app, cx| app.input(cx, input.clone())),
            Call::Traced(pointer, _) => show(&mut |app, cx| app.traced(cx, pointer, &traced)),
            Call::Act(id, action) => show(&mut |app, cx| app.access_action(cx, id, action.clone())),
            Call::Frame(delta) => {
                let tick = Tick {
                    frame: 0,
                    time: Duration::ZERO,
                    delta,
                    previous: None,
                };
                show(&mut |app, cx| {
                    app.frame(cx, tick);
                });
            }
            Call::Restore(saved) => {
                app.restore_state(&saved);
                return false;
            }
            Call::Prefer(preferences) => {
                app.set_preferences(preferences);
                return false;
            }
            Call::Link(link) => {
                app.open_link(&link);
                return false;
            }
            Call::Read => {
                app.access();
                return false;
            }
        }
        let next = stage.take_frame_at();
        let next = next.map(|next| next.saturating_duration_since(epoch));
        let soon = stage.wants_frame().then_some(self.time + REFRESH);
        let later = self.due.filter(|due| *due > self.time);
        self.due = [next, soon, later].into_iter().flatten().min();
        true
    }

    fn scene(&self) -> &Scene {
        &self.playing().headless.scene
    }
}
