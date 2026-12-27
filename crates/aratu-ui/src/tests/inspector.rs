use crate::{Config, Headless, Signal, column, inspect, list, row, run, scroll, signal, text};

fn kinds_at(x: f32, y: f32) -> Vec<&'static str> {
    inspect(x, y).iter().map(|found| found.kind).collect()
}

#[test]
fn an_element_that_only_clips_is_not_one_that_scrolls() {
    let _app = Headless::new(400.0, 400.0, 1.0, || {
        let cut = row().size(200.0, 100.0).clip().child(text("Tide"));
        let page = scroll().size(200.0, 100.0).child(text("Waves"));
        column().child(cut).child(page)
    });
    assert_eq!(kinds_at(5.0, 5.0), ["column", "row", "text"]);
    assert_eq!(kinds_at(5.0, 105.0), ["column", "scroll", "text"]);
}

#[test]
fn the_content_of_a_list_is_where_it_is_however_far_it_scrolled() {
    let position = signal(0.0);
    let line = |index: Signal<usize>| text(move || format!("Line {}", index.get()));
    let rows = move || list(10_000, 50.0, line).fill().position(position);
    let mut app = Headless::launch(move || run(Config::default(), rows));
    for scrolled in [0.0, 1_000.0, 100_000.0, 400_000.0] {
        position.set(scrolled);
        app.settle();
        let path = inspect(100.0, 420.0);
        let [_list, content, line] = &path[..] else {
            panic!("a list, its content and a line: {path:?}");
        };
        assert_eq!(f64::from(content.frame.y), -scrolled);
        assert_eq!(content.frame.h, 500_000.0);
        let number = (scrolled + 420.0) as usize / 50;
        assert_eq!(line.text, format!("Line {number}"));
        assert_eq!(f64::from(line.frame.y), (number * 50) as f64 - scrolled);
    }
}
