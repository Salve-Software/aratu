//! What a shell calls an app for, and how that is written on a tape.

use std::time::Duration;

use aratu_shell::{
    AccessAction, AppState, Appearance, BackEdge, BackPreview, EditState, Input, Insets, Key,
    Modifiers, Pointer, Preferences, View,
};

use super::bytes::{Reader, Writer};
use crate::Rgba;

pub(crate) type At = u64;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Call {
    Restore(Vec<u8>),
    Prefer(Preferences),
    Link(String),
    Start,
    Input(Input),
    Traced(Pointer, Vec<([f32; 2], At)>),
    Act(u64, AccessAction),
    Read,
    Frame(Duration),
}

const KEYS: [Key; 11] = [
    Key::Backspace,
    Key::Delete,
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::Home,
    Key::End,
    Key::Enter,
    Key::Escape,
    Key::Tab,
];
const LIVES: [AppState; 3] = [AppState::Active, AppState::Inactive, AppState::Hidden];

impl Writer {
    fn place_of<T: PartialEq>(&mut self, one: &T, all: &[T]) {
        let place = all.iter().position(|other| other == one);
        self.byte(place.map_or(u8::MAX, |place| place as u8));
    }

    fn pointer(&mut self, pointer: Pointer) {
        self.number(match pointer {
            Pointer::Mouse => 0,
            Pointer::Touch(number) => u64::from(number) + 1,
        });
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let Modifiers {
            shift,
            alt,
            command,
        } = modifiers;
        self.flags([shift, alt, command]);
        self.place_of(&key, &KEYS);
        if let Key::Character(letter) = key {
            self.number(u64::from(u32::from(letter)));
        }
    }

    fn edit(&mut self, state: &EditState) {
        self.text(&state.text);
        self.number(state.anchor as u64);
        self.number(state.cursor as u64);
        self.maybe(state.composing.as_ref(), |out, range| {
            out.number(range.start as u64);
            out.number(range.end as u64);
        });
    }

    fn input(&mut self, input: &Input) {
        match input {
            Input::Down { x, y, pointer } => {
                self.byte(0);
                self.pointer(*pointer);
                self.floats(&[*x, *y]);
            }
            Input::Move { x, y, pointer } => {
                self.byte(1);
                self.pointer(*pointer);
                self.floats(&[*x, *y]);
            }
            Input::Up { x, y, pointer } => {
                self.byte(2);
                self.pointer(*pointer);
                self.floats(&[*x, *y]);
            }
            Input::Cancel => self.byte(3),
            Input::StatusBar => self.byte(4),
            Input::Back => self.byte(5),
            Input::BackPreview(BackPreview::Began(edge)) => {
                self.byte(6);
                self.maybe(*edge, |out, edge| {
                    out.byte(u8::from(edge == BackEdge::Right));
                });
            }
            Input::BackPreview(BackPreview::Moved { progress, by }) => {
                self.byte(7);
                self.floats(&[*progress, *by]);
            }
            Input::BackPreview(BackPreview::Cancelled) => self.byte(8),
            Input::Scroll { x, y, dx, dy } => {
                self.byte(9);
                self.floats(&[*x, *y, *dx, *dy]);
            }
            Input::Pinch { x, y, scale, turn } => {
                self.byte(10);
                self.floats(&[*x, *y, *scale, *turn]);
            }
            Input::PinchEnd => self.byte(11),
            Input::AppState(state) => {
                self.byte(12);
                self.place_of(state, &LIVES);
            }
            Input::LowMemory => self.byte(13),
            Input::Resize => self.byte(14),
            Input::Key { key, modifiers } => {
                self.byte(15);
                self.key(*key, *modifiers);
            }
            Input::Text(text) => {
                self.byte(16);
                self.text(text);
            }
            Input::Compose(text) => {
                self.byte(17);
                self.text(text);
            }
            Input::Edit(state) => {
                self.byte(18);
                self.edit(state);
            }
            Input::FocusLost => self.byte(19),
            Input::MenuClosed => self.byte(20),
            Input::Woken => self.byte(21),
            Input::Fill { field, text } => {
                self.byte(22);
                self.number((*field).into());
                self.text(text);
            }
            Input::FocusField(field) => {
                self.byte(23);
                self.number((*field).into());
            }
            Input::NativeField { view, frame } => {
                self.byte(24);
                self.number((*view).into());
                self.floats(frame);
            }
        }
    }

    fn action(&mut self, action: &AccessAction) {
        match action {
            AccessAction::Activate => self.byte(0),
            AccessAction::ScrollBackward => self.byte(1),
            AccessAction::ScrollForward => self.byte(2),
            AccessAction::ScrollTo(to) => {
                self.byte(3);
                self.double(*to);
            }
            AccessAction::Reveal => self.byte(4),
            AccessAction::Adjust(up) => {
                self.byte(5);
                self.flags([*up]);
            }
            AccessAction::Perform(number) => {
                self.byte(6);
                self.number(*number as u64);
            }
            AccessAction::SetText(text) => {
                self.byte(7);
                self.text(text);
            }
            AccessAction::SetFocusRing { color, width } => {
                self.byte(8);
                self.bytes.extend(color.0);
                self.float(*width);
            }
        }
    }

    pub(super) fn call(&mut self, call: &Call) {
        match call {
            Call::Restore(saved) => {
                self.byte(0);
                self.part(saved);
            }
            Call::Prefer(now) => {
                self.byte(1);
                self.flags([
                    now.reduced_motion,
                    now.more_contrast,
                    now.reduced_transparency,
                ]);
                self.signed(now.added_weight.into());
            }
            Call::Link(link) => {
                self.byte(2);
                self.text(link);
            }
            Call::Start => self.byte(3),
            Call::Input(input) => {
                self.byte(4);
                self.input(input);
            }
            Call::Traced(pointer, points) => {
                self.byte(5);
                self.pointer(*pointer);
                self.number(points.len() as u64);
                for (at, time) in points {
                    self.floats(at);
                    self.number(*time);
                }
            }
            Call::Act(id, action) => {
                self.byte(6);
                self.number(*id);
                self.action(action);
            }
            Call::Read => self.byte(7),
            Call::Frame(delta) => {
                self.byte(8);
                self.number(delta.as_nanos() as u64);
            }
        }
    }

    pub(super) fn view(&mut self, view: &View) {
        let Insets {
            top,
            right,
            bottom,
            left,
        } = view.safe_area;
        self.floats(&[view.width, view.height, view.scale]);
        self.floats(&[top, right, bottom, left, view.bottom_bar, view.text_scale]);
        self.floats(&view.drawn_ahead);
        self.flags([view.appearance == Appearance::Dark]);
    }
}

impl Reader<'_> {
    fn one_of<T: Copy>(&mut self, all: &[T]) -> Option<T> {
        all.get(usize::from(self.byte()?)).copied()
    }

    fn pointer(&mut self) -> Option<Pointer> {
        Some(match self.number()? {
            0 => Pointer::Mouse,
            number => Pointer::Touch(u32::try_from(number - 1).ok()?),
        })
    }

    fn key(&mut self) -> Option<Input> {
        let [shift, alt, command] = self.flags()?;
        let key = match self.byte()? {
            u8::MAX => Key::Character(char::from_u32(u32::try_from(self.number()?).ok()?)?),
            place => *KEYS.get(usize::from(place))?,
        };
        let modifiers = Modifiers {
            shift,
            alt,
            command,
        };
        Some(Input::Key { key, modifiers })
    }

    fn edit(&mut self) -> Option<EditState> {
        Some(EditState {
            text: self.text()?,
            anchor: self.size()?,
            cursor: self.size()?,
            composing: self.maybe(|read| Some(read.size()?..read.size()?))?,
        })
    }

    fn input(&mut self) -> Option<Input> {
        let kind = self.byte()?;
        Some(match kind {
            0..=2 => {
                let (pointer, [x, y]) = (self.pointer()?, self.floats()?);
                match kind {
                    0 => Input::Down { x, y, pointer },
                    1 => Input::Move { x, y, pointer },
                    _ => Input::Up { x, y, pointer },
                }
            }
            3 => Input::Cancel,
            4 => Input::StatusBar,
            5 => Input::Back,
            6 => {
                let edge = self.maybe(|read| read.one_of(&[BackEdge::Left, BackEdge::Right]))?;
                Input::BackPreview(BackPreview::Began(edge))
            }
            7 => {
                let [progress, by] = self.floats()?;
                Input::BackPreview(BackPreview::Moved { progress, by })
            }
            8 => Input::BackPreview(BackPreview::Cancelled),
            9 => {
                let [x, y, dx, dy] = self.floats()?;
                Input::Scroll { x, y, dx, dy }
            }
            10 => {
                let [x, y, scale, turn] = self.floats()?;
                Input::Pinch { x, y, scale, turn }
            }
            11 => Input::PinchEnd,
            12 => Input::AppState(self.one_of(&LIVES)?),
            13 => Input::LowMemory,
            14 => Input::Resize,
            15 => self.key()?,
            16 => Input::Text(self.text()?),
            17 => Input::Compose(self.text()?),
            18 => Input::Edit(self.edit()?),
            19 => Input::FocusLost,
            20 => Input::MenuClosed,
            21 => Input::Woken,
            22 => Input::Fill {
                field: u32::try_from(self.number()?).ok()?,
                text: self.text()?,
            },
            23 => Input::FocusField(u32::try_from(self.number()?).ok()?),
            24 => Input::NativeField {
                view: u32::try_from(self.number()?).ok()?,
                frame: self.floats()?,
            },
            _ => return None,
        })
    }

    fn action(&mut self) -> Option<AccessAction> {
        Some(match self.byte()? {
            0 => AccessAction::Activate,
            1 => AccessAction::ScrollBackward,
            2 => AccessAction::ScrollForward,
            3 => AccessAction::ScrollTo(self.double()?),
            4 => AccessAction::Reveal,
            5 => AccessAction::Adjust(self.flags().map(|[up]| up)?),
            6 => AccessAction::Perform(self.size()?),
            7 => AccessAction::SetText(self.text()?),
            8 => AccessAction::SetFocusRing {
                color: Rgba([self.byte()?, self.byte()?, self.byte()?, self.byte()?]),
                width: self.float()?,
            },
            _ => return None,
        })
    }

    pub(super) fn call(&mut self) -> Option<Call> {
        Some(match self.byte()? {
            0 => Call::Restore(self.part()?.to_vec()),
            1 => {
                let [reduced_motion, more_contrast, reduced_transparency] = self.flags()?;
                Call::Prefer(Preferences {
                    reduced_motion,
                    more_contrast,
                    reduced_transparency,
                    added_weight: i16::try_from(self.signed()?).ok()?,
                })
            }
            2 => Call::Link(self.text()?),
            3 => Call::Start,
            4 => Call::Input(self.input()?),
            5 => {
                let (pointer, count) = (self.pointer()?, self.size()?);
                let points = (0..count).map(|_| Some((self.floats()?, self.number()?)));
                Call::Traced(pointer, points.collect::<Option<_>>()?)
            }
            6 => Call::Act(self.number()?, self.action()?),
            7 => Call::Read,
            8 => Call::Frame(Duration::from_nanos(self.number()?)),
            _ => return None,
        })
    }

    pub(super) fn view(&mut self) -> Option<View> {
        let [width, height, scale] = self.floats()?;
        let [top, right, bottom, left, bottom_bar, text_scale] = self.floats()?;
        let drawn_ahead = self.floats()?;
        let [is_dark] = self.flags()?;
        Some(View {
            width,
            height,
            scale,
            safe_area: Insets {
                top,
                right,
                bottom,
                left,
            },
            bottom_bar,
            appearance: if is_dark {
                Appearance::Dark
            } else {
                Appearance::Light
            },
            text_scale,
            drawn_ahead,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_input() -> Vec<Input> {
        let [x, y, dx, dy, scale, turn] = [1.5, -2.0, 0.25, 90.0, 1.1, 0.5];
        let state = EditState {
            text: "maré 🦀".into(),
            anchor: 1,
            cursor: 5,
            composing: Some(1..5),
        };
        let modifiers = Modifiers {
            shift: true,
            alt: false,
            command: true,
        };
        let began = |edge| Input::BackPreview(BackPreview::Began(edge));
        let mut all = vec![
            Input::Cancel,
            Input::StatusBar,
            Input::Back,
            began(None),
            began(Some(BackEdge::Left)),
            began(Some(BackEdge::Right)),
            Input::BackPreview(BackPreview::Moved {
                progress: 0.5,
                by: 3.0,
            }),
            Input::BackPreview(BackPreview::Cancelled),
            Input::Scroll { x, y, dx, dy },
            Input::Pinch { x, y, scale, turn },
            Input::PinchEnd,
            Input::LowMemory,
            Input::Resize,
            Input::Text("a".into()),
            Input::Compose("漢".into()),
            Input::Edit(state),
            Input::Edit(EditState::default()),
            Input::FocusLost,
            Input::MenuClosed,
            Input::Woken,
            Input::FocusField(7),
            Input::NativeField {
                view: 2,
                frame: [x, y, dx, dy],
            },
            Input::Fill {
                field: 3,
                text: "ana".into(),
            },
        ];
        for pointer in [Pointer::Mouse, Pointer::Touch(0), Pointer::Touch(u32::MAX)] {
            all.push(Input::Down { x, y, pointer });
            all.push(Input::Move { x, y, pointer });
            all.push(Input::Up { x, y, pointer });
        }
        all.extend(LIVES.map(Input::AppState));
        let keys = KEYS.into_iter().chain([Key::Character('z')]);
        all.extend(keys.map(|key| Input::Key { key, modifiers }));
        all
    }

    fn every_call() -> Vec<Call> {
        let actions = [
            AccessAction::Activate,
            AccessAction::ScrollBackward,
            AccessAction::ScrollForward,
            AccessAction::ScrollTo(12.5),
            AccessAction::Reveal,
            AccessAction::Adjust(true),
            AccessAction::Perform(3),
            AccessAction::SetText("low".into()),
            AccessAction::SetFocusRing {
                color: Rgba([1, 2, 3, 4]),
                width: 2.0,
            },
        ];
        let mut all = vec![
            Call::Restore(vec![1, 2, 3]),
            Call::Prefer(Preferences {
                reduced_motion: true,
                added_weight: -200,
                more_contrast: false,
                reduced_transparency: true,
            }),
            Call::Link("https://a.b/c".into()),
            Call::Start,
            Call::Traced(Pointer::Touch(1), vec![([1.0, 2.0], 5), ([3.0, 4.0], 9)]),
            Call::Read,
            Call::Frame(Duration::from_micros(8_333)),
        ];
        all.extend(every_input().into_iter().map(Call::Input));
        all.extend(actions.map(|action| Call::Act(7, action)));
        all
    }

    #[test]
    fn every_call_is_read_as_it_was_written() {
        for call in every_call() {
            let mut writer = Writer::default();
            writer.call(&call);
            let mut reader = Reader::new(&writer.bytes);
            assert_eq!(reader.call().as_ref(), Some(&call));
            assert!(reader.rest.is_empty(), "{call:?}");
        }
    }

    #[test]
    fn a_damaged_call_is_none_or_another_one() {
        let mut writer = Writer::default();
        for call in every_call() {
            writer.call(&call);
        }
        aratu_damage::read_damaged(&writer.bytes, |copy| {
            let mut reader = Reader::new(copy);
            while reader.call().is_some() {}
        });
    }
}
