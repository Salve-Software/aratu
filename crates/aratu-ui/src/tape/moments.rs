//! A tape as a list of calls, each with what arrived before it and what the system answered in it.

use std::env::consts::OS;
use std::path::PathBuf;

use aratu_shell::View;
use aratu_text::interface_files;
use rustc_hash::FxHashMap;
use serde_json::{Value, json};

use super::arrivals::Arrival;
use super::bytes::{Reader, Writer};
use super::calls::{At, Call};
use super::findings::{Answer, Finding};
use crate::Rect;
use crate::host::inspector::touches::Touched;

const FORMAT: u64 = 2;
const FORMAT_NAME: &str = "aratu_session";

#[derive(Clone, Debug)]
pub(crate) struct TapedCall {
    pub(crate) at: At,
    pub(crate) view: Option<View>,
    pub(crate) input: Option<At>,
    pub(crate) seen: Option<At>,
    pub(crate) arrivals: Vec<Arrival>,
    pub(crate) call: Call,
    pub(crate) told: Told,
    pub(crate) digest: Option<u32>,
    pub(crate) touched: Option<Touched>,
    pub(crate) is_of_tool: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Told {
    pub(crate) unix_millis: Option<i64>,
    pub(crate) facts: Vec<(String, Vec<u8>)>,
    pub(crate) answers: Vec<Answer>,
    pub(crate) files: Vec<(String, Vec<u8>)>,
    pub(crate) doors: Vec<(u64, String)>,
    pub(crate) left_out: Vec<String>,
    pub(crate) panic: Option<String>,
}

const CALL: u8 = 1;
const CLOCK: u8 = 2;
const FACT: u8 = 3;
const NEW_FILE: u8 = 4;
const DOOR: u8 = 5;
const LEFT_OUT: u8 = 6;
const PANIC: u8 = 7;
const DIGEST: u8 = 8;
const NO_DIGEST: u8 = 9;
const TOOL_TOUCHED: u8 = 10;
const TOUCHED: u8 = 11;
const OLD_FILE: u8 = 12;
const ANSWER: u8 = 13;

pub(super) fn first_line(began: i64) -> Vec<u8> {
    let letters = interface_files().map(|files| files.map(|file| file.display().to_string()));
    let line = json!({ FORMAT_NAME: FORMAT, "system": OS, "began": began, "letters": letters });
    format!("{line}\n").into_bytes()
}

#[derive(Default)]
pub(super) struct Arrivals {
    count: u64,
    out: Writer,
}

impl Arrivals {
    pub(super) fn add(&mut self, arrival: &Arrival) {
        self.count += 1;
        self.out.arrival(arrival);
    }
}

#[derive(Default)]
pub(super) struct Teller {
    pub(super) out: Writer,
    last: At,
    view: Option<View>,
    facts: FxHashMap<String, Vec<u8>>,
    names: FxHashMap<String, u64>,
    digest: Option<u32>,
}

impl Teller {
    pub(super) fn call(
        &mut self,
        at: At,
        (view, input, seen): (Option<View>, Option<At>, Option<At>),
        arrivals: Arrivals,
        call: &Call,
    ) {
        let view = view.filter(|view| self.view != Some(*view));
        self.view = view.or(self.view);
        let out = &mut self.out;
        out.byte(CALL);
        out.number(at - std::mem::replace(&mut self.last, at));
        let away = |time: At| time.cast_signed().wrapping_sub(at.cast_signed());
        out.maybe(view, |out, view| out.view(&view));
        out.maybe(input, |out, input| out.signed(away(input)));
        out.maybe(seen, |out, seen| out.signed(away(seen)));
        out.number(arrivals.count);
        out.bytes.extend(arrivals.out.bytes);
        out.call(call);
    }

    pub(super) fn clock(&mut self, unix_millis: i64) {
        self.out.byte(CLOCK);
        self.out.signed(unix_millis);
    }

    pub(super) fn fact(&mut self, question: String, answer: Vec<u8>) {
        if self.facts.get(&question) != Some(&answer) {
            self.out.byte(FACT);
            self.out.text(&question);
            self.out.part(&answer);
            self.facts.insert(question, answer);
        }
    }

    pub(super) fn finding(&mut self, finding: Finding) {
        let (kind, name, content) = match finding {
            Finding::OldFile(name, content) => (OLD_FILE, name, content),
            Finding::NewFile(name, content) => (NEW_FILE, name, content),
            Finding::Answer(answer) => {
                self.out.byte(ANSWER);
                self.out.number(answer.work);
                self.out.text(&answer.question);
                return self.out.part(&answer.json);
            }
            Finding::LeftOut(what) => {
                self.out.byte(LEFT_OUT);
                return self.out.text(&what);
            }
        };
        self.out.byte(kind);
        self.out.text(&name);
        self.out.part(&content);
    }

    pub(super) fn door(&mut self, number: u64, name: &str) {
        self.out.byte(DOOR);
        self.out.number(number);
        let known = self.names.get(name).copied();
        self.out.number(known.unwrap_or_default());
        if known.is_none() {
            self.out.text(name);
            let count = self.names.len() as u64;
            self.names.insert(name.to_owned(), count + 1);
        }
    }

    pub(super) fn panic(&mut self, told: &str) {
        self.out.byte(PANIC);
        self.out.text(told);
    }

    pub(super) fn tool_touched(&mut self) {
        self.out.byte(TOOL_TOUCHED);
    }

    pub(super) fn touched(&mut self, touched: &Touched) {
        let Touched {
            kind,
            name,
            around,
            place,
            frame,
        } = touched;
        self.out.byte(TOUCHED);
        for text in [kind, name, around, place] {
            self.out.text(text);
        }
        self.out.floats(&[frame.x, frame.y, frame.w, frame.h]);
    }

    pub(super) fn digest(&mut self, digest: Option<u32>) {
        if std::mem::replace(&mut self.digest, digest) == digest {
            return;
        }
        match digest {
            Some(digest) => {
                self.out.byte(DIGEST);
                self.out.bytes.extend(digest.to_le_bytes());
            }
            None => self.out.byte(NO_DIGEST),
        }
    }

    pub(super) fn go_on_with(&mut self, before: Self) {
        for (question, answer) in before.facts {
            self.fact(question, answer);
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Taped {
    pub(crate) system: String,
    pub(crate) letters: Option<[PathBuf; 2]>,
    pub(crate) before: Told,
    pub(crate) moments: Vec<TapedCall>,
}

impl Reader<'_> {
    fn touched(&mut self) -> Option<Touched> {
        let [kind, name, around, place] = [(); 4].map(|()| self.text());
        let [x, y, w, h] = self.floats()?;
        Some(Touched {
            kind: kind?,
            name: name?,
            around: around?,
            place: place?,
            frame: Rect::new(x, y, w, h),
        })
    }
}

struct Listener<'a> {
    reader: Reader<'a>,
    last: At,
    names: Vec<String>,
    taped: Taped,
}

impl Listener<'_> {
    fn call(&mut self) -> Option<()> {
        let reader = &mut self.reader;
        let at = self.last.checked_add(reader.number()?)?;
        self.last = at;
        let near = |away: i64| at.checked_add_signed(away);
        let view = reader.maybe(Reader::view)?;
        let input = reader.maybe(|reader| near(reader.signed()?))?;
        let seen = reader.maybe(|reader| near(reader.signed()?))?;
        let count = reader.size()?;
        let arrivals = (0..count).map(|_| reader.arrival());
        let arrivals = arrivals.collect::<Option<Vec<_>>>()?;
        let digest = self.taped.moments.last().and_then(|last| last.digest);
        self.taped.moments.push(TapedCall {
            at,
            view,
            input,
            seen,
            arrivals,
            call: reader.call()?,
            told: Told::default(),
            digest,
            touched: None,
            is_of_tool: false,
        });
        Some(())
    }

    fn next(&mut self) -> Option<()> {
        let kind = self.reader.byte()?;
        if kind == CALL {
            return self.call();
        }
        let reader = &mut self.reader;
        let last = self.taped.moments.last_mut();
        match kind {
            DIGEST => {
                last?.digest = Some(u32::from_le_bytes(reader.array()?));
                return Some(());
            }
            NO_DIGEST => {
                last?.digest = None;
                return Some(());
            }
            TOOL_TOUCHED => {
                last?.is_of_tool = true;
                return Some(());
            }
            TOUCHED => {
                last?.touched = Some(reader.touched()?);
                return Some(());
            }
            OLD_FILE => {
                let file = (reader.text()?, reader.part()?.to_vec());
                self.taped.before.files.push(file);
                return Some(());
            }
            ANSWER => {
                self.taped.before.answers.push(Answer {
                    work: reader.number()?,
                    question: reader.text()?,
                    json: reader.part()?.to_vec(),
                });
                return Some(());
            }
            _ => {}
        }
        let told = last.map_or(&mut self.taped.before, |last| &mut last.told);
        match kind {
            CLOCK => told.unix_millis = Some(reader.signed()?),
            FACT => (told.facts).push((reader.text()?, reader.part()?.to_vec())),
            NEW_FILE => (told.files).push((reader.text()?, reader.part()?.to_vec())),
            DOOR => {
                let (number, known) = (reader.number()?, reader.size()?);
                if known == 0 {
                    self.names.push(reader.text()?);
                }
                let at = known.checked_sub(1).unwrap_or(self.names.len() - 1);
                told.doors.push((number, self.names.get(at)?.clone()));
            }
            LEFT_OUT => told.left_out.push(reader.text()?),
            PANIC => told.panic = Some(reader.text()?),
            _ => return None,
        }
        Some(())
    }
}

pub(crate) fn read(tape: &[u8]) -> Result<Taped, String> {
    let end = tape.iter().position(|byte| *byte == b'\n');
    let (line, rest) = tape.split_at(end.map_or(tape.len(), |end| end + 1));
    let line: Value = serde_json::from_slice(line).unwrap_or_default();
    let Some(format) = line[FORMAT_NAME].as_u64() else {
        return Err("this is no session of an app made with Aratu".into());
    };
    if !(1..=FORMAT).contains(&format) {
        return Err(format!(
            "this session is of format {format}, and this version of Aratu reads format {FORMAT}"
        ));
    }
    let mut listener = Listener {
        reader: Reader::new(rest),
        last: 0,
        names: Vec::new(),
        taped: Taped {
            system: line["system"].as_str().unwrap_or_default().to_owned(),
            letters: serde_json::from_value(line["letters"].clone()).unwrap_or_default(),
            ..Taped::default()
        },
    };
    while listener.next().is_some() {}
    Ok(listener.taped)
}
