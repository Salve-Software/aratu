//! Films as elements, in an app that a test drives. A picture has a black box where a phone shows a film.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use aratu_media::{Error, MediaSource, Player, PlayerState, load_with, played, playing, video};
use aratu_system::is_kept_awake;
use aratu_ui::images::blank;
use aratu_ui::{
    AppState, Element, Fit, Headless, Preferences, Rgba, Stack, column, row, scroll, signal, stack,
    text,
};

const SURF: &str = "https://tides.example/surf.mp4";
const RED: Rgba = Rgba::rgb(255, 0, 0);

fn films() -> Vec<MediaSource> {
    playing()
        .into_iter()
        .map(|playing| playing.source)
        .collect()
}

fn pixel(app: &mut Headless, [x, y]: [u32; 2]) -> [u8; 3] {
    let picture = app.picture();
    let at = (y * picture.width() + x) as usize * 4;
    [0, 1, 2].map(|channel| picture.pixels()[at + channel])
}

fn views(app: &Headless) -> usize {
    let scene = app.scene();
    let layers = scene.order().iter();
    layers
        .filter(|layer| scene[**layer].native_view().is_some())
        .count()
}

type Players = Rc<RefCell<Vec<Player>>>;

fn feed(count: usize, build: fn(Player) -> Element) -> (Headless, Players, aratu_ui::Signal<f64>) {
    let (players, position) = (Players::default(), signal(0.0));
    let made = Rc::clone(&players);
    let app = Headless::new(400.0, 800.0, 1.0, move || {
        let film = |number: usize| {
            let player = Player::new(format!("https://tides.example/{number}.mp4"));
            made.borrow_mut().push(player);
            column().shrink(0.0).height(400.0).child(build(player))
        };
        scroll()
            .fill()
            .position(position)
            .children((0..count).map(film))
    });
    (app, players, position)
}

#[test]
fn a_film_has_a_poster_until_it_begins() {
    let player = Rc::new(RefCell::new(None));
    let made = Rc::clone(&player);
    let mut app = Headless::new(320.0, 400.0, 1.0, move || {
        let player = Player::new(SURF);
        made.replace(Some(player));
        let poster = blank([16, 9], RED);
        column().child(video(player).poster(poster))
    });
    app.settle();
    let player = player.borrow().expect("a player");
    assert_eq!(pixel(&mut app, [160, 90]), [255, 0, 0]);
    assert_eq!(pixel(&mut app, [160, 185]), [255; 3], "it is 180 tall");
    assert_eq!(views(&app), 0, "it costs no more than an image");
    player.play();
    app.settle();
    assert_eq!((pixel(&mut app, [160, 90]), views(&app)), ([0; 3], 1));
    player.pause();
    app.settle();
    assert_eq!(views(&app), 1, "its frame stays");
    player.load(SURF);
    app.settle();
    assert_eq!((pixel(&mut app, [160, 90]), views(&app)), ([255, 0, 0], 0));
}

#[test]
fn a_film_is_as_large_as_it_is_told_and_as_round() {
    let build = || {
        let film = |look: fn(aratu_media::Video) -> aratu_media::Video| {
            row().child(look(video(Player::new(SURF))))
        };
        column()
            .align(aratu_ui::Align::Start)
            .child(film(|film| film.size(100.0, 50.0).radius(20.0)))
            .child(film(|film| film.width(100.0).aspect_ratio(1.0)))
            .child(
                row()
                    .height(60.0)
                    .width(200.0)
                    .child(film(|film| film.flex(1.0)).flex(1.0)),
            )
    };
    let mut app = Headless::new(320.0, 400.0, 1.0, build);
    let is_black = |app: &mut Headless, at| pixel(app, at) == [0; 3];
    for (at, expected) in [
        ([50, 25], true),
        ([1, 1], false),
        ([98, 48], false),
        ([101, 25], false),
        ([50, 149], true),
        ([50, 151], true),
        ([198, 180], true),
        ([202, 180], false),
    ] {
        assert_eq!(is_black(&mut app, at), expected, "{at:?}");
    }
}

#[test]
fn a_film_that_leaves_the_screen_stops_and_waits() {
    let (mut app, players, position) = feed(4, |player| video(player).into());
    let first = players.borrow()[0];
    first.play();
    app.advance(2.0);
    position.set(200.0);
    app.settle();
    assert!(first.is_playing(), "a part of it is there");
    position.set(500.0);
    app.settle();
    assert_eq!((first.state(), films()), (PlayerState::Paused, vec![]));
    position.set(0.0);
    app.advance(2.0);
    assert!(!first.is_playing(), "who stopped it plays it again");
}

#[test]
fn the_films_of_a_feed_play_by_themselves_with_no_sound() {
    let (mut app, players, position) = feed(6, |player| video(player).autoplay().into());
    let name = |number: usize| MediaSource::from(format!("https://tides.example/{number}.mp4"));
    app.advance(0.1);
    assert_eq!(films(), [], "it may only pass by");
    app.advance(0.2);
    assert_eq!(films(), [name(0), name(1)]);
    assert!(playing().iter().all(|film| film.volume == 0.0));
    assert!(!is_kept_awake(), "nobody watches a loop for hours");
    position.set(250.0);
    app.advance(1.0);
    assert_eq!(
        films(),
        [name(1), name(2)],
        "less than half of the first is left"
    );
    app.advance(120.0);
    assert_eq!(films().len(), 2, "again and again");
    app.set_app_state(AppState::Hidden);
    assert_eq!(films(), []);
    app.set_app_state(AppState::Active);
    app.advance(0.5);
    assert_eq!(films().len(), 2);
    let second = players.borrow()[1];
    second.set_volume(1.0);
    app.settle();
    assert!(is_kept_awake(), "somebody listens");
}

#[test]
fn what_is_flung_past_does_not_begin() {
    let (mut app, _players, position) = feed(100, |player| video(player).autoplay().into());
    app.advance(1.0);
    assert_eq!(played().len(), 2);
    aratu_ui::fling(position, 8_000.0);
    app.advance(0.5);
    assert!(position.get() > 1_000.0);
    assert_eq!(played().len(), 2, "{:?}", played());
    app.settle();
    app.advance(1.0);
    let last = films();
    assert!((1..=2).contains(&last.len()), "{last:?}");
    assert_eq!(played().len(), 2 + last.len(), "only those it stops at");
}

#[test]
fn who_asked_for_less_motion_begins_a_film_by_a_tap() {
    Headless::set_preferences(Preferences {
        reduced_motion: true,
        ..Preferences::NONE
    });
    let (mut app, players, _) = feed(1, |player| video(player).autoplay().into());
    app.advance(2.0);
    assert_eq!(films(), []);
    players.borrow()[0].play();
    app.settle();
    assert_eq!(films().len(), 1);
    Headless::set_preferences(Preferences::NONE);
}

#[test]
fn a_film_goes_on_as_the_page_over_it_shows_it_too() {
    let screens = Stack::new(false);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let player = Player::new(SURF);
        player.play();
        stack(screens, move |is_large| {
            let film = Element::from(video(player).fit(Fit::Cover));
            let label = if is_large { "Large" } else { "Small" };
            column().fill().child(text(label)).child(film)
        })
    });
    app.advance(1.0);
    screens.push(true);
    app.advance(2.0);
    assert_eq!(films(), [SURF.into()]);
    app.go_back();
    app.advance(2.0);
    assert_eq!((films(), played().len()), (vec![SURF.into()], 1));
    screens.push(true);
    app.settle();
}

#[test]
fn a_film_that_fails_has_its_poster_again() {
    let is_there = signal(true);
    load_with(move |_| {
        if is_there.get_untracked() {
            Ok(Duration::from_secs(9))
        } else {
            Err(Error::Unsupported)
        }
    });
    let player = Rc::new(RefCell::new(None));
    let made = Rc::clone(&player);
    let mut app = Headless::new(320.0, 400.0, 1.0, move || {
        let player = Player::new(SURF);
        made.replace(Some(player));
        let poster = blank([16, 9], RED);
        column().child(video(player).poster(poster))
    });
    let player = player.borrow().expect("a player");
    is_there.set(false);
    player.load(SURF);
    player.play();
    app.settle();
    assert_eq!(player.error(), Some(Error::Unsupported));
    assert_eq!((pixel(&mut app, [160, 90]), views(&app)), ([255, 0, 0], 0));
}
