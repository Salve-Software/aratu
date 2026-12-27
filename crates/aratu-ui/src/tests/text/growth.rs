use crate::{
    Align, Element, Headless, Icon, Template, column, element_ref, icon, row, signal, text,
    text_area,
};

fn screen(build: impl Fn() -> Element + 'static) -> Headless {
    let page = move || column().fill().align(Align::Start).child(build());
    Headless::new(300.0, 400.0, 1.0, page)
}

fn height(app: &Headless, name: &str) -> f32 {
    app.find(name).expect("it is there").frame[3]
}

fn heights_at(app: &mut Headless, scales: [f32; 4], name: &str) -> [f32; 4] {
    scales.map(|scale| {
        app.set_text_scale(scale);
        app.settle();
        height(app, name)
    })
}

#[test]
fn a_text_with_a_bound_follows_the_user_up_to_it() {
    let line = |words| text(words).font_size(20.0).line_height(20.0);
    let mut app = screen(move || {
        let bounded = line("bounded").max_text_scale(1.5);
        let fixed = line("fixed").max_text_scale(1.0);
        column().child(line("free")).child(bounded).child(fixed)
    });
    let scales = [1.0, 1.25, 3.0, 0.5];
    assert_eq!(
        heights_at(&mut app, scales, "free"),
        [20.0, 25.0, 60.0, 10.0]
    );
    assert_eq!(
        heights_at(&mut app, scales, "bounded"),
        [20.0, 25.0, 30.0, 10.0]
    );
    assert_eq!(
        heights_at(&mut app, scales, "fixed"),
        [20.0, 20.0, 20.0, 10.0]
    );
}

#[test]
fn an_icon_and_a_text_that_come_later_keep_to_their_bounds_too() {
    let is_there = signal(false);
    let mut app = screen(move || {
        crate::show(is_there, || {
            let words = text("later").line_height(20.0).max_text_scale(1.2);
            let drawn = icon(Icon::new("")).font_size(20.0).max_text_scale(1.3);
            column()
                .child(words)
                .child(drawn.accessibility_label("icon"))
        })
    });
    app.set_text_scale(2.0);
    is_there.set(true);
    app.settle();
    assert_eq!((height(&app, "later"), height(&app, "icon")), (24.0, 26.0));
}

#[test]
fn a_field_with_a_bound_has_room_for_its_lines() {
    let note = signal(String::new());
    let mut app = screen(move || {
        let area = text_area(note).line_height(20.0).min_lines(2);
        let area = area.max_text_scale(1.5).width(200.0);
        area.accessibility_label("Note")
    });
    app.set_text_scale(2.0);
    app.settle();
    assert_eq!(height(&app, "Note"), 60.0);
    app.tap("Note");
    app.type_text("1\n2\n3");
    app.settle();
    assert_eq!(height(&app, "Note"), 90.0);
}

#[test]
fn a_copy_of_a_template_has_the_bound_of_its_text() {
    let list = element_ref();
    let mut app = screen(move || column().reference(list));
    let words = text("a crab").line_height(20.0).max_text_scale(1.5);
    let line = Template::new(row().child(words));
    app.set_text_scale(2.0);
    let copy = line.copy();
    list.node().expect("a list").append(copy);
    app.settle();
    assert_eq!(copy.frame().expect("it is there").h, 30.0);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "`max_text_scale(0.8)` would have the element made at crates/")]
fn a_bound_makes_no_text_smaller_than_it_is_written() {
    let _ = text("a crab").max_text_scale(0.8);
}
