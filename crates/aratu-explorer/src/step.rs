//! What a person does with an app, one thing at a time, and the same as the code of a test.

use std::hash::{Hash, Hasher};

use aratu_ui::{
    Access, AppState, Error, Headless, Key, Modifiers, hide_keyboard, touched_at, window_safe_area,
    window_size,
};

use crate::conditions::Conditions;
use crate::phone::Phone;

const LONGEST_LABEL: usize = 60;
const FLING_SECONDS: f32 = 0.08;
const DRAG_SECONDS: f32 = 0.3;
const SECONDS_TO_READ: f64 = 0.2;
const COMMAND: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: true,
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Tap(Target),
    TapAt([f32; 2]),
    DoubleTap(Target),
    Hold(Target),
    Act(Target, String),
    Adjust(Target, bool),
    Rewrite(String),
    Enter,
    HideKeyboard,
    Fling([f32; 2], [f32; 2]),
    Drag([f32; 2], [f32; 2]),
    DragHeld([f32; 2], [f32; 2]),
    Pinch([f32; 2], [f32; 2]),
    Back,
    Wait(u32),
    Settle,
    Turn(Conditions),
    LeaveAndReturn,
    Relaunch,
    OpenAgain,
    Restart,
    Take(Phone),
}

#[derive(Clone, Debug, PartialEq, Hash)]
pub(crate) struct Target {
    pub(crate) label: String,
    pub(crate) nth: usize,
}

impl Target {
    pub(crate) fn of(read: &[Access], at: usize) -> Self {
        let label = read[at].label.clone();
        let before = read[..at].iter().filter(|other| other.label == label);
        let nth = before.count();
        Self { label, nth }
    }

    fn find(&self, app: &Headless) -> Option<Access> {
        let read = app.elements().into_iter();
        let mut alike = read.filter(|element| element.label == self.label);
        alike.nth(self.nth)
    }

    fn place(&self, app: &Headless) -> Option<[f32; 2]> {
        let [x, y, w, h] = self.find(app)?.frame;
        let [_, bottom] = window_size();
        let end = if app.is_keyboard_shown() {
            bottom - window_safe_area().bottom
        } else {
            bottom
        };
        let seen = h.min(end - y);
        (seen >= h / 4.0 && seen > 0.0).then_some([x + w / 2.0, y + seen / 2.0])
    }

    // What a function of `Headless` takes for this element, and for no other one before it.
    fn words(&self, app: &Headless, find: impl Fn(&str) -> Option<Access>) -> Option<String> {
        let own = self.find(app)?;
        let is_own = |words: &str| {
            let is_short =
                !words.is_empty() && words.len() <= LONGEST_LABEL && !words.contains('\n');
            is_short && find(words).is_some_and(|found| found.id == own.id)
        };
        let whole = Some(self.label.as_str()).filter(|label| is_own(label));
        let mut parts = self.label.split(", ").filter(|part| part.len() > 1);
        whole
            .or_else(|| parts.find(|part| is_own(part)))
            .map(str::to_owned)
    }
}

impl Step {
    pub(crate) fn needs_rest(&self) -> bool {
        !matches!(self, Self::Turn(_) | Self::Settle | Self::OpenAgain)
    }

    pub(crate) fn note_in(&self, hasher: &mut impl Hasher) {
        std::mem::discriminant(self).hash(hasher);
        let bits = |points: [[f32; 2]; 2]| points.map(|at| at.map(f32::to_bits));
        match self {
            Self::Tap(target) | Self::DoubleTap(target) | Self::Hold(target) => target.hash(hasher),
            Self::Act(target, action) => (target, action).hash(hasher),
            Self::Adjust(target, is_up) => (target, is_up).hash(hasher),
            Self::Rewrite(text) => text.hash(hasher),
            Self::TapAt(at) => at.map(f32::to_bits).hash(hasher),
            Self::Fling(from, to) | Self::Drag(from, to) => bits([*from, *to]).hash(hasher),
            Self::DragHeld(from, to) | Self::Pinch(from, to) => bits([*from, *to]).hash(hasher),
            Self::Wait(seconds) => seconds.hash(hasher),
            Self::Take(phone) => phone.hash(hasher),
            Self::Turn(conditions) => conditions.hash(hasher),
            _ => {}
        }
    }

    pub(crate) fn perform(
        &self,
        app: &mut Headless,
        run: &dyn Fn() -> Result<(), Error>,
    ) -> Option<()> {
        match self {
            Self::Tap(target) => {
                let [x, y] = target.place(app)?;
                touched_at(app.scene(), [x, y])?;
                app.tap_at(x, y);
            }
            Self::TapAt([x, y]) => app.tap_at(*x, *y),
            Self::DoubleTap(target) => {
                let [x, y] = target.place(app)?;
                app.tap_at(x, y);
                app.tap_at(x, y);
            }
            Self::Hold(target) => {
                let [x, y] = target.place(app)?;
                app.drag_held([x, y], [x, y], 0.0);
            }
            Self::Act(target, action) => {
                let words = target.words(app, |words| app.find_with_action(words, action))?;
                app.act(&words, action);
            }
            Self::Adjust(target, is_up) => {
                let words = target.words(app, |words| app.find_adjustable(words))?;
                let is_disabled = app.find_adjustable(&words)?.state.disabled;
                (!is_disabled).then_some(())?;
                if *is_up {
                    app.increase(&words);
                } else {
                    app.decrease(&words);
                }
            }
            Self::Rewrite(text) => {
                app.is_keyboard_shown().then_some(())?;
                app.press_key(Key::Character('a'), COMMAND);
                app.type_text(text);
            }
            Self::Enter => {
                app.is_keyboard_shown().then_some(())?;
                app.press_key(Key::Enter, Modifiers::default());
            }
            Self::HideKeyboard => {
                app.is_keyboard_shown().then_some(())?;
                hide_keyboard();
            }
            Self::Fling(from, to) => app.drag(*from, *to, FLING_SECONDS),
            Self::Drag(from, to) => {
                app.press(*from);
                app.move_finger(*to, DRAG_SECONDS);
                app.advance(SECONDS_TO_READ);
                app.lift();
            }
            Self::DragHeld(from, to) => app.drag_held(*from, *to, DRAG_SECONDS),
            Self::Pinch(about, apart) => app.pinch(*about, *apart, 0.0, DRAG_SECONDS),
            Self::Back => app.go_back().then_some(())?,
            Self::Wait(seconds) => app.advance(f64::from(*seconds)),
            Self::Settle => app.settle(),
            Self::Turn(conditions) => {
                conditions.begin();
                conditions.go_on();
            }
            Self::LeaveAndReturn => {
                for state in [AppState::Inactive, AppState::Hidden, AppState::Active] {
                    app.set_app_state(state);
                    app.advance(SECONDS_TO_READ);
                }
            }
            Self::Relaunch | Self::OpenAgain => app.relaunch(run),
            Self::Restart => app.restart(run),
            Self::Take(phone) => phone.give_to(app),
        }
        Some(())
    }

    // As lines of a test. `run` is what the test of the explorer was given. With no app at hand, each
    // element is told by its label.
    pub(crate) fn code(&self, app: Option<&Headless>, run: &str) -> String {
        let place = |target: &Target| app.and_then(|app| target.place(app)).unwrap_or_default();
        let words_for = |target: &Target, find: &dyn Fn(&Headless, &str) -> Option<Access>| {
            app.map_or_else(
                || Some(target.label.clone()),
                |app| target.words(app, |words| find(app, words)),
            )
        };
        let by_words = |target: &Target, method: &str, others: &dyn Fn([f32; 2]) -> String| {
            let words = words_for(target, &Headless::find);
            words.map_or_else(
                || others(place(target)),
                |words| format!("app.{method}({words:?});"),
            )
        };
        let tap_at = |[x, y]: [f32; 2]| format!("app.tap_at({x:?}, {y:?});");
        let named = |target: &Target, code: String| format!("{code} // {:?}", target.label);
        match self {
            Self::Tap(target) => by_words(target, "tap", &|at| named(target, tap_at(at))),
            Self::TapAt(at) => tap_at(*at),
            Self::DoubleTap(target) => {
                let tap = by_words(target, "tap", &tap_at);
                format!("{tap}\n{tap}")
            }
            Self::Hold(target) => by_words(target, "hold", &|at| {
                named(target, format!("app.drag_held({at:?}, {at:?}, 0.0);"))
            }),
            Self::Act(target, action) => {
                let find = |app: &Headless, words: &str| app.find_with_action(words, action);
                let words = words_for(target, &find).unwrap_or_default();
                format!("app.act({words:?}, {action:?});")
            }
            Self::Adjust(target, is_up) => {
                let method = if *is_up { "increase" } else { "decrease" };
                let words = words_for(target, &Headless::find_adjustable).unwrap_or_default();
                format!("app.{method}({words:?});")
            }
            Self::Rewrite(text) => format!(
                "app.press_key(Key::Character('a'), Modifiers {{ command: true, \
                 ..Modifiers::default() }});\napp.type_text({text:?});"
            ),
            Self::Enter => "app.press_key(Key::Enter, Modifiers::default());".into(),
            Self::HideKeyboard => "hide_keyboard();".into(),
            Self::Fling(from, to) => format!("app.drag({from:?}, {to:?}, {FLING_SECONDS:?});"),
            Self::Drag(from, to) => format!(
                "app.press({from:?});\napp.move_finger({to:?}, {DRAG_SECONDS:?});\n\
                 app.advance({SECONDS_TO_READ:?});\napp.lift();"
            ),
            Self::DragHeld(from, to) => {
                format!("app.drag_held({from:?}, {to:?}, {DRAG_SECONDS:?});")
            }
            Self::Pinch(about, apart) => {
                format!("app.pinch({about:?}, {apart:?}, 0.0, {DRAG_SECONDS:?});")
            }
            Self::Back => "app.go_back();".into(),
            Self::Wait(seconds) => format!("app.advance({seconds}.0);"),
            Self::Settle => "app.settle();".into(),
            Self::Turn(conditions) => {
                let lines = [conditions.code_to_begin(), conditions.code_to_go_on()];
                lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
            }
            Self::LeaveAndReturn => format!(
                "for state in [AppState::Inactive, AppState::Hidden, AppState::Active] {{\n    \
                 app.set_app_state(state);\n    app.advance({SECONDS_TO_READ:?});\n}}"
            ),
            Self::Relaunch | Self::OpenAgain => format!("app.relaunch({run});"),
            Self::Restart => format!("app.restart({run});"),
            Self::Take(phone) => {
                format!("aratu::explorer::Phone::{phone:?}.give_to(&mut app);")
            }
        }
    }
}
