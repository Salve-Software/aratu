//! The protocol of the harness: a link to start with, and JSON over HTTP.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const PROTOCOL: f64 = 1.0;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq)]
pub(crate) enum Command {
    Run { host: String, run: String },
    Show { scenario: String, size: char },
}

fn percent_decode(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((byte, after)) = rest.split_first() {
        let digits = after.get(..2).filter(|_| *byte == b'%');
        let digits = digits.and_then(|digits| std::str::from_utf8(digits).ok());
        match digits.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            Some(decoded_byte) => {
                bytes.push(decoded_byte);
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
    pub(crate) fn parse(link: &str) -> Option<Self> {
        let (_, command) = link.trim().split_once("://")?;
        let (verb, query) = command.split_once('?')?;
        let value = |name: &str| {
            let pairs = query.split('&').filter_map(|pair| pair.split_once('='));
            let mut named = pairs.filter(|(known, _)| *known == name);
            named.next().map(|(_, value)| percent_decode(value))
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
        let value = Self::parse_value(&mut rest)?;
        rest.trim_start().is_empty().then_some(value)
    }

    fn parse_value(rest: &mut &str) -> Option<Self> {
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
            '"' => Self::parse_string(rest).map(Self::Text),
            '[' => {
                let mut items = Vec::new();
                Self::parse_items(rest, ']', |rest| {
                    items.push(Self::parse_value(rest)?);
                    Some(())
                })?;
                Some(Self::Array(items))
            }
            '{' => {
                let mut fields = Vec::new();
                Self::parse_items(rest, '}', |rest| {
                    let name = Self::parse_string(rest)?;
                    *rest = rest.trim_start().strip_prefix(':')?;
                    fields.push((name, Self::parse_value(rest)?));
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

    fn parse_items(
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

    fn parse_string(rest: &mut &str) -> Option<String> {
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

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    pub app: String,
    pub warmup: usize,
    pub iterations: usize,
    pub cooldown: Duration,
    pub cases: Vec<(String, char)>,
}

impl Plan {
    fn parse(text: &str) -> Option<Self> {
        let plan = Json::parse(text).filter(|plan| plan.number("protocol") == Some(PROTOCOL))?;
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

pub(crate) struct Harness {
    host: String,
    pub run: String,
}

impl Harness {
    pub(crate) fn new(host: String, run: String) -> Self {
        Self { host, run }
    }

    fn request(&self, method: &str, path: &str, body: &str) -> io::Result<String> {
        let mut stream = TcpStream::connect(&self.host)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            self.host,
            body.len(),
        );
        stream.write_all(request.as_bytes())?;
        let mut response = String::new();
        stream.read_to_string(&mut response)?;
        let (head, body) = response
            .split_once("\r\n\r\n")
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        let is_success = head
            .split(' ')
            .nth(1)
            .is_some_and(|code| code.starts_with('2'));
        match is_success {
            true => Ok(decode_chunks(head, body)),
            false => Err(io::Error::other(
                head.lines().next().unwrap_or("").to_owned(),
            )),
        }
    }

    pub(crate) fn plan(&self) -> Result<Plan, String> {
        let path = format!("/plan?run={}", self.run);
        let plan = self
            .request("GET", &path, "")
            .map_err(|error| error.to_string())?;
        Plan::parse(&plan).ok_or_else(|| "unsupported plan".to_owned())
    }

    pub(crate) fn post(&self, path: &str, fields: &str) -> io::Result<()> {
        let body = format!("{{\"runId\":\"{}\",{fields}}}", self.run);
        self.request("POST", path, &body).map(drop)
    }
}

fn decode_chunks(head: &str, body: &str) -> String {
    if !head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        return body.to_owned();
    }
    let mut decoded = String::new();
    let mut rest = body;
    while let Some((length, after)) = rest.split_once("\r\n") {
        let Ok(length @ 1..) = usize::from_str_radix(length.trim(), 16) else {
            break;
        };
        let Some((chunk, after)) = after.split_at_checked(length) else {
            break;
        };
        decoded.push_str(chunk);
        rest = after.trim_start_matches("\r\n");
    }
    decoded
}

pub(crate) fn json_array(numbers: &[f64]) -> String {
    let numbers = numbers.iter().map(|number| format!("{number:.4}"));
    format!("[{}]", numbers.collect::<Vec<_>>().join(","))
}

pub(crate) fn json_string(text: &str) -> String {
    let mut json = String::from("\"");
    for letter in text.chars() {
        match letter {
            '"' | '\\' => json.extend(['\\', letter]),
            control if control.is_control() => json.push(' '),
            plain => json.push(plain),
        }
    }
    json + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_runs_a_plan_or_shows_a_scenario() {
        let run = Command::parse("xplatbench-aratu://run?host=127.0.0.1%3A9797&run=a%20b");
        let (host, name) = ("127.0.0.1:9797".to_owned(), "a b".to_owned());
        assert_eq!(run, Some(Command::Run { host, run: name }));
        let show = Command::parse("xplatbench://show?scenario=text-flow&size=L\n");
        let scenario = "text-flow".to_owned();
        assert_eq!(
            show,
            Some(Command::Show {
                scenario,
                size: 'L'
            })
        );
        assert_eq!(Command::parse("xplatbench://run?host=here"), None);
        assert_eq!(Command::parse("nothing"), None);
    }

    #[test]
    fn a_plan_is_parsed_from_json() {
        let text = r#" {"protocol":1, "runId":"r\u0031", "app":"aratu", "warmup":2,
            "iterations":10, "cooldownMs":250, "timeoutMs":3e4, "profile":false,
            "cases":[{"scenario":"nested-chain","size":"S"},{"scenario":"text-flow","size":"L"}]} "#;
        let plan = Plan::parse(text).expect("a plan");
        assert_eq!((plan.warmup, plan.iterations), (2, 10));
        assert_eq!(plan.cooldown, Duration::from_millis(250));
        assert_eq!(plan.cases[1], ("text-flow".to_owned(), 'L'));
        let other = text.replace("\"protocol\":1", "\"protocol\":2");
        assert_eq!(Plan::parse(&other), None, "another protocol");
        assert_eq!(Plan::parse("{\"protocol\":1"), None);
    }

    #[test]
    fn a_chunked_body_is_decoded() {
        let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked";
        assert_eq!(
            decode_chunks(head, "4\r\nab\r\n\r\n2\r\ncd\r\n0\r\n\r\n"),
            "ab\r\ncd"
        );
        assert_eq!(decode_chunks("HTTP/1.1 200 OK", "4\r\nab"), "4\r\nab");
    }
}
