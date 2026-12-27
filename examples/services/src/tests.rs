use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use aratu::auth::sign_in_with;
use aratu::camera::take_photos_with;
use aratu::images::{Format, blank, encode};
use aratu::media::{NowPlaying, now_playing, played, playing};
use aratu::notifications::notified;
use aratu::system::{
    Permission, Shared, answer_requests_with, copied, is_kept_awake, open_urls_with, opened,
    pick_files_with, pick_photos_with, reviews_requested, save_files_with, saved_files, shared,
};
use aratu::{AppState, Date, Error, Headless, Rgba, Time};
use support::Arguments;

use super::run;

fn start() -> Result<(), Error> {
    run(Arguments::from_script(None))
}

fn open() -> Headless {
    let mut app = Headless::launch(start);
    app.set_size(390.0, 2600.0);
    app
}

fn is_on(app: &Headless) -> bool {
    let mut states = app.elements().into_iter().map(|element| element.state);
    let checked = states.find_map(|state| state.checked);
    checked.expect("the switch")
}

#[test]
fn the_choice_is_there_when_the_app_opens_again() {
    let mut app = open();
    assert!(!is_on(&app));
    let [x, y, ..] = app.find("A choice").expect("its row").frame;
    app.tap_at(340.0, y + 5.0);
    assert!(is_on(&app), "tapped at the right of {x}, {y}");

    app.relaunch(start);
    assert!(is_on(&app));
    assert!(app.find("Opened 2 times").is_some());
}

#[test]
fn what_is_copied_is_pasted() {
    let mut app = open();
    app.tap("Copy a text");
    app.settle();
    assert!(app.find("Copied").is_some());
    assert_eq!(copied().as_deref(), Some("Aratus pisonii"));
    app.tap("Paste");
    app.settle();
    assert!(app.find("Aratus pisonii").is_some());
}

#[test]
fn a_page_a_link_and_a_file_go_to_other_apps() {
    let mut app = open();
    app.tap("Open a page");
    app.tap("Share a link");
    app.tap("Share a file");
    app.settle();
    assert_eq!(opened(), ["https://www.rust-lang.org"]);
    let [Shared::Text(link), Shared::File(file)] = &shared()[..] else {
        panic!("a link and a file, not {:?}", shared());
    };
    assert_eq!(link, "https://www.rust-lang.org");
    let list = fs::read_to_string(file).expect("the file");
    assert!(list.contains("Mangoes"), "{list}");
}

#[test]
fn an_address_that_no_app_takes_is_told() {
    let mut app = open();
    app.tap("Call a boat");
    app.settle();
    assert!(app.find("No app opened it").is_some());
}

#[test]
fn an_address_that_an_app_takes_is_opened() {
    open_urls_with(|url| url.starts_with("aratu-boat:"));
    let mut app = open();
    assert!(app.find("Call a boat, There is an app for it").is_some());
    app.tap("Call a boat");
    app.settle();
    assert_eq!(opened(), ["aratu-boat:call"]);
    assert!(app.find("No app opened it").is_none());
}

fn photo_of_test() -> PathBuf {
    let photo = Headless::directory().join("photo.png");
    let pixels = encode(&blank([64, 64], Rgba::BLACK), Format::Png);
    fs::create_dir_all(Headless::directory()).expect("the disk of the phone");
    fs::write(&photo, pixels.expect("a picture")).expect("a file");
    photo
}

fn pictures(app: &Headless) -> usize {
    let layers = app.scene().layers().iter();
    layers.map(|layer| layer.pictures.len()).sum()
}

#[test]
fn the_photos_that_are_chosen_are_shown() {
    let mut app = open();
    let photo = photo_of_test();
    pick_photos_with(move |limit| vec![photo.clone(); limit / 2]);
    app.tap("Choose up to 6 photos");
    app.settle();
    assert!(app.find("3 chosen").is_some());
    assert_eq!(pictures(&app), 3);
}

#[test]
fn the_files_that_are_picked_are_told() {
    let mut app = open();
    let photo = photo_of_test();
    pick_files_with(move |_| vec![photo.clone(); 2]);
    app.tap("Pick files");
    app.settle();
    let told = app.read().into_iter().find(|text| text.contains("bytes"));
    assert_eq!(told.expect("a message").matches("photo.png of").count(), 2);
}

#[test]
fn a_list_is_kept_if_the_user_wants_it() {
    let mut app = open();
    app.tap("Keep a shopping list");
    app.settle();
    assert!(app.find("Kept").is_some());
    let kept = fs::read_to_string(&saved_files()[0]).expect("the file of the user");
    assert!(kept.contains("Mangoes"), "{kept}");
    save_files_with(|_| false);
    app.tap("Keep a shopping list");
    app.settle();
    assert!(app.find("Not kept").is_some());
}

#[test]
fn the_photo_that_is_taken_is_shown() {
    let mut app = open();
    let photo = photo_of_test();
    take_photos_with(move || Some(photo.clone()));
    answer_requests_with(Permission::Granted);
    app.tap("Take a photo");
    app.settle();
    assert_eq!(pictures(&app), 1);
}

#[test]
fn a_notification_is_shown_in_its_time_or_cancelled() {
    answer_requests_with(Permission::Granted);
    let mut app = open();
    app.tap("Show notifications");
    app.settle();
    app.tap("Notify in 5 seconds");
    let waits = |after| {
        notified()
            .iter()
            .map(|it| it.waits > after)
            .collect::<Vec<_>>()
    };
    assert_eq!(waits(Duration::from_secs(4)), [true]);
    app.advance(5.0);
    assert_eq!(waits(Duration::ZERO), [false], "it is shown");
    let link = notified()[0].link.clone().expect("a link");
    Headless::open_link(&link);
    app.settle();
    assert!(app.find("Opened by aratu-services://tide").is_some());
    app.tap("Cancel it");
    assert_eq!(notified(), []);
}

#[test]
fn a_reminder_comes_back_each_morning() {
    answer_requests_with(Permission::Granted);
    let mut app = open();
    app.tap("Show notifications");
    app.settle();
    app.tap("Notify each day at 7:00");
    let hours = || notified()[0].waits.as_secs().div_ceil(3_600);
    assert_eq!(hours(), 21, "it is 10:00");
    app.set_local_time(Date::today().add_days(1), Time::default());
    assert_eq!(hours(), 7);
}

#[test]
fn a_notification_that_is_not_allowed_is_told() {
    let mut app = open();
    app.tap("Notify now");
    app.settle();
    assert!(app.find("Notifications are not allowed").is_some());
    assert_eq!(notified(), []);
}

fn count(app: &Headless, text: &str) -> usize {
    app.read()
        .iter()
        .filter(|read| read.ends_with(text))
        .count()
}

#[test]
fn a_permission_is_asked_for_once_and_then_only_the_settings_change_it() {
    let mut app = open();
    assert_eq!(count(&app, "Ask"), 2, "for notifications and the camera");

    answer_requests_with(Permission::Granted);
    app.tap("Show notifications");
    app.settle();
    assert_eq!([count(&app, "Ask"), count(&app, "Allowed")], [1, 1]);

    answer_requests_with(Permission::Denied);
    app.tap("Use the camera");
    app.settle();
    assert_eq!(count(&app, "Open the settings"), 1);
}

#[test]
fn the_viewfinder_opens_only_with_the_permission() {
    let mut app = open();
    app.tap("Open the viewfinder");
    app.settle();
    assert!(app.find("The camera is not allowed").is_some());

    answer_requests_with(Permission::Granted);
    app.tap("Use the camera");
    assert_eq!(opened(), ["app-settings:"]);
    app.set_app_state(AppState::Hidden);
    app.set_app_state(AppState::Active);
    app.tap("Open the viewfinder");
    app.settle();
    assert!(app.find("Flip").is_some());
}

#[test]
fn the_viewfinder_shows_the_last_photo_that_it_took() {
    answer_requests_with(Permission::Granted);
    let mut app = open();
    app.tap("Open the viewfinder");
    app.settle();
    app.tap("Take a photo");
    app.settle();
    assert!(app.find("the photo could not be taken").is_some());
    let photo = photo_of_test();
    take_photos_with(move || Some(photo.clone()));
    app.tap("Take a photo");
    app.settle();
    assert_eq!(pictures(&app), 1);
}

#[test]
fn the_user_of_the_link_is_signed_in_until_they_sign_out() {
    let mut app = open();
    app.tap("Sign in");
    app.settle();
    assert!(app.find("Not signed in").is_some());

    sign_in_with(|page| {
        let is_local = page.starts_with("http://127.0.0.1:");
        is_local.then(|| "aratu-services://signed-in?user=Ana".to_owned())
    });
    app.tap("Sign in");
    app.settle();
    app.tap("Sign out, Ana");
    app.settle();
    assert!(app.find("Sign out").is_none());
}

#[test]
fn the_screen_stays_on_and_loses_its_bars_as_the_switches_say() {
    let mut app = open();
    assert!(!is_kept_awake() && !app.are_system_bars_hidden());
    app.tap("Keep the screen on");
    app.tap("Hide the bars");
    assert!(is_kept_awake() && app.are_system_bars_hidden());
    let room = app.find("Clear of the bars: 59 above, 34 below");
    assert!(room.is_some(), "as much as with the bars");
    app.tap("Keep the screen on");
    app.tap("Hide the bars");
    assert!(!is_kept_awake() && !app.are_system_bars_hidden());
}

#[test]
fn a_line_says_whether_there_is_a_network() {
    let mut app = open();
    assert!(app.find("There is a network").is_some());
    app.set_online(false);
    assert!(app.find("There is no network").is_some());
}

#[test]
fn a_rating_is_asked_for_once() {
    let mut app = open();
    app.tap("Ask for a rating");
    assert_eq!(reviews_requested(), 1);
}

fn count_heard() -> usize {
    let heard = playing().into_iter().filter(|it| it.volume > 0.0);
    heard.count()
}

#[test]
fn the_sea_goes_on_out_of_sight() {
    let mut app = open();
    app.tap("Play the sea");
    app.settle();
    app.advance(3.0);
    assert!(app.find("3 seconds of it").is_some());
    app.set_app_state(AppState::Hidden);
    app.advance(60.0);
    assert_eq!(count_heard(), 1, "it begins again at its end");
    let shown = NowPlaying::new("The sea").artist("Aratu Services");
    assert_eq!(now_playing(), Some(shown));
    app.set_app_state(AppState::Active);
    app.tap("Play the sea");
    app.settle();
    assert_eq!(count_heard(), 0);
}

#[test]
fn a_bell_rings_at_each_tap() {
    let mut app = open();
    app.settle();
    let before = played().len();
    app.tap("Ring a bell");
    app.tap("Ring a bell");
    assert_eq!(played().len(), before + 2);
}
