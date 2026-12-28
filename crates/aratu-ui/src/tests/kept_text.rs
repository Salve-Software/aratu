use std::cell::Cell;
use std::rc::Rc;

use aratu_shell::AccessAction;
use aratu_text::{LineLook, LineMark, Span, StyledLine};

use crate::kept_text::{Boxes, Composition, KeptBox, KeptLink, kept_text};
use crate::{Headless, column, host, scroll};

const LINES: usize = 400;

fn words_of(line: usize) -> String {
    format!("Line {line}")
}

struct Taps {
    box_of: Cell<Option<usize>>,
    link: Cell<Option<usize>>,
}

impl Boxes for Taps {
    fn all(&self) -> Vec<KeptBox> {
        let mut start = 0;
        let lines = (0..LINES).map(|line| {
            let letters = start..start + words_of(line).len();
            start = letters.end + 1;
            KeptBox {
                line,
                letters,
                is_checked: line.is_multiple_of(2),
            }
        });
        lines.collect()
    }

    fn tap(&self, line: usize) {
        self.box_of.set(Some(line));
    }
}

fn styled(line: usize) -> StyledLine {
    StyledLine {
        text: words_of(line),
        spans: Vec::new(),
        look: LineLook {
            indent: 2.0,
            mark: Some(LineMark {
                letters: "o".into(),
                look: Span::default(),
                scale: 1.0,
                takes_taps: true,
            }),
            ..LineLook::default()
        },
    }
}

fn composition(taps: &Rc<Taps>) -> Composition {
    let link_to = |line: usize| {
        let taps = Rc::clone(taps);
        KeptLink::new(move || taps.link.set(Some(line)))
    };
    let boxes: Rc<dyn Boxes> = Rc::clone(taps) as _;
    let letters = boxes
        .all()
        .into_iter()
        .map(|it| (it.letters, link_to(it.line)));
    Composition {
        text: (0..LINES).map(words_of).collect::<Vec<_>>().join("\n"),
        links: letters.collect(),
        boxes: Some(boxes),
        objects: Vec::new(),
        show: Box::new(|text, paragraph, _| {
            text.set_lines(
                paragraph,
                0..paragraph.styled_lines(),
                (0..LINES).map(styled).collect(),
            );
        }),
    }
}

// Those of a long text share the numbers that a reader knows them by.
#[test]
fn a_reader_reaches_each_box_and_link_of_a_long_text() {
    let taps = Rc::new(Taps {
        box_of: Cell::new(None),
        link: Cell::new(None),
    });
    let told = Rc::clone(&taps);
    let mut app = Headless::new(360.0, 600.0, 1.0, move || {
        column()
            .fill()
            .child(scroll().child(kept_text(move || composition(&told))))
    });
    let mut seen = 0;
    for _ in 0..12 {
        for element in app.elements() {
            let Some(line) = element
                .label
                .strip_prefix("Line ")
                .filter(|it| it.len() < 4)
            else {
                continue;
            };
            let line: usize = line.parse().expect("a number");
            host::access::perform(element.id, AccessAction::Activate);
            let told = match element.state.checked {
                Some(is_checked) => {
                    assert_eq!(is_checked, line.is_multiple_of(2));
                    taps.box_of.take()
                }
                None => taps.link.take(),
            };
            assert_eq!(told, Some(line));
            seen = seen.max(line);
        }
        app.drag([180.0, 500.0], [180.0, 50.0], 0.05);
        app.settle();
    }
    assert!(seen > 254, "as far as {seen}");
}
