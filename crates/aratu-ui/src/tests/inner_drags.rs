use crate::{Element, Headless, InnerDrag, Signal, column, row, scroll, signal};

const SLOP: f32 = 10.0;
const ROOM: f32 = 100.0;

struct Shelf {
    app: Headless,
    raised: Signal<f32>,
    position: Signal<f64>,
    released: Signal<Option<f32>>,
}

fn rows(position: Signal<f64>) -> Element {
    let rows = (0..50).map(|_| row().height(40.0).shrink(0.0));
    scroll().children(rows).position(position).flex(1.0)
}

fn rise(raised: Signal<f32>, by: f32) -> f32 {
    let before = raised.get();
    raised.set((before + by).clamp(0.0, ROOM));
    raised.get() - before
}

impl Shelf {
    fn new(takes_speed: bool) -> Self {
        let (raised, position, released) = (signal(0.0), signal(0.0), signal(None));
        let app = Headless::new(300.0, 400.0, 1.0, move || {
            let take = move |drag| match drag {
                InnerDrag::Before(by) if by > 0.0 => rise(raised, by),
                InnerDrag::Left(by) if by < 0.0 => rise(raised, by),
                InnerDrag::Released(speed) => {
                    released.set(Some(speed));
                    if takes_speed { speed } else { 0.0 }
                }
                _ => 0.0,
            };
            column().fill().child(rows(position)).on_inner_drag(take)
        });
        Self {
            app,
            raised,
            position,
            released,
        }
    }

    fn state(&self) -> (f32, f64) {
        (self.raised.get(), self.position.get())
    }
}

fn begin(app: &mut Headless, from: f32, to: f32) {
    app.press([150.0, from]);
    app.move_finger([150.0, from + SLOP.copysign(to - from)], 0.01);
    app.move_finger([150.0, to], 0.2);
}

#[test]
fn what_is_around_a_list_takes_a_drag_first_and_what_is_left_of_it() {
    let mut shelf = Shelf::new(true);
    begin(&mut shelf.app, 390.0, 390.0 - SLOP - 60.0);
    assert_eq!(shelf.state(), (60.0, 0.0), "the list has not moved");
    shelf.app.move_finger([150.0, 390.0 - SLOP - 150.0], 0.2);
    assert_eq!(shelf.state(), (100.0, 50.0));
    shelf.app.move_finger([150.0, 390.0 - SLOP - 80.0], 0.2);
    assert_eq!(shelf.state(), (80.0, 0.0), "back by the same way");
    shelf.app.move_finger([150.0, 390.0 - SLOP - 130.0], 0.2);
    assert_eq!(shelf.state(), (100.0, 30.0));
    shelf.app.lift();
}

#[test]
fn a_drag_that_a_list_cannot_follow_is_for_what_is_around() {
    let mut shelf = Shelf::new(true);
    shelf.raised.set(ROOM);
    begin(&mut shelf.app, 100.0, 100.0 + SLOP + 40.0);
    assert_eq!(shelf.state(), (60.0, 0.0), "the list is at its start");
    shelf.app.move_finger([150.0, 100.0 + SLOP - 30.0], 0.2);
    assert_eq!(shelf.state(), (100.0, 30.0), "and scrolls in the same drag");
    shelf.app.lift();
}

#[test]
fn the_speed_of_the_finger_is_for_the_one_that_takes_it() {
    for takes_speed in [true, false] {
        let mut shelf = Shelf::new(takes_speed);
        shelf.app.drag([150.0, 390.0], [150.0, 190.0], 0.1);
        let speed = shelf.released.get().expect("it was told");
        assert!((1_500.0..2_500.0).contains(&speed), "{speed}");
        let before = shelf.position.get();
        shelf.app.settle();
        assert_eq!(shelf.position.get() == before, takes_speed);
    }
}

#[test]
fn a_cancelled_drag_is_told_with_no_speed() {
    let mut shelf = Shelf::new(true);
    shelf.app.press([150.0, 390.0]);
    shelf.app.move_finger([150.0, 300.0], 0.05);
    crate::host::gestures::pointer_cancel(1.0);
    assert_eq!(shelf.released.get(), Some(0.0));
}

#[test]
fn the_outermost_takes_first_and_the_innermost_what_is_left() {
    let (inner, outer, position) = (signal(0.0), signal(0.0), signal(0.0));
    let taker = move |raised: Signal<f32>| {
        move |drag| match drag {
            InnerDrag::Before(by) if by > 0.0 => rise(raised, by),
            InnerDrag::Left(by) if by < 0.0 => rise(raised, by),
            _ => 0.0,
        }
    };
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let inside = column().flex(1.0).child(rows(position));
        let inside = inside.on_inner_drag(taker(inner));
        column().fill().child(inside).on_inner_drag(taker(outer))
    });
    begin(&mut app, 390.0, 390.0 - SLOP - 130.0);
    assert_eq!((outer.get(), inner.get()), (100.0, 30.0));
    app.move_finger([150.0, 390.0 - SLOP - 80.0], 0.2);
    assert_eq!((outer.get(), inner.get()), (80.0, 0.0));
    app.lift();
    assert_eq!(position.get(), 0.0);
}

#[test]
fn what_nobody_takes_pulls_an_elastic_list() {
    let position = signal(0.0);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let rows = rows(position).overscroll(true);
        column().fill().child(rows).on_inner_drag(|_| 0.0)
    });
    let top = |app: &Headless| {
        let scene = app.scene();
        let layers = scene.order().iter().map(|layer| scene[*layer].offset()[1]);
        layers.fold(f32::MIN, f32::max)
    };
    begin(&mut app, 100.0, 100.0 + SLOP + 80.0);
    let pulled = top(&app);
    assert!((20.0..60.0).contains(&pulled), "{pulled}");
    app.move_finger([150.0, 100.0 + SLOP - 40.0], 0.2);
    assert_eq!(position.get(), 40.0);
    app.lift();
}
