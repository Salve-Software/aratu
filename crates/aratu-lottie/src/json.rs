//! A JSON parser that makes one flat list of values, in which unused objects are skipped in one step.

use std::borrow::Cow;

use aratu_vector::numbers::leading_number;

const DEEPEST: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Null,
    False,
    True,
    Number,
    Text,
    Array,
    Object,
}

// `from` and `to` are offsets in the text. For an array or an object, `to` is the index of the node after
// it. In an object, names and values take turns.
#[derive(Clone, Copy, Debug)]
struct Node {
    kind: Kind,
    from: u32,
    to: u32,
}

pub(crate) struct Json<'t> {
    text: &'t str,
    nodes: Vec<Node>,
}

#[derive(Clone, Copy)]
pub(crate) struct Value<'j> {
    json: &'j Json<'j>,
    at: usize,
}

struct Reader<'t> {
    bytes: &'t [u8],
    at: usize,
    nodes: Vec<Node>,
    open: Vec<usize>,
}

impl Reader<'_> {
    fn peek(&mut self) -> Option<u8> {
        while let Some(byte) = self.bytes.get(self.at) {
            if !matches!(byte, b' ' | b'\n' | b'\r' | b'\t') {
                return Some(*byte);
            }
            self.at += 1;
        }
        None
    }

    fn push(&mut self, kind: Kind, from: usize, to: usize) {
        self.nodes.push(Node {
            kind,
            from: from as u32,
            to: to as u32,
        });
    }

    fn word(&mut self, kind: Kind, word: &[u8]) -> Option<()> {
        let end = self.at + word.len();
        (self.bytes.get(self.at..end)? == word).then_some(())?;
        self.push(kind, self.at, end);
        self.at = end;
        Some(())
    }

    fn text(&mut self) -> Option<()> {
        let from = self.at + 1;
        let mut at = from;
        loop {
            let rest = self.bytes.get(at..)?;
            at += rest.iter().position(|byte| matches!(byte, b'"' | b'\\'))?;
            if self.bytes[at] == b'"' {
                break;
            }
            at += 2;
        }
        self.push(Kind::Text, from, at);
        self.at = at + 1;
        Some(())
    }

    fn number(&mut self) {
        let is_part =
            |byte: &u8| byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'+' | b'e' | b'E');
        let rest = &self.bytes[self.at..];
        let length = rest.iter().position(|byte| !is_part(byte));
        let end = self.at + length.unwrap_or(rest.len());
        self.push(Kind::Number, self.at, end);
        self.at = end;
    }

    fn name(&mut self) -> Option<()> {
        (self.peek()? == b'"').then_some(())?;
        self.text()?;
        (self.peek()? == b':').then_some(())?;
        self.at += 1;
        Some(())
    }

    fn begin(&mut self, kind: Kind) -> Option<bool> {
        (self.open.len() < DEEPEST).then_some(())?;
        self.open.push(self.nodes.len());
        self.push(kind, self.at, 0);
        self.at += 1;
        if matches!(self.peek()?, b'}' | b']') {
            return Some(false);
        }
        if kind == Kind::Object {
            self.name()?;
        }
        Some(true)
    }

    // Reads the closing brackets and the comma after a value. Returns whether another value follows.
    fn go_on(&mut self) -> Option<bool> {
        while let Some(open) = self.open.last().copied() {
            let kind = self.nodes[open].kind;
            let byte = self.peek()?;
            self.at += 1;
            match (byte, kind) {
                (b',', Kind::Object) => {
                    self.name()?;
                    return Some(true);
                }
                (b',', _) => return Some(true),
                (b'}', Kind::Object) | (b']', Kind::Array) => {
                    self.nodes[open].to = self.nodes.len() as u32;
                    self.open.pop();
                }
                _ => return None,
            }
        }
        Some(false)
    }

    fn read(mut self) -> Option<Vec<Node>> {
        loop {
            let has_inside = match self.peek()? {
                b'{' => self.begin(Kind::Object)?,
                b'[' => self.begin(Kind::Array)?,
                b'"' => self.text().map(|()| false)?,
                b't' => self.word(Kind::True, b"true").map(|()| false)?,
                b'f' => self.word(Kind::False, b"false").map(|()| false)?,
                b'n' => self.word(Kind::Null, b"null").map(|()| false)?,
                b'-' | b'0'..=b'9' => {
                    self.number();
                    false
                }
                _ => return None,
            };
            if !has_inside && !self.go_on()? {
                return self.peek().is_none().then_some(self.nodes);
            }
        }
    }
}

impl<'t> Json<'t> {
    pub(crate) fn read(text: &'t str) -> Option<Self> {
        u32::try_from(text.len()).ok()?;
        let reader = Reader {
            bytes: text.as_bytes(),
            at: 0,
            nodes: Vec::with_capacity(text.len() / 8),
            open: Vec::new(),
        };
        let nodes = reader.read()?;
        Some(Self { text, nodes })
    }

    pub(crate) fn root(&self) -> Value<'_> {
        Value { json: self, at: 0 }
    }
}

impl<'j> Value<'j> {
    fn node(self) -> Node {
        self.json.nodes[self.at]
    }

    fn raw(self) -> &'j str {
        let Node { from, to, .. } = self.node();
        &self.json.text[from as usize..to as usize]
    }

    fn after(self) -> usize {
        match self.node() {
            Node {
                kind: Kind::Array | Kind::Object,
                to,
                ..
            } => to as usize,
            _ => self.at + 1,
        }
    }

    fn inside(self, kind: Kind) -> impl Iterator<Item = Self> {
        let end = if self.node().kind == kind {
            self.after()
        } else {
            0
        };
        let first = Self {
            at: self.at + 1,
            ..self
        };
        let next = move |value: &Self| {
            let after = value.after();
            (after < end).then_some(Self {
                at: after,
                ..*value
            })
        };
        std::iter::successors((first.at < end).then_some(first), next)
    }

    pub(crate) fn is_array(self) -> bool {
        self.node().kind == Kind::Array
    }

    pub(crate) fn is_object(self) -> bool {
        self.node().kind == Kind::Object
    }

    pub(crate) fn items(self) -> impl Iterator<Item = Self> {
        self.inside(Kind::Array)
    }

    pub(crate) fn fields(self) -> impl Iterator<Item = (&'j str, Self)> {
        let mut names_and_values = self.inside(Kind::Object);
        std::iter::from_fn(move || {
            let name = names_and_values.next()?;
            Some((name.raw(), names_and_values.next()?))
        })
    }

    // `null` counts as missing.
    pub(crate) fn get(self, name: &str) -> Option<Self> {
        let (_, value) = self.fields().find(|(own, _)| *own == name)?;
        (value.node().kind != Kind::Null).then_some(value)
    }

    pub(crate) fn number(self) -> Option<f32> {
        match self.node().kind {
            Kind::Number => leading_number(self.raw()).filter(|number| number.is_finite()),
            _ => None,
        }
    }

    pub(crate) fn is_on(self) -> bool {
        match self.node().kind {
            Kind::True => true,
            Kind::Number => self.number().is_some_and(|number| number != 0.0),
            _ => false,
        }
    }

    pub(crate) fn text(self) -> Option<Cow<'j, str>> {
        (self.node().kind == Kind::Text).then(|| unescaped(self.raw()))
    }
}

fn unescaped(raw: &str) -> Cow<'_, str> {
    if !raw.contains('\\') {
        return Cow::Borrowed(raw);
    }
    let mut text = String::with_capacity(raw.len());
    let mut letters = raw.chars();
    let mut high = None;
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            text.push(letter);
            continue;
        }
        match letters.next() {
            Some('n') => text.push('\n'),
            Some('r') => text.push('\r'),
            Some('t') => text.push('\t'),
            Some('b') => text.push('\u{8}'),
            Some('f') => text.push('\u{c}'),
            Some('u') => {
                let digits: String = letters.by_ref().take(4).collect();
                let unit = u16::from_str_radix(&digits, 16).unwrap_or(0xfffd);
                if (0xd800..0xdc00).contains(&unit) {
                    high = Some(unit);
                    continue;
                }
                let units = [high.take(), Some(unit)].into_iter().flatten();
                let decoded = char::decode_utf16(units);
                text.extend(decoded.map(|letter| letter.unwrap_or('\u{fffd}')));
            }
            Some(other) => text.push(other),
            None => {}
        }
    }
    Cow::Owned(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_found_by_name_and_in_their_order() {
        let text =
            r#" {"a": {"deep": [1, [2, {"x": 3}], -4.5e1]}, "b": true, "c": null, "d": "sea"} "#;
        let json = Json::read(text).expect("a text");
        let root = json.root();
        let deep = root.get("a").and_then(|a| a.get("deep")).expect("a list");
        let numbers: Vec<_> = deep.items().map(Value::number).collect();
        assert_eq!(numbers, [Some(1.0), None, Some(-45.0)]);
        let pair = deep.items().nth(1).expect("a pair");
        let x = pair.items().nth(1).and_then(|object| object.get("x"));
        assert_eq!(x.and_then(Value::number), Some(3.0));
        assert!(root.get("b").is_some_and(Value::is_on));
        assert!(root.get("c").is_none() && root.get("e").is_none());
        assert_eq!(root.get("d").and_then(Value::text).as_deref(), Some("sea"));
        let names: Vec<_> = root.fields().map(|(name, _)| name).collect();
        assert_eq!(names, ["a", "b", "c", "d"]);
    }

    #[test]
    fn letters_that_are_escaped_are_themselves() {
        let said = |text: &str| {
            let json = Json::read(text).expect("a text");
            json.root().text().map(Cow::into_owned)
        };
        assert_eq!(said(r#""a\"b\\\/\n""#).as_deref(), Some("a\"b\\/\n"));
        assert_eq!(said(r#""\u00e9\ud83e\udd80!""#).as_deref(), Some("é🦀!"));
        assert_eq!(said(r#""\ud83e""#).as_deref(), Some(""));
        assert_eq!(said(r#""\udd80""#).as_deref(), Some("\u{fffd}"));
    }

    #[test]
    fn what_is_no_json_is_refused() {
        for text in [
            "", "{", "[1,]", "[1 2]", "{\"a\"}", "{\"a\":}", "{1:2}", "[1}", "tru", "\"a", "\"a\\",
            "1 1",
        ] {
            assert!(Json::read(text).is_none(), "{text}");
        }
        let deep = |times| "[".repeat(times) + &"]".repeat(times);
        assert!(Json::read(&deep(DEEPEST)).is_some());
        assert!(Json::read(&deep(DEEPEST + 1)).is_none());
        assert!(Json::read("[1e999]").is_some_and(|json| {
            let first = json.root().items().next();
            first.is_some_and(|number| number.number().is_none())
        }));
    }
}
