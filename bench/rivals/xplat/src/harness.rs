//! What the suite's harness says and is told: a link to start with, and JSON over HTTP.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const SPOKEN: f64 = 1.0;
const PATIENCE: Duration = Duration::from_secs(5);

/// What a link asks of the app.
#[derive(Debug, PartialEq)]
pub(crate) enum Command {
    Run { host: String, run: String },
    Show { scenario: String, size: char },
}

/// Text with every `%` and two digits in it as the byte they stand for.
fn decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((byte, after)) = rest.split_first() {
        let digits = after.get(..2).filter(|_| *byte == b'%');
        let digits = digits.and_then(|digits| std::str::from_utf8(digits).ok());
        match digits.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            Some(coded) => {
                bytes.push(coded);
                rest = &after[2..];
            }
            None => {
                bytes.push(*byte);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

impl Command {
    pub(crate) fn of(link: &str) -> Option<Self> {
        let (_, said) = link.trim().split_once("://")?;
        let (verb, query) = said.split_once('?')?;
        let value = |name: &str| {
            let pairs = query.split('&').filter_map(|pair| pair.split_once('='));
            let mut named = pairs.filter(|(known, _)| *known == name);
            named.next().map(|(_, value)| decoded(value))
        };
        match verb.trim_end_matches('/') {
            "run" => Some(Self::Run {
                host: value("host")?,
                run: value("run")?,
            }),
            "show" => Some(Self::Show {
                scenario: value("scenario")?,
                size: value("size")
                    .and_then(|size| size.chars().next())
                    .unwrap_or('M'),
            }),
            _ => None,
        }
    }
}

/// A value of JSON.
#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn parse(text: &str) -> Option<Self> {
        let mut rest = text;
        let value = Self::value(&mut rest)?;
        rest.trim_start().is_empty().then_some(value)
    }

    fn value(rest: &mut &str) -> Option<Self> {
        *rest = rest.trim_start();
        let first = rest.chars().next()?;
        for (word, value) in [
            ("null", Self::Null),
            ("true", Self::Bool(true)),
            ("false", Self::Bool(false)),
        ] {
            if let Some(after) = rest.strip_prefix(word) {
                *rest = after;
                return Some(value);
            }
        }
        match first {
            '"' => Self::text(rest).map(Self::Text),
            '[' => {
                let mut items = Vec::new();
                Self::list(rest, ']', |rest| {
                    items.push(Self::value(rest)?);
                    Some(())
                })?;
                Some(Self::Array(items))
            }
            '{' => {
                let mut fields = Vec::new();
                Self::list(rest, '}', |rest| {
                    let name = Self::text(rest)?;
                    *rest = rest.trim_start().strip_prefix(':')?;
                    fields.push((name, Self::value(rest)?));
                    Some(())
                })?;
                Some(Self::Object(fields))
            }
            _ => {
                let end = rest.find([',', ']', '}']).unwrap_or(rest.len());
                let (number, after) = rest.split_at(end);
                *rest = after;
                number.trim_end().parse().ok().map(Self::Number)
            }
        }
    }

    /// Reads what is between brackets, an item at a time.
    fn list(
        rest: &mut &str,
        end: char,
        mut item: impl FnMut(&mut &str) -> Option<()>,
    ) -> Option<()> {
        *rest = rest[1..].trim_start();
        if let Some(after) = rest.strip_prefix(end) {
            *rest = after;
            return Some(());
        }
        loop {
            *rest = rest.trim_start();
            item(rest)?;
            *rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix(end) {
                *rest = after;
                return Some(());
            }
            *rest = rest.strip_prefix(',')?;
        }
    }

    fn text(rest: &mut &str) -> Option<String> {
        let mut text = String::new();
        let mut chars = rest.trim_start().strip_prefix('"')?.chars();
        loop {
            match chars.next()? {
                '"' => {
                    *rest = chars.as_str();
                    return Some(text);
                }
                '\\' => text.push(match chars.next()? {
                    'n' => '\n',
                    't' => '\t',
                    'u' => {
                        let (digits, after) = chars.as_str().split_at_checked(4)?;
                        chars = after.chars();
                        char::from_u32(u32::from_str_radix(digits, 16).ok()?)?
                    }
                    plain => plain,
                }),
                plain => text.push(plain),
            }
        }
    }

    fn get(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Object(fields) => {
                let named = fields.iter().find(|(known, _)| known == name);
                named.map(|(_, value)| value)
            }
            _ => None,
        }
    }

    fn number(&self, name: &str) -> Option<f64> {
        match self.get(name)? {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    fn string(&self, name: &str) -> Option<String> {
        match self.get(name)? {
            Self::Text(text) => Some(text.clone()),
            _ => None,
        }
    }
}

/// What the harness wants measured.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    pub app: String,
    pub warmup: usize,
    pub iterations: usize,
    pub cooldown: Duration,
    pub cases: Vec<(String, char)>,
}

impl Plan {
    fn read(text: &str) -> Option<Self> {
        let plan = Json::parse(text).filter(|plan| plan.number("protocol") == Some(SPOKEN))?;
        let count = |name: &str| plan.number(name).map(|count| count as usize);
        let Json::Array(cases) = plan.get("cases")? else {
            return None;
        };
        let case = |case: &Json| {
            Some((
                case.string("scenario")?,
                case.string("size")?.chars().next()?,
            ))
        };
        Some(Self {
            app: plan.string("app")?,
            warmup: count("warmup")?,
            iterations: count("iterations")?,
            cooldown: Duration::from_millis(count("cooldownMs")? as u64),
            cases: cases.iter().map(case).collect::<Option<_>>()?,
        })
    }
}

/// The harness, on the other side of a socket.
pub(crate) struct Harness {
    host: String,
    pub run: String,
}

impl Harness {
    pub(crate) fn new(host: String, run: String) -> Self {
        Self { host, run }
    }

    fn ask(&self, method: &str, path: &str, body: &str) -> io::Result<String> {
        let mut stream = TcpStream::connect(&self.host)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            self.host,
            body.len(),
        );
        stream.write_all(request.as_bytes())?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        let (head, body) = answer
            .split_once("\r\n\r\n")
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        let is_fine = head
            .split(' ')
            .nth(1)
            .is_some_and(|code| code.starts_with('2'));
        match is_fine {
            true => Ok(unchunked(head, body)),
            false => Err(io::Error::other(
                head.lines().next().unwrap_or("").to_owned(),
            )),
        }
    }

    pub(crate) fn plan(&self) -> Result<Plan, String> {
        let path = format!("/plan?run={}", self.run);
        let plan = self
            .ask("GET", &path, "")
            .map_err(|error| error.to_string())?;
        Plan::read(&plan).ok_or_else(|| "a plan this app cannot follow".to_owned())
    }

    /// Tells the harness something, as the fields of a JSON object after the name of the run.
    pub(crate) fn tell(&self, path: &str, fields: &str) -> io::Result<()> {
        let body = format!("{{\"runId\":\"{}\",{fields}}}", self.run);
        self.ask("POST", path, &body).map(drop)
    }
}

/// The body of an answer, put together when it came in chunks.
fn unchunked(head: &str, body: &str) -> String {
    if !head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        return body.to_owned();
    }
    let mut whole = String::new();
    let mut rest = body;
    while let Some((length, after)) = rest.split_once("\r\n") {
        let Ok(length @ 1..) = usize::from_str_radix(length.trim(), 16) else {
            break;
        };
        let Some((chunk, after)) = after.split_at_checked(length) else {
            break;
        };
        whole.push_str(chunk);
        rest = after.trim_start_matches("\r\n");
    }
    whole
}

/// Numbers as a JSON array.
pub(crate) fn array(numbers: &[f64]) -> String {
    let numbers = numbers.iter().map(|number| format!("{number:.4}"));
    format!("[{}]", numbers.collect::<Vec<_>>().join(","))
}

/// Text as JSON has it between quotes.
pub(crate) fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    for letter in text.chars() {
        match letter {
            '"' | '\\' => quoted.extend(['\\', letter]),
            control if control.is_control() => quoted.push(' '),
            plain => quoted.push(plain),
        }
    }
    quoted + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_says_what_to_run_or_to_show() {
        let run = Command::of("xplatbench-aratu://run?host=127.0.0.1%3A9797&run=a%20b");
        let (host, name) = ("127.0.0.1:9797".to_owned(), "a b".to_owned());
        assert_eq!(run, Some(Command::Run { host, run: name }));
        let show = Command::of("xplatbench://show?scenario=text-flow&size=L\n");
        let scenario = "text-flow".to_owned();
        assert_eq!(
            show,
            Some(Command::Show {
                scenario,
                size: 'L'
            })
        );
        assert_eq!(Command::of("xplatbench://run?host=here"), None);
        assert_eq!(Command::of("nothing"), None);
    }

    #[test]
    fn a_plan_is_read_from_json() {
        let text = r#" {"protocol":1, "runId":"r\u0031", "app":"aratu", "warmup":2,
            "iterations":10, "cooldownMs":250, "timeoutMs":3e4, "profile":false,
            "cases":[{"scenario":"nested-chain","size":"S"},{"scenario":"text-flow","size":"L"}]} "#;
        let plan = Plan::read(text).expect("a plan");
        assert_eq!((plan.warmup, plan.iterations), (2, 10));
        assert_eq!(plan.cooldown, Duration::from_millis(250));
        assert_eq!(plan.cases[1], ("text-flow".to_owned(), 'L'));
        let other = text.replace("\"protocol\":1", "\"protocol\":2");
        assert_eq!(Plan::read(&other), None, "a protocol it does not speak");
        assert_eq!(Plan::read("{\"protocol\":1"), None);
    }

    #[test]
    fn an_answer_in_chunks_is_put_together() {
        let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked";
        assert_eq!(
            unchunked(head, "4\r\nab\r\n\r\n2\r\ncd\r\n0\r\n\r\n"),
            "ab\r\ncd"
        );
        assert_eq!(unchunked("HTTP/1.1 200 OK", "4\r\nab"), "4\r\nab");
    }
}
