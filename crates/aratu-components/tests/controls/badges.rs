use aratu_components::{Badge, avatar, badge, badge_dot, icon_button, list_row, theme};
use aratu_ui::images::blank;
use aratu_ui::{
    Appearance, Element, Headless, Icon, ImageSource, Rgba, Signal, column, icon, memo, row,
    safe_area, scroll, signal, text,
};

use crate::Done;
use crate::ink::{bounds, contrast, frame, middle, pixel_at};
use crate::phone::{SMALL, USUAL, enlarge, open};

const BELL: Icon =
    Icon::new(r##"<svg viewBox="0 0 24 24" fill="#000"><path d="M4 4H20V20H4Z"/></svg>"##);

fn page(children: Vec<Element>) -> Element {
    column()
        .padding_edges(safe_area)
        .child(column().padding(16.0).gap(16.0).children(children))
}

fn red(app: &mut Headless) -> Option<[f32; 4]> {
    let danger = theme::danger().0;
    bounds(app, [0.0, 0.0, 390.0, 400.0], |pixel| pixel == danger)
}

fn with_bell(count: Signal<usize>, done: Done) -> Headless {
    open(USUAL, move || {
        let bell = icon_button(BELL, "Notifications", done.tell("opened"));
        page(vec![row().child(badge(count).on(bell))])
    })
}

#[test]
fn a_badge_comes_and_goes_with_its_count() {
    let count = signal(0);
    let mut app = with_bell(count, Done::new());
    assert_eq!(red(&mut app), None);
    let value = |app: &Headless| app.find("Notifications").expect("the button").value;
    assert_eq!(value(&app), "");

    count.set(3);
    app.settle();
    assert_eq!(value(&app), "3");
    let small = red(&mut app).expect("the badge");
    assert!(
        (small[2] - 18.0).abs() <= 0.7 && (small[3] - 18.0).abs() <= 0.7,
        "{small:?}"
    );
    count.set(120);
    app.settle();
    let wide = red(&mut app).expect("the badge");
    assert!(wide[2] > small[2] + 5.0 && value(&app) == "120");

    count.set(0);
    app.settle();
    assert_eq!((red(&mut app), value(&app)), (None, String::new()));
}

#[test]
fn a_badge_is_at_the_corner_of_the_icon_and_takes_no_taps() {
    let done = Done::new();
    let mut app = with_bell(signal(3), done);
    let button = frame(&app, "Notifications");
    let spot = middle(red(&mut app).expect("the badge"));
    let from_corner = [button[0] + 34.0 - spot[0], button[1] + 10.0 - spot[1]];
    assert!(
        from_corner.iter().all(|away| away.abs() <= 6.0),
        "{from_corner:?}"
    );
    app.tap_at(spot[0], spot[1]);
    assert_eq!(done.get(), ["opened"]);
    assert_eq!(app.read(), ["Notifications"], "it is read once");
}

#[test]
fn a_badge_is_whole_at_the_edge_of_the_window() {
    for scale in [1.0, 2.0] {
        let mut app = open(SMALL, || {
            let bell = icon_button(BELL, "Notifications", || {});
            let bar = row().child(column().flex(1.0)).child(badge(120).on(bell));
            column().padding_edges(safe_area).padding(0.0).child(bar)
        });
        enlarge(&mut app, scale);
        app.settle();
        let [x, y, width, height] = red(&mut app).expect("the badge");
        assert!(x + width <= 320.0 && y >= 0.0, "{x}, {y} and {width} wide");
        let corner = [x + width - 1.0, y + 1.0];
        assert_ne!(pixel_at(&mut app, corner), theme::danger().0, "it is cut");
        assert!(height <= 18.0 * 1.3 + 0.7, "{height} tall over the icon");
    }
}

#[test]
fn a_badge_that_leaves_keeps_its_words() {
    let count = signal(120);
    let mut app = open(USUAL, move || {
        let bell = badge(count).on(icon_button(BELL, "Notifications", || {}));
        let line = row().padding(16.0).child(bell);
        column()
            .padding_edges(safe_area)
            .child(scroll().flex(1.0).child(line))
    });
    let [x, y, width, height] = red(&mut app).expect("the badge");
    let inside = [x + width / 4.0, y + height / 4.0, width / 2.0, height / 2.0];
    count.set(0);
    app.advance(0.05);
    let contrast = contrast(&mut app, inside);
    assert!(contrast >= 1.5, "{contrast}");
}

#[test]
fn a_value_glides_aside_for_a_badge() {
    let count = signal(0);
    let mut app = open(USUAL, move || {
        let inbox = list_row("Inbox").badge(count).value("today").chevron();
        page(vec![inbox.into()])
    });
    let muted = theme::muted_text().0;
    let start = |app: &mut Headless| {
        let part = [150.0, 59.0, 175.0, 100.0];
        bounds(app, part, |pixel| pixel == muted).expect("the value")[0]
    };
    let from = start(&mut app);
    count.set(3);
    let mut places = vec![from];
    for _ in 0..40 {
        app.advance(1.0 / 60.0);
        places.push(start(&mut app));
    }
    let to = places[40];
    let room = from - to;
    assert!((room - 32.0).abs() <= 1.0, "it makes room for {room}");
    let steps = places.windows(2).map(|step| step[0] - step[1]);
    let longest = steps.fold(0.0, f32::max);
    assert!(longest <= room / 2.0, "{longest} at once");
}

#[test]
fn a_badge_is_not_red_in_a_row_that_is_disabled() {
    let is_off = signal(true);
    let mut app = open(USUAL, move || {
        let inbox = list_row("Inbox").badge(7).disabled(is_off);
        page(vec![inbox.into()])
    });
    assert_eq!(red(&mut app), None);
    is_off.set(false);
    app.settle();
    assert!(red(&mut app).is_some());
}

#[test]
fn a_dot_says_that_there_is_something_new() {
    let has_news = signal(true);
    let mut app = open(USUAL, move || {
        let bell = icon_button(BELL, "Notifications", || {});
        let row = list_row("Inbox").trailing(badge_dot(has_news).color(theme::accent));
        page(vec![
            row.on_tap(|| {}).into(),
            row_of(badge_dot(has_news).on(bell)),
        ])
    });
    assert_eq!(app.read(), ["Inbox, New", "Notifications"]);
    assert_eq!(app.find("Notifications").expect("the button").value, "New");
    has_news.set(false);
    app.settle();
    assert_eq!(app.read(), ["Inbox", "Notifications"]);
    assert_eq!(app.find("Notifications").expect("the button").value, "");
}

fn row_of(child: Element) -> Element {
    row().child(child)
}

#[test]
fn a_badge_that_cannot_change_is_as_one_that_can() {
    let bell = || icon_button(BELL, "Notifications", || {});
    let row = |badge: Badge| Element::from(list_row("Inbox").trailing(badge));
    let fixed = move |count: u32| {
        let all = vec![
            badge(count).on(bell()),
            row_of(badge_dot(count > 0).on(bell())),
            row(badge(count).label("Unread")),
            row(badge_dot(count > 0)),
            list_row("Sent").badge(count).value("today").into(),
        ];
        page(all)
    };
    let changing = move |count: u32| {
        let (count, is_there) = (signal(count), signal(count > 0));
        let all = vec![
            badge(count).on(bell()),
            row_of(badge_dot(is_there).on(bell())),
            row(badge(count).label("Unread")),
            row(badge_dot(is_there)),
            list_row("Sent").badge(count).value("today").into(),
        ];
        page(all)
    };
    for count in [0, 7, 250] {
        let mut apps = [
            open(USUAL, move || fixed(count)),
            open(USUAL, move || changing(count)),
        ];
        let [read, same] = [0, 1].map(|at| {
            let elements = apps[at].elements().into_iter();
            let told = elements.map(|element| (element.label, element.value));
            told.collect::<Vec<_>>()
        });
        assert_eq!(read, same);
        assert!(apps[0].picture() == apps[1].picture(), "{count}");
    }
}

#[test]
fn a_badge_is_read_with_what_it_is_on() {
    let (count, is_online) = (signal(3), signal(true));
    let app = open(USUAL, move || {
        let bell = badge(count).on(icon(BELL));
        let tile = column().child(bell).child(text("Activity")).on_tap(|| {});
        let unread = badge(count).label(move || format!("{} unread", count.get()));
        let dot = badge_dot(is_online).label("Online");
        let ana = list_row("Ana").leading(dot.on(avatar("Ana")));
        let mail = list_row("Mail").trailing(unread).on_tap(|| {});
        page(vec![tile, ana.on_tap(|| {}).into(), mail.into()])
    });
    assert_eq!(app.read(), ["3, Activity", "Online, Ana", "Mail, 3 unread"]);
    count.set(1280);
    assert_eq!(app.read()[2], "Mail, 1280 unread");
    count.set(0);
    is_online.set(false);
    assert_eq!(app.read(), ["Activity", "Ana", "Mail"]);
}

#[test]
fn a_row_says_its_badge_after_its_title() {
    let mail = signal(vec!["Ana", "Bia"]);
    let mut app = open(USUAL, move || {
        let unread = memo(move || mail.with(Vec::len));
        let inbox = list_row("Inbox").badge(unread).value("today").chevron();
        page(vec![inbox.on_tap(|| {}).into()])
    });
    assert_eq!(app.read(), ["Inbox, today, 2"]);
    let title = middle(frame(&app, "Inbox"));
    let spot = middle(red(&mut app).expect("the badge"));
    assert!((title[1] - spot[1]).abs() <= 1.0);
    mail.set(Vec::new());
    app.settle();
    assert_eq!(app.read(), ["Inbox, today"]);
}

#[test]
fn a_badge_can_be_read_in_light_and_dark_and_in_large_letters() {
    let colors = [0xfacc15, 0xff0000, 0x7f7f7f, 0x0000ff];
    let names = ["Yellow", "Red", "Gray", "Blue"];
    for (phone, scale) in [(USUAL, 1.0), (SMALL, 2.0)] {
        let mut app = open(phone, move || {
            let named = names.into_iter().zip(colors);
            let own = named.map(|(name, color)| badge(name).color(Rgba::hex(color)));
            let all = std::iter::once(badge(128)).chain(own);
            page(all.map(|badge| row_of(badge.into())).collect())
        });
        enlarge(&mut app, scale);
        for appearance in [Appearance::Light, Appearance::Dark] {
            app.set_appearance(appearance);
            app.settle();
            for label in names.into_iter().chain(["128"]) {
                let words = frame(&app, label);
                let contrast = contrast(&mut app, words);
                assert!(contrast >= 4.5, "{label}: {contrast} in {appearance:?}");
            }
            let spot = red(&mut app).expect("the badge");
            let ink = theme::on_accent().0;
            let words = bounds(&mut app, spot, |pixel| pixel == ink).expect("99+");
            assert!(spot[2] - words[2] >= 8.0 && spot[3] - words[3] >= 6.0);
        }
    }
}

#[test]
fn a_badge_stays_with_what_it_is_on_in_a_wide_column() {
    let on: [fn() -> Element; 3] = [
        || icon_button(BELL, "Notifications", || {}),
        || icon(BELL),
        || avatar("Ana Ribeiro").into(),
    ];
    for (at, element) in on.into_iter().enumerate() {
        let mut app = open(USUAL, move || page(vec![badge(3).on(element())]));
        let [x, _, width, _] = red(&mut app).expect("the badge");
        assert!(x + width <= 16.0 + 44.0, "{at}: from {x}");
        assert!(x + width / 2.0 >= 16.0 + 14.0, "{at}: from {x}");
    }
}

#[test]
fn a_badge_is_over_the_picture_of_an_avatar() {
    let mut app = open(USUAL, || {
        let photo = ImageSource::from(blank([8, 8], Rgba::BLACK));
        let ana = avatar("Ana Ribeiro").image(Some(photo));
        page(vec![row_of(badge_dot(true).on(ana))])
    });
    app.settle();
    let [_, _, width, height] = red(&mut app).expect("the dot");
    assert!(width >= 9.0 && height >= 9.0, "{width} by {height}");
}

#[test]
fn a_dot_touches_the_edge_of_an_avatar_of_any_size() {
    for size in [28.0, 40.0, 64.0, 96.0] {
        let mut app = open(USUAL, move || {
            let ana = badge_dot(true).on(avatar("Ana Ribeiro").size(size));
            page(vec![row_of(ana)])
        });
        let dot = red(&mut app).expect("the dot");
        let [x, y] = middle(dot);
        let half = size / 2.0;
        let away = [x - 16.0 - half, y - 59.0 - 16.0 - half];
        let end = away[0].hypot(away[1]) + dot[2] / 2.0;
        assert!((end - half).abs() <= 1.0, "{end} from the middle of {size}");
    }
}
