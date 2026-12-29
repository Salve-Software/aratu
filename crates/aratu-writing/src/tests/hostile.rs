//! Texts that somebody makes to be slow to read, as those that parsers of Markdown are tested with.

use std::time::{Duration, Instant};

use super::{RichText, runs};

const LENGTH: usize = 30_000;
const LONGEST: Duration = Duration::from_secs(4);

fn times(part: &str) -> String {
    part.repeat(LENGTH / part.len())
}

fn around(begin: &str, end: &str) -> String {
    format!("{}a{}", times(begin), times(end))
}

fn check(written: &str, read: impl Fn(&str) -> RichText, write: impl Fn(&RichText) -> String) {
    let start = Instant::now();
    let text = read(written);
    let again = read(&write(&text));
    let took = start.elapsed();
    let begin: String = written.chars().take(40).collect();
    assert_eq!(runs(&again), runs(&text), "{begin}");
    assert!(took < LONGEST, "{took:?} for {begin}");
}

#[test]
fn no_markdown_takes_long_to_read() {
    let ticks: String = (1..250).map(|count| "`".repeat(count) + "e").collect();
    let items: String = (0..240).map(|at| " ".repeat(at) + "- a\n").collect();
    for written in [
        times("a_ "),
        times("_a "),
        times("*a_ "),
        "a**b".to_owned() + &times("c* "),
        around("*a **a ", " a** a*"),
        times("[a"),
        times("a]"),
        around("[", "](b)"),
        around("[", "]"),
        times("[a](b"),
        times("[a](<b"),
        times("[ a_"),
        times("<b>a"),
        times("<a b"),
        times("<b>") + &times("</i>"),
        times("(http://"),
        "http://a".to_owned() + &times(")"),
        times("**a** b "),
        times("**a**&#32;"),
        ticks,
        items,
    ] {
        check(&written, RichText::from_markdown, RichText::to_markdown);
    }
}

#[test]
fn no_page_takes_long_to_read() {
    for page in [
        around("<b>", "</b>"),
        times("<b>a"),
        times("<b>") + &times("</i>"),
        times("<b>a</b>b"),
        times("<ul><li>a"),
        around("<div>", "</div>"),
        times("<p style=\"a:b\">"),
        "<h1>".to_owned() + &times("<b style=\"a:b\">a"),
        times("<a "),
        times("<a b=\""),
        times("<a b='\""),
        times("&"),
        times("&amp"),
        times("<!--"),
        times("</"),
        "<style>".to_owned() + &times("</"),
        "<style>".to_owned() + &times("</a "),
        times("<script>"),
        times("a <"),
        times("a "),
        times("<td>a"),
    ] {
        check(&page, RichText::from_html, RichText::to_html);
    }
}
