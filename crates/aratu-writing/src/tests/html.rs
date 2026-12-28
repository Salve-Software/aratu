use super::{Random, runs};
use crate::LineKind::{Bullet, Check, Code, Heading, Number, Plain, Quote};
use crate::{LineKind, Mark, RichText};

fn kinds(text: &RichText) -> Vec<(LineKind, u8)> {
    let lines = text.lines().iter();
    lines.map(|line| (line.kind, line.level)).collect()
}

fn marked(text: &RichText, mark: &Mark) -> Vec<String> {
    let plain = text.plain();
    let runs = text.runs().filter(|(_, style)| style.has(mark));
    runs.map(|(range, _)| plain[range].to_owned()).collect()
}

#[test]
fn what_is_written_is_read_as_it_was() {
    let mut random = Random(0x5eed);
    for round in 0..20_000 {
        let text = random.text(6);
        let written = text.to_html();
        let read = RichText::from_html(&written);
        assert_eq!(runs(&read), runs(&text), "round {round}:\n{written}");
    }
}

#[test]
fn it_is_written_as_people_write_it() {
    let text = RichText::from_markdown(
        "# Trip\nLeaving on **Friday**, see [this](https://a.b/?q=1&r=2).\n\n- one\n    1. two\n- [x] three\n> said",
    );
    assert_eq!(
        text.to_html(),
        "<h1>Trip</h1>\
         <p>Leaving on <b>Friday</b>, see <a href=\"https://a.b/?q=1&amp;r=2\">this</a>.</p>\
         <p><br></p>\
         <ul><li>one<ol><li>two</li></ol></li><li><input type=\"checkbox\" checked>three</li></ul>\
         <blockquote><p>said</p></blockquote>"
    );
    assert_eq!(text.slice(8..14).to_html(), "ving o");
    assert_eq!(text.slice(16..23).to_html(), "<b>Friday</b>,");
}

#[test]
fn a_link_runs_no_script() {
    let text = |address: &str| {
        let mut text = RichText::from("Click");
        text.mark(0..5, &Mark::link(address));
        text.to_html()
    };
    for address in [
        "javascript:alert(1)",
        " JavaScript:alert(1)",
        "java\nscript:alert(1)",
        "data:text/html,<b>",
        "vbscript:x",
    ] {
        assert_eq!(text(address), "Click", "{address}");
    }
    assert_eq!(
        text("https://a.b/\"onclick=\"x"),
        "<a href=\"https://a.b/&quot;onclick=&quot;x\">Click</a>"
    );
}

#[test]
fn a_page_with_its_styles_in_attributes_is_read() {
    let page = r#"<meta charset='utf-8'><meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1"><h1 dir="ltr" style="line-height:1.38;margin-top:20pt;"><span style="font-size:20pt;color:#000000;background-color:transparent;font-weight:400;font-style:normal;text-decoration:none;white-space:pre-wrap;">Trip</span></h1><p dir="ltr"><span style="font-weight:400;white-space:pre-wrap;">Leaving on </span><span style="font-weight:700;font-style:italic;white-space:pre-wrap;">Friday</span><span style="font-weight:400;white-space:pre-wrap;">, see </span><a href="https://a.b" style="text-decoration:none;"><span style="color:#1155cc;text-decoration:underline;white-space:pre-wrap;">this</span></a></p><br /><ul style="margin-top:0;"><li dir="ltr" aria-level="1"><p dir="ltr" role="presentation"><span style="white-space:pre-wrap;">one</span></p></li><ul><li dir="ltr" aria-level="2"><p dir="ltr" role="presentation"><span style="text-decoration:line-through;">two</span></p></li></ul></ul><ul><li dir="ltr" role="checkbox" aria-checked="true"><p role="presentation"><span>three</span></p></li></ul></b><br class="Apple-interchange-newline">"#;
    let text = RichText::from_html(page);
    assert_eq!(
        text.to_markdown(),
        "# Trip\nLeaving on ***Friday***, see [this](https://a.b)\n\n- one\n    - ~~two~~\n- [x] three\n\n"
    );
}

#[test]
fn a_page_that_people_wrote_by_hand_is_read() {
    let page = "
<html><head><title>No</title><style>p { color: red }</style></head>
<body>
  <!-- a comment -->
  <h2>To  <em>buy</em></h2>
  <p>Bread
     and   milk<br>and eggs
  <p>No end &amp; <strong> bold </strong> words
  <ol><li>first<li>second<ul><li></ul></ol>
  <div><div>In boxes</div></div>
  <pre>
fn main() {
    run();

}</pre>
  <blockquote>Said<p>twice</blockquote>
  <table><tr><td>a</td> <td>b</td></tr><tr><th>c<th>d</table>
  <p>&nbsp;</p>
  <script>alert('<p>no</p>')</script>
</body></html>";
    let text = RichText::from_html(page);
    assert_eq!(
        text.plain(),
        "To buy\nBread and milk\nand eggs\nNo end & bold words\nfirst\nsecond\n\nIn boxes\n\
         fn main() {\n    run();\n\n}\nSaid\ntwice\na\tb\nc\td\n"
    );
    let kinds = kinds(&text);
    assert_eq!(
        kinds[..4],
        [(Heading(2), 0), (Plain, 0), (Plain, 0), (Plain, 0)]
    );
    assert_eq!(
        kinds[4..8],
        [(Number, 0), (Number, 0), (Bullet, 1), (Plain, 0)]
    );
    assert_eq!(
        kinds[8..14],
        [
            (Code, 0),
            (Code, 0),
            (Code, 0),
            (Code, 0),
            (Quote, 0),
            (Quote, 0)
        ]
    );
    assert_eq!(marked(&text, &Mark::Italic), ["buy"]);
    assert_eq!(marked(&text, &Mark::Bold), ["bold "]);
}

#[test]
fn boxes_and_names_of_other_editors_are_read() {
    let page = r#"<ul data-type="taskList"><li data-checked="true" data-type="taskItem"><label><input type="checkbox" checked="checked"><span></span></label><div><p>Ask <span class="mention" data-type="mention" data-id="7">@Ana</span></p></div></li><li><input type="checkbox"> Pay</li></ul>"#;
    let text = RichText::from_html(page);
    assert_eq!(text.to_markdown(), "- [x] Ask [@Ana](mention:7)\n- [ ] Pay");
    assert_eq!(kinds(&text), [(Check(true), 0), (Check(false), 0)]);
}

#[test]
fn any_page_is_read_to_its_end() {
    let mut random = Random(0xba5e);
    let parts = [
        "<",
        ">",
        "</",
        "/>",
        "<p",
        "<li>",
        "</li>",
        "<ul>",
        "</ul>",
        "<ol>",
        "</ol>",
        "<b>",
        "</b>",
        "<pre>",
        "</pre>",
        "<br>",
        "<!--",
        "-->",
        "\"",
        "'",
        "=",
        " style=",
        "white-space:pre",
        "&",
        "&#",
        ";",
        "a",
        "é",
        "\n",
        " ",
        "<input type=checkbox>",
        "<h1>",
        "</h1>",
        "<h9>",
        "<td>",
        "<script>",
        "</script>",
        "<span data-type=mention data-id=1>",
        "\u{a0}",
    ];
    for _ in 0..20_000 {
        let count = random.below(30);
        let page: String = (0..count).map(|_| random.one_of(&parts)).collect();
        let text = RichText::from_html(&page);
        assert_eq!(
            runs(&RichText::from_html(&text.to_html())),
            runs(&text),
            "{page}"
        );
    }
}
