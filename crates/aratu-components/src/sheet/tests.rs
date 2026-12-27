mod stacked;

use aratu_ui::{Config, Headless, Node, element_ref, list, run, signal, text};

use super::*;

fn app(is_open: Signal<bool>) -> Headless {
    Headless::new(400.0, 800.0, 1.0, move || {
        let content = || column().height(200.0).child(text("Options"));
        column()
            .fill()
            .child(text("App"))
            .child(sheet(is_open, content))
    })
}

#[test]
fn a_sheet_opens_at_the_bottom_and_hides_the_rest_from_readers() {
    let is_open = signal(false);
    let mut app = app(is_open);
    assert_eq!(app.read(), ["App"]);
    is_open.set(true);
    app.settle();
    assert_eq!(app.read(), ["Options"]);
    let [_, y, ..] = app.find("Options").expect("the content").frame;
    assert!((y - 580.0).abs() < 1.0, "{y}");
}

#[test]
fn a_sheet_opens_after_an_app_that_ended_with_one_open() {
    let run = || {
        run(Config::default(), || {
            let is_open = signal(false);
            let content = || column().height(200.0).child(text("Options"));
            let open = text("Open").on_tap(move || is_open.set(true));
            let page = column().fill().padding(80.0).child(open);
            page.child(sheet(is_open, content).look(SheetLook::FLOATING))
        })
    };
    let mut app = Headless::launch(run);
    for _ in 0..2 {
        app.tap("Open");
        app.settle();
        assert_eq!(app.read(), ["Options"]);
        app.restart(run);
    }
}

#[test]
fn a_tap_outside_a_drag_and_going_back_close_it() {
    let is_open = signal(false);
    let mut app = app(is_open);
    let closers: [fn(&mut Headless); 3] = [
        |app| app.tap_at(200.0, 100.0),
        |app| app.drag([200.0, 600.0], [200.0, 760.0], 0.2),
        |app| assert!(app.go_back()),
    ];
    for close in closers {
        is_open.set(true);
        app.settle();
        close(&mut app);
        assert!(!is_open.get());
        app.settle();
        assert_eq!(app.read(), ["App"]);
    }
}

#[test]
fn a_short_drag_leaves_it_open() {
    let is_open = signal(true);
    let mut app = app(is_open);
    app.settle();
    app.drag([200.0, 600.0], [200.0, 640.0], 0.5);
    app.settle();
    assert!(is_open.get());
    assert_eq!(app.read(), ["Options"]);
}

#[test]
fn an_open_sheet_ends_with_the_nodes_around_it() {
    let around = element_ref();
    let mut app = Headless::new(400.0, 800.0, 1.0, move || column().reference(around));
    let around = around.node().expect("it is mounted");
    let open_two = || {
        [0.5, 1.0].map(|part| {
            let sheet = Node::build(move || {
                let content = || column().child(text("Options"));
                let sheet = sheet(signal(true), content).look(SheetLook::FLOATING);
                sheet.stops([part]).into()
            });
            around.append(sheet);
            sheet
        })
    };
    let [under, over] = open_two();
    app.settle();
    under.remove();
    app.settle();
    over.remove();
    let sheets = open_two();
    app.settle();
    assert_eq!(app.read(), ["Options"]);
    sheets.into_iter().for_each(Node::remove);
    app.settle();
    assert!(app.read().is_empty());
}

#[test]
fn a_sheet_that_is_grabbed_on_its_way_goes_with_the_finger() {
    let is_open = signal(false);
    let mut app = app(is_open);
    is_open.set(true);
    app.advance(0.12);
    let top = |app: &Headless| app.find("Options").expect("the content").frame[1];
    let before = top(&app);
    assert!(before > 600.0, "it is on its way: {before}");
    app.drag([200.0, 780.0], [200.0, 768.0], 0.02);
    let held = top(&app);
    assert!((held - before).abs() < 30.0, "from {before} to {held}");
}

const WHOLE: f32 = 788.0;

struct Map {
    app: Headless,
    is_open: Signal<bool>,
    stop: Signal<usize>,
    position: Signal<f64>,
}

impl Map {
    fn new(stops: &'static [f32]) -> Self {
        let (is_open, stop, position) = (signal(true), signal(0), signal(0.0));
        let content = move || {
            let place = |index: Signal<usize>| text(move || format!("Place {}", index.get()));
            let places = list(100, 40.0, place).position(position).flex(1.0);
            let title = text("Nearby").accessibility_label("Nearby");
            column()
                .child(title)
                .child(places)
                .child(text("Add a place"))
        };
        let app = Headless::new(400.0, 800.0, 1.0, move || {
            let sheet = sheet(is_open, content).stops(stops).at_stop(stop);
            column().fill().child(sheet)
        });
        let mut map = Self {
            app,
            is_open,
            stop,
            position,
        };
        map.app.settle();
        map
    }

    fn top_of(&self, label: &str) -> f32 {
        self.app.find(label).expect(label).frame[1]
    }

    fn height(&self) -> f32 {
        800.0 - self.top_of("Nearby") + 22.0
    }

    fn drag(&mut self, from: f32, by: f32) {
        self.app.drag([200.0, from], [200.0, from + by], 1.0);
        self.app.settle();
    }
}

fn is_near(one: f32, other: f32) -> bool {
    (one - other).abs() < 1.0
}

#[test]
fn a_sheet_with_stops_opens_at_the_first_and_shows_all_of_its_content_there() {
    let mut map = Map::new(&[0.5, 1.0]);
    assert!(is_near(map.height(), WHOLE * 0.5), "{}", map.height());
    let last = map.app.find("Add a place").expect("the last line").frame;
    assert!(is_near(last[1] + last[3], 780.0), "{last:?}");

    map.stop.set(1);
    map.app.settle();
    assert!(is_near(map.height(), WHOLE), "{}", map.height());
    let last = map.app.find("Add a place").expect("the last line").frame;
    assert!(is_near(last[1] + last[3], 780.0), "{last:?}");
}

#[test]
fn a_drag_on_its_handle_takes_it_to_the_nearest_stop() {
    let mut map = Map::new(&[0.3, 0.6, 1.0]);
    let handle = |map: &Map| map.top_of("Nearby") - 11.0;
    for (by, stop) in [(-200.0, 1), (-40.0, 1), (-250.0, 2), (330.0, 1)] {
        map.drag(handle(&map), by);
        assert_eq!(map.stop.get(), stop, "after a drag by {by}");
        let expected = WHOLE * [0.3, 0.6, 1.0][stop];
        assert!(
            is_near(map.height(), expected),
            "{} at {stop}",
            map.height()
        );
    }
    map.drag(handle(&map), 600.0);
    assert!(!map.is_open.get());
    assert!(map.app.find("Nearby").is_none());
}

#[test]
fn a_list_inside_raises_the_sheet_before_it_scrolls() {
    let mut map = Map::new(&[0.5, 1.0]);
    map.app.press([200.0, 700.0]);
    map.app.move_finger([200.0, 690.0], 0.01);
    map.app.move_finger([200.0, 590.0], 0.2);
    assert!(
        is_near(map.height(), WHOLE * 0.5 + 100.0),
        "{}",
        map.height()
    );
    assert_eq!(map.position.get(), 0.0);
    map.app
        .move_finger([200.0, 690.0 - WHOLE * 0.5 - 120.0], 0.3);
    assert!(is_near(map.height(), WHOLE), "{}", map.height());
    assert!(is_near(map.position.get() as f32, 120.0));
    map.app
        .move_finger([200.0, 690.0 - WHOLE * 0.5 + 50.0], 0.2);
    assert_eq!(map.position.get(), 0.0);
    assert!(is_near(map.height(), WHOLE - 50.0), "{}", map.height());
    map.app.advance(0.2);
    map.app.lift();
    map.app.settle();
    assert_eq!(map.stop.get(), 1);
}

#[test]
fn a_list_that_is_thrown_at_the_highest_stop_goes_on_by_itself() {
    let mut map = Map::new(&[0.5, 1.0]);
    map.stop.set(1);
    map.app.settle();
    map.app.drag([200.0, 700.0], [200.0, 500.0], 0.1);
    let before = map.position.get();
    map.app.settle();
    assert!(map.position.get() > before + 100.0);
    assert!(is_near(map.height(), WHOLE));
}

#[test]
fn a_list_at_its_start_takes_the_sheet_down_with_the_finger() {
    let is_open = signal(true);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let line = |index: Signal<usize>| text(move || format!("Line {}", index.get()));
        let lines = move || list(100, 40.0, line).height(400.0);
        column().fill().child(sheet(is_open, lines))
    });
    app.settle();
    app.press([200.0, 500.0]);
    app.move_finger([200.0, 510.0], 0.01);
    let before = app.find("Line 0").expect("a line").frame[1];
    app.move_finger([200.0, 610.0], 0.2);
    let after = app.find("Line 0").expect("a line").frame[1];
    assert!(is_near(after - before, 100.0), "from {before} to {after}");
    app.move_finger([200.0, 790.0], 0.2);
    app.lift();
    app.settle();
    assert!(!is_open.get());
}

#[test]
fn a_sheet_that_its_content_closes_gives_way_a_little() {
    let is_open = signal(true);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let content = || column().child(text("Accept the terms"));
        let sheet = sheet(is_open, content).stops([0.5]).not_dismissible();
        column().fill().child(sheet)
    });
    app.settle();
    let top = |app: &Headless| app.find("Accept the terms").expect("the content").frame[1];
    let before = top(&app);
    app.press([200.0, before]);
    app.move_finger([200.0, before + 210.0], 0.2);
    let by = top(&app) - before;
    assert!((5.0..40.0).contains(&by), "{by}");
    app.lift();
    app.settle();
    assert!(is_open.get() && is_near(top(&app), before));
}

#[test]
#[should_panic(expected = "the stops of a sheet go up")]
fn stops_go_up() {
    let _ = sheet(signal(true), column).stops([0.9, 0.4]);
}

#[test]
fn a_list_goes_on_to_the_edges_that_a_sheet_leaves_to_it() {
    for (is_edged, bottom) in [(false, 780.0), (true, 800.0)] {
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let line = |_: Signal<usize>| row().accessibility_label("Line");
            let lines = move || list(100, 40.0, line);
            let mut sheet = sheet(signal(true), lines).stops([0.5]);
            if is_edged {
                sheet = sheet.edge_to_edge();
            }
            column().fill().child(sheet)
        });
        app.settle();
        let ends = app
            .elements()
            .into_iter()
            .map(|line| line.frame[1] + line.frame[3]);
        let last = ends.fold(0.0, f32::max);
        assert!(is_near(last, bottom), "{last}");
    }
}

fn floating(stops: &'static [f32]) -> (Headless, Signal<usize>) {
    let stop = signal(0);
    let app = Headless::new(400.0, 800.0, 1.0, move || {
        let content = || {
            let first = row().height(40.0).accessibility_label("First");
            let line = |_: Signal<usize>| row();
            let lines = list(100, 40.0, line).flex(1.0);
            let last = row().height(20.0).accessibility_label("Last");
            column().child(first).child(lines).child(last)
        };
        let sheet = sheet(signal(true), content).edge_to_edge();
        let sheet = sheet.stops(stops).at_stop(stop);
        column().fill().child(sheet.look(SheetLook::FLOATING))
    });
    (app, stop)
}

fn ends(app: &Headless) -> [[f32; 2]; 2] {
    let frame = |label| app.find(label).expect("a line").frame;
    let ([left, top, width, _], [_, low, _, height]) = (frame("First"), frame("Last"));
    [[left, left + width], [top, low + height]]
}

#[test]
fn a_floating_sheet_is_smaller_below_its_whole_height_and_goes_to_the_edges_there() {
    let (mut app, stop) = floating(&[0.5, 1.0]);
    app.settle();
    let [[left, right], [top, bottom]] = ends(&app);
    assert!(
        is_near(left, 8.0) && is_near(right, 392.0),
        "{left} {right}"
    );
    let height = 400.0 * 384.0 / 400.0;
    assert!(
        is_near(bottom, 792.0) && is_near(top, 792.0 - height),
        "{top} {bottom}"
    );

    stop.set(1);
    app.settle();
    assert_eq!(ends(&app), [[0.0, 400.0], [0.0, 800.0]]);
}

#[test]
fn the_corners_at_the_bottom_of_a_floating_sheet_are_rounder() {
    let (mut app, _) = floating(&[0.5, 1.0]);
    app.settle();
    let layers = app.scene().layers().iter();
    let boxes = layers.flat_map(|layer| layer.quads.styles());
    let radii: Vec<_> = boxes.map(|style| style.radii().to_array()).collect();
    assert!(radii.contains(&[38.0, 38.0, 54.0, 54.0]), "{radii:?}");
    let layers = app.scene().layers().iter();
    let mut clips = layers.filter_map(|layer| layer.placement().clip);
    let is_so = |radius: f32| is_near(radius, 54.0 * 0.96);
    assert!(clips.any(|clip| clip.round_corners().any(|corner| is_so(corner.radius))));
}

#[test]
fn what_is_in_a_floating_sheet_never_goes_under_the_window() {
    let (mut app, stop) = floating(&[0.5, 1.0]);
    app.settle();
    for wanted in [1, 0] {
        stop.set(wanted);
        for _ in 0..60 {
            app.advance(1.0 / 120.0);
            let [[left, _], [_, bottom]] = ends(&app);
            assert!((799.0 - left..801.0).contains(&bottom), "{bottom}, {left}");
        }
    }
}

// Drags the sheet by its first line, or by the list in it, and tells its top at each place.
fn follow(stop: usize, below_top: f32, places: &[f32]) {
    let (mut app, stops) = floating(&[0.5, 1.0]);
    stops.set(stop);
    app.settle();
    let [_, [top, _]] = ends(&app);
    let slop = 10.0_f32.copysign(places[0]);
    app.press([200.0, top + below_top]);
    app.move_finger([200.0, top + below_top + slop], 0.02);
    for by in places {
        app.move_finger([200.0, top + below_top + slop + by], 0.1);
        let [[left, right], [now, _]] = ends(&app);
        let expected = (top + by).max(0.0);
        assert!(is_near(now, expected), "{now} for {expected}, from {stop}");
        assert!(is_near(left + right, 400.0) && (-0.1..8.1).contains(&left));
    }
    app.lift();
}

#[test]
fn the_top_of_a_floating_sheet_stays_under_the_finger_all_the_way() {
    follow(0, 20.0, &[-40.0, -120.0, -200.0, -380.0, 30.0, 250.0]);
    follow(1, 20.0, &[40.0, 150.0, 400.0, 10.0, 600.0]);
    follow(0, 200.0, &[-40.0, -120.0, -200.0, -380.0]);
    follow(1, 200.0, &[40.0, 150.0, 400.0, 500.0]);
}

#[test]
fn a_floating_sheet_that_closes_leaves_nothing_in_the_window() {
    let is_open = signal(true);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let content = || row().height(100.0).accessibility_label("Content");
        let sheet = sheet(is_open, content).look(SheetLook::FLOATING);
        column().fill().child(sheet)
    });
    app.settle();
    let [_, _, _, height] = app.find("Content").expect("the content").frame;
    assert!(is_near(height, 96.0), "{height}");
    is_open.set(false);
    let mut lowest = 0.0_f32;
    while let Some(content) = app.find("Content") {
        lowest = lowest.max(content.frame[1]);
        app.advance(1.0 / 120.0);
    }
    assert!(lowest > 795.0, "{lowest}");
}

#[test]
fn a_sheet_has_the_color_and_the_scrim_it_is_given() {
    let color = signal(Rgba::rgb(10, 20, 30));
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let content = || row().height(100.0);
        let look = SheetLook {
            scrim: Rgba::new(1, 2, 3, 70),
            ..SheetLook::default()
        };
        let sheet = sheet(signal(true), content).look(look).background(color);
        column().fill().child(sheet)
    });
    let shown = |app: &mut Headless| {
        app.settle();
        let layers = app.scene().layers().iter();
        let fills = layers.flat_map(|layer| layer.quads.styles().iter().map(|quad| quad.fill));
        fills.collect::<Vec<_>>()
    };
    let fills = shown(&mut app);
    assert!(fills.contains(&Rgba::rgb(10, 20, 30)) && fills.contains(&Rgba::new(1, 2, 3, 70)));
    color.set(Rgba::rgb(40, 50, 60));
    assert!(shown(&mut app).contains(&Rgba::rgb(40, 50, 60)));
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_sheet_of_glass_gets_its_color_at_its_whole_height() {
    let stop = signal(0);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let sheet = sheet(signal(true), || row().fill()).stops([0.5, 1.0]);
        let sheet = sheet.look(SheetLook::FLOATING).at_stop(stop);
        let sheet = sheet
            .background(Rgba::rgb(10, 20, 30))
            .material(Material::GLASS);
        column().fill().child(sheet)
    });
    let opacity = |app: &mut Headless| {
        app.settle();
        let layers = app.scene().layers();
        assert_eq!(
            layers
                .iter()
                .filter(|layer| layer.native_view().is_some())
                .count(),
            1
        );
        let fills = layers
            .iter()
            .flat_map(|layer| layer.quads.styles().iter().map(|quad| quad.fill.0));
        let own = fills.filter(|[red, green, blue, _]| [*red, *green, *blue] == [10, 20, 30]);
        own.map(|[.., alpha]| alpha).max()
    };
    assert_eq!(opacity(&mut app), Some(0));
    stop.set(1);
    assert_eq!(opacity(&mut app), Some(255));
}
