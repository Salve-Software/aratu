//! The tags of an SVG and what is written in them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Open,
    Close,
    Empty,
}

/// A tag, and what is written in it after its name.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tag<'a> {
    pub name: &'a str,
    pub kind: Kind,
    inside: &'a str,
}

impl<'a> Tag<'a> {
    /// The names, less what is before a colon, and the values.
    pub(super) fn attributes(&self) -> impl Iterator<Item = (&'a str, &'a str)> + use<'a> {
        let mut rest = self.inside;
        std::iter::from_fn(move || {
            let (name, after) = rest.split_once('=')?;
            let after = after.trim_start();
            let quote = after.chars().next();
            let quote = quote.filter(|quote| matches!(quote, '"' | '\''))?;
            let (value, after) = after[1..].split_once(quote)?;
            rest = after;
            Some((own(name.trim()), value.trim()))
        })
    }

    pub(super) fn get(&self, name: &str) -> Option<&'a str> {
        let mut attributes = self.attributes();
        attributes.find_map(|(known, value)| (known == name).then_some(value))
    }

    /// Goes over what is in it, up to where it closes.
    pub(super) fn skip(&self, rest: &mut Tags<'a>) {
        let mut open = u32::from(self.kind == Kind::Open);
        while open > 0 {
            match rest.next().map(|tag| tag.kind) {
                Some(Kind::Open) => open += 1,
                Some(Kind::Close) => open -= 1,
                Some(Kind::Empty) => {}
                None => return,
            }
        }
    }

    pub(super) fn classes(&self) -> impl Iterator<Item = &'a str> + use<'a> {
        self.get("class")
            .into_iter()
            .flat_map(str::split_whitespace)
    }
}

/// A name with no space it is of.
fn own(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// The tags of a text, one after the other; what is between them is no part of a drawing.
pub(super) struct Tags<'a>(pub &'a str);

impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;

    fn next(&mut self) -> Option<Tag<'a>> {
        loop {
            let (_, tag) = self.0.split_once('<')?;
            let skipped = [("!--", "-->"), ("![CDATA[", "]]>")];
            if let Some((_, end)) = skipped.iter().find(|(start, _)| tag.starts_with(start)) {
                self.0 = tag.split_once(end)?.1;
                continue;
            }
            let mut quote = None;
            let end = tag.find(|letter| {
                match (quote, letter) {
                    (None, '"' | '\'') => quote = Some(letter),
                    (Some(open), _) if open == letter => quote = None,
                    _ => {}
                }
                quote.is_none() && letter == '>'
            })?;
            self.0 = &tag[end + 1..];
            let tag = &tag[..end];
            if tag.starts_with(['?', '!']) {
                continue;
            }
            let (kind, tag) = match (tag.strip_prefix('/'), tag.strip_suffix('/')) {
                (Some(tag), _) => (Kind::Close, tag),
                (None, Some(tag)) => (Kind::Empty, tag),
                (None, None) => (Kind::Open, tag),
            };
            let end = tag.find(char::is_whitespace).unwrap_or(tag.len());
            let (name, inside) = tag.split_at(end);
            let name = own(name);
            return Some(Tag { name, kind, inside });
        }
    }
}
