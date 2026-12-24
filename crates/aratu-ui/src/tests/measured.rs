use crate::{Element, Headless, column, effect, list, row, signal, text};

#[test]
fn a_signal_tells_the_size_that_the_layout_gives() {
    let (size, width, tellings) = (signal([0.0; 2]), signal(100.0), signal(0));
    let mut app = Headless::new(400.0, 300.0, 2.0, move || {
        effect(move || {
            size.get();
            tellings.update(|count| *count += 1);
        });
        let side = row().width(move || width.get());
        let rest = row().flex(1.0).measure(size);
        row().fill().child(side).child(rest)
    });
    assert_eq!((size.get(), tellings.get()), ([300.0, 300.0], 2));
    app.advance(0.1);
    assert_eq!(tellings.get(), 2, "nothing changed");
    width.set(150.0);
    app.settle();
    assert_eq!((size.get(), tellings.get()), ([250.0, 300.0], 3));
}

#[test]
fn what_depends_on_the_size_is_there_in_the_same_frame() {
    let app = Headless::new(400.0, 300.0, 2.0, || {
        let size = signal([0.0; 2]);
        let words = text(move || format!("{:?}", size.get()));
        column().fill().padding(20.0).measure(size).child(words)
    });
    assert_eq!(app.read(), ["[400.0, 300.0]"]);
}

#[test]
fn an_element_that_is_hidden_has_no_size_and_one_that_left_tells_nothing() {
    let (size, is_hidden, count) = (signal([0.0; 2]), signal(false), signal(1_usize));
    let mut app = Headless::new(400.0, 300.0, 2.0, move || {
        let measured = move || row().height(40.0).measure(size);
        let hidden = move || is_hidden.get();
        let item = move |_: usize| -> Element { measured().hidden(hidden) };
        column()
            .fill()
            .each(move || (0..count.get()).collect(), |at| *at, item)
    });
    assert_eq!(size.get(), [400.0, 40.0]);
    is_hidden.set(true);
    app.settle();
    assert_eq!(size.get(), [0.0, 0.0]);
    is_hidden.set(false);
    app.settle();
    count.set(0);
    app.settle();
    size.set([1.0, 1.0]);
    app.advance(0.1);
    assert_eq!(size.get(), [1.0, 1.0]);
}

#[test]
fn a_row_that_a_list_uses_again_keeps_telling() {
    let tallest = signal(0.0_f32);
    let mut app = Headless::new(400.0, 300.0, 1.0, move || {
        list(100, 50.0, move |_| {
            let size = signal([0.0; 2]);
            effect(move || tallest.update(|most| *most = most.max(size.get()[1])));
            row().fill().measure(size)
        })
    });
    app.drag([200.0, 250.0], [200.0, 20.0], 0.3);
    app.settle();
    assert_eq!(tallest.get(), 50.0);
}
