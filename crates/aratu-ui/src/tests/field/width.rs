//! How wide a field is that nobody gave a width, and where its lines break.

use crate::{Element, Headless, Node, Signal, column, element_ref, row, signal, text};
use crate::{text_area, text_input};

const WORDS: &str = "Low tide at six and high tide at noon";

fn beside_a_text(
    field: fn(Signal<String>) -> Element,
    width: Option<f32>,
) -> (Headless, [Node; 2]) {
    let nodes = [(); 2].map(|()| element_ref());
    let app = Headless::new(400.0, 400.0, 2.0, move || {
        let both = [text(WORDS), field(signal(WORDS.into()))];
        let both = both.into_iter().zip(nodes).map(|(element, node)| {
            let element = element.font_size(16.0).reference(node);
            row().child(match width {
                Some(width) => element.width(width),
                None => element,
            })
        });
        column().children(both)
    });
    (app, nodes.map(|node| node.node().expect("mounted")))
}

#[test]
fn a_field_is_as_large_as_a_text_with_the_same_words() {
    for (width, field) in [
        (None, text_input as fn(Signal<String>) -> Element),
        (None, text_area),
        (Some(120.0), text_area),
    ] {
        let (_app, nodes) = beside_a_text(field, width);
        let [text, field] = nodes.map(|node| node.frame().expect("it is there"));
        assert_eq!([field.w, field.h], [text.w, text.h], "{width:?}");
    }
}

#[test]
fn what_is_written_in_a_field_counts_before_it_is_drawn() {
    let words = signal(String::from("Tide"));
    let line = Node::new(row());
    let field = Node::new(text_input(words).font_size(16.0));
    line.append(field);
    let mut app = Headless::new(400.0, 200.0, 1.0, move || column().fill().node(line));
    let short = field.frame().expect("it is there").w;
    words.set("Tide pool".into());
    let long = field.frame().expect("it is there").w;
    assert!(short > 20.0 && long > 1.5 * short, "{short}, {long}");
    app.advance(0.1);
    assert_eq!(field.frame().map(|frame| frame.w), Some(long));
}
