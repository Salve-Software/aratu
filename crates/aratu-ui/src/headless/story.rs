//! A session told in words, for who looks for what went wrong in it.

use std::fmt::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;
use std::time::Duration;

use aratu_shell::{
    AccessAction, AppState, Appearance, BackPreview, EditState, Input, Key, Modifiers, Pointer,
    View,
};
use rustc_hash::FxHashMap;

use super::replay::Replay;
use crate::Moment;
use crate::host::inspector::touches;
use crate::tape::arrivals::{Arrival, Served};
use crate::tape::calls::{At, Call};
use crate::tape::moments::{Taped, TapedCall};

const MOST_READ: usize = 10;
const LONGEST: usize = 60;
const STAYS_WITHIN: f32 = 10.0;
const LONG: Duration = Duration::from_millis(400);
const KEYBOARD: f32 = 100.0;
const GOES_BACK: &str = "goes back";

/// Something that happened in a session, and what it changed on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionEvent {
    pub at: Duration,
    pub what: String,
    /// What can be read since then, and could not before.
    pub came: Vec<String>,
    /// What can no longer be read.
    pub went: Vec<String>,
}

fn shortened(text: &str) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn listed(texts: &[String]) -> String {
    let shown: Vec<String> = texts
        .iter()
        .take(MOST_READ)
        .map(|text| format!("{text:?}"))
        .collect();
    let more = texts.len().saturating_sub(MOST_READ);
    let shown = shown.join(", ");
    if more == 0 {
        shown
    } else {
        format!("{shown} and {more} more")
    }
}

impl fmt::Display for SessionEvent {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{:8.2} s  {}", self.at.as_secs_f64(), self.what)?;
        for (sign, texts) in [('+', &self.came), ('-', &self.went)] {
            if !texts.is_empty() {
                write!(out, "\n{:12}{sign} {}", "", listed(texts))?;
            }
        }
        Ok(())
    }
}

struct Finger {
    pointer: Pointer,
    began: Duration,
    from: [f32; 2],
    to: [f32; 2],
    on: String,
}

struct Asked {
    name: String,
    at: At,
    status: Option<u16>,
    bytes: usize,
}

enum Goes {
    Typing(String),
    Scrolling([f32; 2]),
    Spreading(f32),
}

struct Teller<F> {
    on_event: F,
    open: Option<(SessionEvent, Vec<String>)>,
    fingers: Vec<Finger>,
    goes: Option<Goes>,
    asked: FxHashMap<u64, Asked>,
    view: Option<View>,
    is_restored: bool,
    is_open: bool,
    is_away: bool,
}

impl Replay {
    /// Plays the rest of the session, and tells what somebody did, what servers answered and what could be
    /// read after it. `on_event` gets each event and the app as it was before the next one.
    pub fn tell(&mut self, on_event: impl FnMut(&SessionEvent, &mut Self)) {
        let mut teller = Teller {
            on_event,
            open: None,
            fingers: Vec::new(),
            goes: None,
            asked: FxHashMap::default(),
            view: None,
            is_restored: false,
            is_open: false,
            is_away: false,
        };
        let taped = Rc::clone(self.taped());
        while let Some(moment) = taped.moments.get(self.next()) {
            let at = since_begin(moment.at);
            teller.watch(self, moment, |replay| replay.play_frames_until(at));
            teller.hear_before(self, moment);
            teller.watch(self, moment, |replay| _ = replay.step());
            teller.hear_after(self, moment);
        }
        self.come_to_rest();
        teller.end(self);
    }

    /// Returns all that `tell` tells.
    pub fn story(&mut self) -> Vec<SessionEvent> {
        let mut events = Vec::new();
        self.tell(|event, _| events.push(event.clone()));
        events
    }
}

// The keyboard of a phone has a key that submits, which is told as Enter with a command.
fn pressed(key: Key, modifiers: Modifiers) -> String {
    let name = match key {
        Key::Enter if modifiers.command => return "submits what is written".into(),
        Key::Character(letter) => letter.to_uppercase().to_string(),
        other => format!("{other:?}"),
    };
    let held = [
        (modifiers.command, "Command "),
        (modifiers.alt, "Alt "),
        (modifiers.shift, "Shift "),
    ];
    let held = held.into_iter().filter(|(is_held, _)| *is_held);
    let held: String = held.map(|(_, name)| name).collect();
    format!("presses {held}{name}")
}

fn clock_at(unix_millis: i64) -> String {
    let shown = Moment::from_unix_millis(unix_millis);
    format!("{} {}", shown.date(), shown.time())
}

fn since_begin(at: At) -> Duration {
    Duration::from_nanos(at)
}

impl<F: FnMut(&SessionEvent, &mut Replay)> Teller<F> {
    // What an event changed is known as the next one begins.
    fn end(&mut self, replay: &mut Replay) {
        let Some((mut event, before)) = self.open.take() else {
            return;
        };
        let now = replay.read();
        let others = |texts: &[String], than: &[String]| -> Vec<String> {
            let new = texts.iter().filter(|text| !than.contains(text));
            new.map(|text| shortened(text)).collect()
        };
        event.came = others(&now, &before);
        event.went = others(&before, &now);
        (self.on_event)(&event, replay);
    }

    fn begin(&mut self, replay: &mut Replay, at: At, what: String) {
        self.end(replay);
        let event = SessionEvent {
            at: since_begin(at),
            what,
            came: Vec::new(),
            went: Vec::new(),
        };
        self.open = Some((event, replay.read()));
    }

    fn watch(&mut self, replay: &mut Replay, moment: &TapedCall, work: impl FnOnce(&mut Replay)) {
        let Err(panic) = catch_unwind(AssertUnwindSafe(|| work(replay))) else {
            return;
        };
        let is_known = if moment.told.panic.is_some() {
            "panics, as it did in the session"
        } else {
            "panics, and did not in the session"
        };
        self.begin(replay, moment.at, is_known.into());
        self.end(replay);
        resume_unwind(panic)
    }

    fn tells(&self, what: &str) -> bool {
        self.open
            .as_ref()
            .is_some_and(|(event, _)| event.what == what)
    }

    fn rename(&mut self, what: String) {
        if let Some((event, _)) = &mut self.open {
            event.what = what;
        }
    }

    fn hear_before(&mut self, replay: &mut Replay, moment: &TapedCall) {
        let at = moment.at;
        for (door, name) in &moment.told.doors {
            let asked = Asked {
                name: name.clone(),
                at,
                status: None,
                bytes: 0,
            };
            self.asked.insert(*door, asked);
        }
        for arrival in &moment.arrivals {
            if let Some(answer) = self.answer_in(arrival, at) {
                self.goes = None;
                self.begin(replay, at, answer);
            }
        }
        if let Some(view) = moment.view {
            self.look_at(replay, at, &view);
        }
        if let Some(millis) = moment.told.unix_millis.filter(|_| self.is_open) {
            let set = format!("the clock of the phone is at {} now", clock_at(millis));
            self.begin(replay, at, set);
        }
        match &moment.call {
            Call::Restore(saved) => self.is_restored = !saved.is_empty(),
            Call::Link(link) => self.begin(replay, at, format!("a link opens it: {link}")),
            Call::Start => {
                self.is_open = true;
                let opens = self.how_it_opens(replay.taped());
                self.begin(replay, at, opens);
            }
            Call::Input(input) if self.is_open && !moment.is_of_tool => {
                self.hear_input(replay, moment, input);
            }
            Call::Act(id, action) => {
                let does = match action {
                    AccessAction::Activate => "presses",
                    AccessAction::SetText(_) => "writes in",
                    AccessAction::Reveal | AccessAction::SetFocusRing { .. } => return,
                    _ => "moves",
                };
                let was = moment.touched.as_ref();
                let id = was.and_then(|was| touches::find_id_again(was, *id));
                let on = id.and_then(touches::with_id).or_else(|| was.cloned());
                let on = on.map_or_else(|| "something".into(), |on| on.to_string());
                self.begin(replay, at, format!("a screen reader {does} {on}"));
            }
            _ => {}
        }
    }

    fn how_it_opens(&self, taped: &Taped) -> String {
        let phone = match taped.system.as_str() {
            "ios" => " on iOS",
            "android" => " on Android",
            _ => "",
        };
        let mut opens = format!("the app opens{phone}");
        if let Some(view) = self.view {
            let _ = write!(opens, ", {:.0} × {:.0}", view.width, view.height);
            if view.text_scale.to_bits() != 1.0_f32.to_bits() {
                let _ = write!(opens, ", with letters {} times as large", view.text_scale);
            }
            if view.appearance == Appearance::Dark {
                opens += ", dark";
            }
        }
        if let Some(millis) = taped.before.unix_millis {
            let _ = write!(opens, ", at {}", clock_at(millis));
        }
        if self.is_restored {
            opens += ", with what it had saved";
        }
        opens
    }

    fn look_at(&mut self, replay: &mut Replay, at: At, view: &View) {
        let Some(before) = self.view.replace(*view).filter(|_| self.is_open) else {
            return;
        };
        let [is, was] = [view, &before].map(|view| view.safe_area.bottom);
        let news = if (view.width, view.height) != (before.width, before.height) {
            format!("the window is {:.0} × {:.0} now", view.width, view.height)
        } else if view.appearance != before.appearance {
            let is_dark = view.appearance == Appearance::Dark;
            format!("the phone turns {}", if is_dark { "dark" } else { "light" })
        } else if view.text_scale.to_bits() != before.text_scale.to_bits() {
            format!("letters are {} times as large now", view.text_scale)
        } else if is >= KEYBOARD && was < KEYBOARD {
            "the keyboard opens".into()
        } else if is < KEYBOARD && was >= KEYBOARD {
            "the keyboard closes".into()
        } else {
            return;
        };
        self.begin(replay, at, news);
    }

    fn answer_in(&mut self, arrival: &Arrival, at: At) -> Option<String> {
        let asked = self.asked.get_mut(&arrival.door()?)?;
        let served = match arrival {
            Arrival::Served(_, served) => served,
            Arrival::Told(..) => {
                let name = &asked.name;
                let is_first = asked.status.replace(0).is_none();
                return is_first.then(|| format!("the phone answers to `{name}`"));
            }
            Arrival::Made(_) | Arrival::Image(_) => return None,
        };
        let took = since_begin(at.saturating_sub(asked.at)).as_secs_f64();
        let name = &asked.name;
        match served {
            Served::Head(head) => {
                asked.status = Some(head.status);
                None
            }
            Served::Data(data) => {
                asked.bytes += data.len();
                None
            }
            Served::Open => Some(format!("{name} is open after {took:.2} s")),
            Served::Message(_) => Some(format!("{name} sends a message")),
            Served::Sent(..) => None,
            Served::End(Ok(())) => {
                let status = asked
                    .status
                    .map_or_else(|| "an end".into(), |it| it.to_string());
                let bytes = asked.bytes;
                Some(format!(
                    "{name} answers {status} after {took:.2} s, {bytes} bytes"
                ))
            }
            Served::End(Err(error)) => Some(format!("{name} fails after {took:.2} s: {error}")),
        }
    }

    fn hear_input(&mut self, replay: &mut Replay, moment: &TapedCall, input: &Input) {
        let at = moment.at;
        let is_going_on = matches!(
            (&self.goes, input),
            (
                Some(Goes::Typing(_)),
                Input::Text(_) | Input::Compose(_) | Input::Edit(_)
            ) | (Some(Goes::Scrolling(_)), Input::Scroll { .. })
                | (
                    Some(Goes::Spreading(_)),
                    Input::Pinch { .. } | Input::PinchEnd
                )
                | (_, Input::Woken | Input::Resize | Input::MenuClosed)
        );
        if !is_going_on {
            self.goes = None;
        }
        let what = match input {
            Input::Down { x, y, pointer } => {
                let there = replay.find_again(moment.touched.as_ref(), [*x, *y]);
                let here = there.and_then(|at| touches::touched(replay.scene(), at));
                let on = here.or_else(|| moment.touched.clone());
                let on = on.map_or_else(|| "nothing".into(), |on| on.to_string());
                self.fingers.push(Finger {
                    pointer: *pointer,
                    began: since_begin(at),
                    from: [*x, *y],
                    to: [*x, *y],
                    on: on.clone(),
                });
                format!("touches {on}")
            }
            Input::Move { x, y, pointer } => {
                self.move_finger(*pointer, [*x, *y]);
                return;
            }
            Input::Up { x, y, pointer } => {
                self.move_finger(*pointer, [*x, *y]);
                return self.lift_finger(*pointer, since_begin(at));
            }
            Input::Text(text) | Input::Compose(text) => {
                return self.hear_letters(replay, at, |typed| typed.push_str(text));
            }
            Input::Edit(state) => return self.hear_edit(replay, at, state),
            Input::Fill { text, .. } => format!("has the phone fill in {:?}", shortened(text)),
            Input::Scroll { dx, dy, .. } => return self.hear_scroll(replay, at, [*dx, *dy]),
            Input::Pinch { scale, .. } => return self.hear_pinch(replay, at, *scale),
            Input::Key { key, modifiers } => pressed(*key, *modifiers),
            Input::Back if self.tells(GOES_BACK) => return,
            Input::Back | Input::BackPreview(BackPreview::Began(_)) => GOES_BACK.into(),
            Input::StatusBar => "taps the bar of the clock".into(),
            Input::AppState(AppState::Hidden) => {
                self.is_away = true;
                "leaves the app".into()
            }
            Input::AppState(AppState::Active) if self.is_away => {
                self.is_away = false;
                "comes back to the app".into()
            }
            Input::LowMemory => "the phone is low on memory".into(),
            _ => return,
        };
        self.begin(replay, at, what);
    }

    fn move_finger(&mut self, pointer: Pointer, to: [f32; 2]) {
        let mut fingers = self.fingers.iter_mut();
        if let Some(finger) = fingers.find(|finger| finger.pointer == pointer) {
            finger.to = to;
        }
    }

    fn lift_finger(&mut self, pointer: Pointer, at: Duration) {
        let place = self
            .fingers
            .iter()
            .position(|finger| finger.pointer == pointer);
        let Some(Finger {
            began,
            from,
            to,
            on,
            ..
        }) = place.map(|at| self.fingers.remove(at))
        else {
            return;
        };
        let (took, [x, y]) = (at.saturating_sub(began), from);
        let [by_x, by_y] = [to[0] - x, to[1] - y];
        let seconds = took.as_secs_f64();
        let is_own = |event: &SessionEvent| event.at == began;
        if !self.open.as_ref().is_some_and(|(event, _)| is_own(event)) {
            return;
        }
        self.rename(if by_x.hypot(by_y) > STAYS_WITHIN {
            format!("drags {on} by {by_x:.0}, {by_y:.0} in {seconds:.2} s")
        } else if took >= LONG {
            format!("holds {on} for {seconds:.2} s")
        } else {
            format!("taps {on} at {x:.0}, {y:.0}")
        });
    }

    fn hear_letters(&mut self, replay: &mut Replay, at: At, write: impl FnOnce(&mut String)) {
        if !matches!(self.goes, Some(Goes::Typing(_))) {
            self.begin(replay, at, String::new());
            self.goes = Some(Goes::Typing(String::new()));
        }
        if let Some(Goes::Typing(typed)) = &mut self.goes {
            write(typed);
            let what = format!("types {:?}", shortened(typed));
            self.rename(what);
        }
    }

    fn hear_edit(&mut self, replay: &mut Replay, at: At, state: &EditState) {
        if !matches!(self.goes, Some(Goes::Typing(_))) {
            self.begin(replay, at, String::new());
        }
        self.goes = Some(Goes::Typing(String::new()));
        self.rename(format!(
            "writes, and the field has {:?}",
            shortened(&state.text)
        ));
    }

    fn hear_scroll(&mut self, replay: &mut Replay, at: At, by: [f32; 2]) {
        let before = if let Some(Goes::Scrolling(before)) = &self.goes {
            *before
        } else {
            self.begin(replay, at, String::new());
            [0.0; 2]
        };
        let [x, y] = [before[0] + by[0], before[1] + by[1]];
        self.goes = Some(Goes::Scrolling([x, y]));
        self.rename(format!("scrolls by {x:.0}, {y:.0}"));
    }

    fn hear_pinch(&mut self, replay: &mut Replay, at: At, scale: f32) {
        let before = if let Some(Goes::Spreading(before)) = &self.goes {
            *before
        } else {
            self.begin(replay, at, String::new());
            1.0
        };
        let all = before * scale;
        self.goes = Some(Goes::Spreading(all));
        self.rename(format!("spreads two fingers, {all:.2} times as large"));
    }

    fn hear_after(&mut self, replay: &mut Replay, moment: &TapedCall) {
        for lost in replay.take_lost() {
            self.begin(replay, moment.at, lost.why);
        }
        for what in &moment.told.left_out {
            self.begin(
                replay,
                moment.at,
                format!("the session does not have {what}"),
            );
        }
        if let Some(panic) = &moment.told.panic {
            let told = format!("panicked in the session, and does not now: {panic}");
            self.begin(replay, moment.at, told);
        }
    }
}
