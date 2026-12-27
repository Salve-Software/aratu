use aratu_shell::Preferences;

use crate::{
    Align, Element, Headless, Icon, Node, Rgba, Template, Weight, canvas, column, element_ref,
    icon, rich, row, signal, span, text, text_area, text_input,
};

const ARROW: Icon = Icon::new(
    "<svg viewBox='0 0 24 24' fill='none' stroke='#000' stroke-width='2'>
     <path d='M4 12h16m-6-6l6 6-6 6'/></svg>",
);

fn page() -> Element {
    let drawn = canvas(|canvas| {
        let width = canvas.measure_text("Drawn", 16.0)[0];
        canvas.text("Drawn", [0.0, 20.0], 16.0, Rgba::BLACK);
        canvas.text("after", [width, 20.0], 16.0, Rgba::BLACK);
    });
    column()
        .padding(8.0)
        .gap(4.0)
        .child(text("Heading").font_size(28.0).weight(Weight::SEMIBOLD))
        .child(text(
            "A text that takes more than one line, so that it wraps elsewhere",
        ))
        .child(rich([span("Two "), span("weights").bold()]))
        .child(row().child(icon(ARROW).font_size(24.0)).child(text("on")))
        .child(text_input(signal("written".to_owned())))
        .child(text_area(signal(String::new())).placeholder("Notes"))
        .child(drawn.width(200.0).height(30.0))
}

fn phone() -> Headless {
    Headless::new(200.0, 400.0, 2.0, page)
}

#[test]
fn texts_that_are_there_get_as_heavy_as_in_an_app_that_opens_so() {
    let mut app = phone();
    let plain = app.picture();
    app.set_bold_text(true);
    let bold = app.picture();
    assert_ne!(bold, plain);
    app.set_bold_text(false);
    assert_eq!(app.picture(), plain, "as they were");

    Headless::set_preferences(Preferences {
        added_weight: Preferences::BOLD_TEXT,
        ..Preferences::NONE
    });
    let opened = phone().picture();
    Headless::set_preferences(Preferences::NONE);
    assert_eq!(opened, bold);
}

#[test]
fn a_text_in_bold_letters_takes_the_room_of_a_bold_one() {
    let label = |weight| {
        let words = text("Harbor").font_size(20.0).weight(weight);
        column().align(Align::Start).child(words)
    };
    let width = |app: &Headless| app.find("Harbor").expect("the text").frame[2];
    let mut app = Headless::new(300.0, 100.0, 2.0, move || label(Weight::REGULAR));
    let plain = width(&app);
    app.set_bold_text(true);
    let bold = width(&app);
    assert!(bold > plain, "{bold} and {plain}");
    let written = Headless::new(300.0, 100.0, 2.0, move || label(Weight::SEMIBOLD));
    assert_eq!(width(&written), bold);
}

#[test]
fn a_copy_of_a_template_is_as_heavy_as_the_user_has_letters_by_then() {
    let all = element_ref();
    let list = move || column().align(Align::Start).reference(all);
    let mut app = Headless::new(300.0, 200.0, 1.0, list);
    let list: Node = all.node().expect("it is mounted");
    let template = Template::new(text("Harbor").font_size(20.0));
    let width = |app: &mut Headless| {
        let copy = template.copy();
        list.append(copy);
        app.settle();
        copy.frame().expect("it is there").w
    };
    let plain = width(&mut app);
    app.set_bold_text(true);
    let bold = width(&mut app);
    assert!(bold > plain, "{bold} and {plain}");
    app.set_bold_text(false);
    assert_eq!(width(&mut app), plain);
}
