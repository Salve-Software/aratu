use super::{Random, Runs, runs};
use crate::{LineKind, Mark, RichText};

fn seen(text: &RichText) -> Vec<Runs> {
    let lines = text.lines().iter();
    runs(&RichText::of(
        lines.map(|line| line.without_marked_blanks()).collect(),
    ))
}

#[test]
fn what_is_written_is_read_as_it_was() {
    let mut random = Random(0x5eed);
    for round in 0..20_000 {
        let text = random.text(6);
        let written = text.to_markdown();
        let read = RichText::from_markdown(&written);
        assert_eq!(seen(&read), seen(&text), "round {round}:\n{written}");
    }
}

#[test]
fn it_is_written_as_people_write_it() {
    let mut text =
        RichText::from("Trip\nBuy bread and milk\nCall Ana\nSee https://a.b/c.\nLast\nline");
    text.set_kind(0..0, LineKind::Heading(1));
    text.mark(9..14, &Mark::Bold);
    text.mark(14..18, &Mark::Italic);
    text.set_kind(5..30, LineKind::Bullet);
    text.mark(37..50, &Mark::link("https://a.b/c"));
    assert_eq!(
        text.to_markdown(),
        "# Trip\n- Buy **bread** *and* milk\n- Call Ana\n\nSee [https://a.b/c](https://a.b/c).  \nLast  \nline"
    );
}

#[test]
fn markdown_of_others_is_read() {
    let written = "\
## Today ##

Some __bold__ and _slanted_ words, 2 * 3 * 4, snake_case_name.

* one
  * inside
    1) first
    2) second
+ [x] done
- [ ] open

> said
```rust
let a = \"**no**\";
```
after `a ** b` and [a [link]](<b c> \"title\") \\*as it is\\* &copy; &lt;b&gt;
see **https://a.b/c_d_(e)**, (http://f.g). and xhttps://h.i";
    let read = RichText::from_markdown(written);
    let lines: Vec<_> = read
        .lines()
        .iter()
        .map(|line| (line.kind, line.level))
        .collect();
    use LineKind::{Bullet, Check, Code, Heading, Number, Plain, Quote};
    assert_eq!(
        lines,
        [
            (Heading(2), 0),
            (Plain, 0),
            (Plain, 0),
            (Plain, 0),
            (Bullet, 0),
            (Bullet, 1),
            (Number, 2),
            (Number, 2),
            (Check(true), 0),
            (Check(false), 0),
            (Quote, 0),
            (Code, 0),
            (Plain, 0),
            (Plain, 0),
        ]
    );
    let plain = read.plain();
    assert!(
        plain.starts_with("Today\n\nSome bold and slanted words, 2 * 3 * 4, snake_case_name.\n")
    );
    assert!(plain.contains("let a = \"**no**\";\nafter a ** b and a [link] *as it is* \u{a9} <b>"));
    let at = |words: &str| {
        let start = plain.find(words).expect("words of it");
        start..start + words.len()
    };
    assert!(read.is_marked(at("bold"), &Mark::Bold));
    assert!(read.is_marked(at("slanted"), &Mark::Italic));
    assert!(read.is_marked(at("a ** b"), &Mark::Code));
    assert!(read.is_marked(at("a [link]"), &Mark::link("b c")));
    let addresses = ["https://a.b/c_d_(e)", "http://f.g"];
    let are_links = addresses.map(|words| read.is_marked(at(words), &Mark::link(words)));
    assert_eq!(are_links, [true; 2], "{read:?}");
    assert!(plain.ends_with("see https://a.b/c_d_(e), (http://f.g). and xhttps://h.i"));
    assert!(read.is_marked(at("https://a.b/c_d_(e)"), &Mark::Bold));
}

#[test]
fn signs_belong_together_as_the_specification_says() {
    for (written, wanted) in [
        ("*a**b**c*", "<i>a</i><b><i>b</i></b><i>c</i>"),
        ("*a**b*", "<i>a**b</i>"),
        ("*a**b***", "<i>a</i><b><i>b</i></b>"),
        ("a***b***c", "a<b><i>b</i></b>c"),
        ("***a** b*", "<b><i>a</i></b><i> b</i>"),
        ("****a*", "***<i>a</i>"),
        ("*a****", "<i>a</i>***"),
        ("**a **b c**", "**a <b>b c</b>"),
        ("*a _b* c_", "<i>a _b</i> c_"),
        ("_a_b_c_", "<i>a_b_c</i>"),
        ("aa_(b)_cc", "aa_(b)_cc"),
        ("*(*a*)*", "<i>(a)</i>"),
        ("* a*", "* a*"),
        ("*a `*`", "*a <code>*</code>"),
        ("*a [b*](c)", "*a <a href=\"c\">b*</a>"),
        ("[a [b](c) d](e)", "[a <a href=\"c\">b</a> d](e)"),
        ("[a](b(c)\\)) [d](e", "<a href=\"b(c))\">a</a> [d](e"),
        ("*a <x y=\"*\">", "*a &lt;x y=&quot;*&quot;&gt;"),
    ] {
        let read = RichText::from_markdown(&format!(".{written}."));
        let html = read.to_html();
        assert_eq!(html, format!(".{wanted}."), "{written}");
    }
}

#[test]
fn what_it_has_no_style_for_stays_as_others_wrote_it() {
    for written in [
        "| a_b | 2*3 |\n|-----|-----|\n| c | `d` |",
        "Title\n=====\n\n---\n\n* * *\n___",
        "#tag -5 +1 a = b, a == b, 2 * 3 * 4, snake_case_name, ~ 5",
        "C:\\dir, AT&T, 1 < 2, <3, a[0], [1], [^1]: note, *",
        "![photo](a.png) and ![b.png](b.png)",
        "- [x](y)\n- [y]",
        "# C# & D\n# #1",
    ] {
        let again = RichText::from_markdown(written).to_markdown();
        assert_eq!(again.replace("  \n", "\n"), written);
    }
    let read = |written: &str| RichText::from_markdown(written).to_markdown();
    assert_eq!(read("![](b.png)"), "![b.png](b.png)");
    assert_eq!(
        read("<https://a.b> <c@d.e>"),
        "[https://a.b](https://a.b) [c@d.e](mailto:c@d.e)"
    );
}

#[test]
fn letters_that_look_like_signs_are_written_with_a_backslash() {
    for (plain, wanted) in [
        ("2*3*4", "2\\*3\\*4"),
        ("~5~", "\\~5\\~"),
        ("a == b == c", "a == b == c"),
        ("[a](b)", "[a\\](b)"),
        ("<b> &lt; `", "\\<b> \\&lt; \\`"),
        ("1986. A year", "1986\\. A year"),
        ("- x", "\\- x"),
        ("# x", "\\# x"),
        (">x", "\\>x"),
        ("https://a.b", "https\\://a.b"),
        ("a\\", "a\\\\"),
        ("a\\*", "a\\\\*"),
    ] {
        let text = RichText::from(plain);
        assert_eq!(text.to_markdown(), wanted);
        assert_eq!(RichText::from_markdown(wanted), text, "{wanted}");
    }
    let mut item = RichText::from("[x] done #");
    item.set_kind(0..0, LineKind::Bullet);
    assert_eq!(item.to_markdown(), "- \\[x] done #");
    let mut rule = RichText::from("--");
    rule.set_kind(0..0, LineKind::Bullet);
    assert_eq!(rule.to_markdown(), "- \\--");
    item.set_kind(0..0, LineKind::Heading(1));
    assert_eq!(item.to_markdown(), "# [x] done \\#");
}
