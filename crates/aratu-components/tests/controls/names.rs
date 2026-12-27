use aratu_components::{progress_bar, slider, spinner, switch, wheel};
use aratu_ui::{Element, Phrase, column, safe_area, signal};

use crate::phone::{USUAL, open};

#[test]
fn a_control_without_a_name_says_what_it_is() {
    let app = open(USUAL, || {
        let children = [
            Element::from(switch(signal(true))),
            slider(signal(0.5)).into(),
            wheel(signal(0), 1, |_| String::new()).into(),
            spinner(),
            progress_bar(0.5),
        ];
        column().padding_edges(safe_area).children(children)
    });
    let expected = [
        Phrase::Switch,
        Phrase::Slider,
        Phrase::Wheel,
        Phrase::Loading,
        Phrase::Progress,
    ];
    assert_eq!(app.read(), expected.map(Phrase::text));
}

#[test]
fn a_control_says_the_name_that_it_was_given() {
    let app = open(USUAL, || {
        let children = [
            Element::from(switch(signal(true)).label("Wi-Fi")),
            slider(signal(0.5)).label("Volume").into(),
            wheel(signal(0), 1, |_| String::new()).label("Year").into(),
        ];
        column().padding_edges(safe_area).children(children)
    });
    assert_eq!(app.read(), ["Wi-Fi", "Volume", "Year"]);
}
