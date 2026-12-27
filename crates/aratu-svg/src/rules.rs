//! The rules of `<style>`: what they set for a tag, a class or an `id`.

use std::collections::HashMap;

use super::tags::Tag;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Selector<'a> {
    Tag(&'a str),
    Class(&'a str),
    Id(&'a str),
}

#[derive(Default)]
pub(super) struct Rules<'a> {
    blocks: HashMap<Selector<'a>, Vec<(usize, &'a str)>>,
    count: usize,
}

impl<'a> Rules<'a> {
    pub(super) fn read(svg: &'a str) -> Self {
        let mut rules = Self::default();
        for sheet in svg.split("<style").skip(1) {
            let sheet = sheet.split_once('>').map_or("", |(_, sheet)| sheet);
            rules.read_sheet(sheet.split("</").next().unwrap_or_default());
        }
        rules
    }

    fn read_sheet(&mut self, sheet: &'a str) {
        let mut sheet = skip_comments(sheet);
        while let Some((selectors, rest)) = sheet.split_once('{') {
            if selectors.starts_with('@') {
                sheet = skip_comments(skip_block(rest));
                continue;
            }
            let (block, after) = rest.split_once('}').unwrap_or((rest, ""));
            for selector in selectors.split(',').filter_map(parse_selector) {
                let blocks = self.blocks.entry(selector).or_default();
                blocks.push((self.count, block));
            }
            self.count += 1;
            sheet = skip_comments(after);
        }
    }

    pub(super) fn declarations(
        &self,
        tag: &Tag<'a>,
    ) -> impl Iterator<Item = (&'a str, &'a str)> + use<'a> {
        let mut blocks = Vec::new();
        if self.count > 0 {
            let of = |selector| self.blocks.get(&selector).into_iter().flatten().copied();
            blocks.extend(of(Selector::Tag(tag.name)));
            let classes = blocks.len();
            blocks.extend(tag.classes().map(Selector::Class).flat_map(of));
            blocks[classes..].sort_unstable();
            blocks.extend(tag.get("id").map(Selector::Id).into_iter().flat_map(of));
        }
        let own = tag.get("style");
        let blocks = blocks.into_iter().map(|(_, block)| block);
        blocks.chain(own).flat_map(split_declarations)
    }
}

fn skip_comments(sheet: &str) -> &str {
    let mut rest = sheet.trim_start();
    rest = rest.strip_prefix("<![CDATA[").unwrap_or(rest).trim_start();
    while let Some(comment) = rest.strip_prefix("/*") {
        rest = comment
            .split_once("*/")
            .map_or("", |(_, after)| after)
            .trim_start();
    }
    rest
}

fn skip_block(text: &str) -> &str {
    let mut open = 1;
    let end = text.find(|letter| {
        open += i32::from(letter == '{') - i32::from(letter == '}');
        open == 0
    });
    end.map_or("", |end| &text[end + 1..])
}

fn parse_selector(selector: &str) -> Option<Selector<'_>> {
    let mut parts = selector.trim().rsplit([' ', '>', '+', '~', '\n', '\t']);
    let last = parts
        .next()
        .filter(|last| !last.contains([':', '[', '*']))?;
    let id = last.rsplit_once('#').map(|(_, id)| Selector::Id(id));
    let class = last
        .rsplit_once('.')
        .map(|(_, class)| Selector::Class(class));
    let tag = (!last.is_empty()).then_some(Selector::Tag(last));
    id.or(class).or(tag)
}

fn split_declarations(block: &str) -> impl Iterator<Item = (&str, &str)> {
    let parts = block.split(';').filter_map(|part| part.split_once(':'));
    parts.map(|(name, value)| {
        let value = value.trim().trim_end_matches("!important");
        (name.trim(), value.trim_end())
    })
}

#[cfg(test)]
mod tests {
    use super::super::tags::{Kind, Tags};
    use super::*;

    fn fill(sheet: &str, tag: &str) -> String {
        let svg = format!("<svg><style>{sheet}</style><{tag}/></svg>");
        let rules = Rules::read(&svg);
        let mut tags = Tags(&svg);
        let tag = tags.find(|tag| tag.kind == Kind::Empty).expect("a tag");
        let set = rules.declarations(&tag);
        let fills = set
            .filter(|(name, _)| *name == "fill")
            .map(|(_, value)| value);
        fills.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_rule_is_for_a_tag_a_class_or_an_id() {
        let sheet = "#one, g .two { fill: red } path{fill:lime;} rect.three { fill : blue }";
        for (tag, wanted) in [
            ("path", "lime"),
            ("rect", ""),
            ("rect id='one'", "red"),
            ("path class='a two'", "lime red"),
            ("rect class='three' style='fill:navy'", "blue navy"),
        ] {
            assert_eq!(fill(sheet, tag), wanted, "{tag}");
        }
    }

    #[test]
    fn the_last_of_two_classes_in_the_sheet_says_more() {
        let sheet = "#c { fill: c } .b { fill: b } .a { fill: a } i { fill: i }";
        assert_eq!(fill(sheet, "i class='a b' id='c'"), "i b a c");
    }

    #[test]
    fn what_is_not_for_every_screen_or_state_is_left_out() {
        for sheet in [
            "@media (prefers-color-scheme: dark) { .a { fill: white } .a { fill: gray } }",
            "@keyframes turn { from { fill: red } to { fill: blue } }",
            ".a:hover { fill: red } * { fill: red } .a[x] { fill: red }",
            "/* .a { fill: red } */ /**/",
            "<![CDATA[ /* .a { fill: red } */",
        ] {
            let sheet = format!("{sheet} .a {{ fill: lime !important }} ]]>");
            assert_eq!(fill(&sheet, "i class='a'"), "lime", "{sheet}");
        }
    }
}
