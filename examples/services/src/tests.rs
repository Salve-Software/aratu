use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use aratu::auth::sign_in_with;
use aratu::biometrics::{Method, authenticate_with, set_method};
use aratu::camera::{show_code, take_photos_with};
use aratu::canvas::Path as Shape;
use aratu::codes::{Code, CodeKind, QrGrid};
use aratu::images::{Format, Size, blank, decode, draw, encode};
use aratu::location::{Place, Position, set_position};
use aratu::media::{NowPlaying, now_playing, played, playing};
use aratu::microphone::speak;
use aratu::net::{Response, respond_after};
use aratu::notifications::notified;
use aratu::system::{
    Contact, Permission, Shared, answer_requests_with, appointments, copied, copied_image,
    is_kept_awake, keep_appointments, open_urls_with, opened, opened_files, pick_contacts_with,
    pick_files_with, pick_photos_with, refuse_storage, reviews_requested, save_files_with,
    saved_files, saved_photos, shared,
};
use aratu::{AppState, Date, Error, Headless, Rect, Rgba, Time};
use support::Arguments;

use super::people::visit_of_tomorrow;
use super::run;

fn start() -> Result<(), Error> {
    run(Arguments::from_script(None))
}

fn open() -> Headless {
    let mut app = Headless::launch(start);
    app.set_size(390.0, 4120.0);
    app
}

fn is_on(app: &Headless) -> bool {
    let choice = app.find("A choice").expect("its row");
    choice.state.checked.expect("the switch")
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
fn a_choice_that_the_phone_does_not_keep_is_told() {
    let mut app = open();
    refuse_storage(true);
    app.tap("A choice");
    app.advance(0.3);
    app.settle();
    let is_told = |line: &String| line.starts_with("the change of \"switch\" is not kept");
    assert!(app.read().iter().any(is_told), "{:?}", app.read());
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

const CODES_SHOWN: usize = 2;

fn photos_shown(app: &Headless) -> usize {
    let layers = app.scene().layers().iter();
    layers.map(|layer| layer.pictures.len()).sum::<usize>() - CODES_SHOWN
}

#[test]
fn the_photos_that_are_chosen_are_shown() {
    let mut app = open();
    let photo = photo_of_test();
    pick_photos_with(move |limit| vec![photo.clone(); limit / 2]);
    app.tap("Choose up to 6 photos");
    app.settle();
    assert!(app.find("3 chosen").is_some());
    assert_eq!(photos_shown(&app), 3);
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
fn a_letter_is_shown_by_the_phone() {
    let mut app = open();
    app.tap("Look at a letter");
    app.settle();
    let letter = opened_files().pop().expect("a letter");
    assert!(fs::read_to_string(letter).is_ok_and(|text| text.starts_with("Dear Ana,")));
}

#[test]
fn the_bill_is_read_page_by_page() {
    let mut app = open();
    app.tap("Read the bill");
    app.settle();
    app.tap("1 of 3");
    app.settle();
    assert!(app.find("2 of 3").is_some());
    app.scroll_to("Page 3 of 3");
    app.settle();
    assert!(app.find("3 of 3").is_some());
}

#[test]
fn who_is_chosen_is_told_with_what_reaches_them() {
    pick_contacts_with(|| {
        let person = |name: &str, phones: &[&str]| Contact {
            name: name.into(),
            phones: phones.iter().map(ToString::to_string).collect(),
            emails: vec!["dana@example.com".into()],
        };
        vec![person("Dana", &["+55 48 99999-0001"]), person("Leo", &[])]
    });
    let mut app = open();
    app.tap("Choose a contact");
    app.settle();
    assert!(
        app.find("Dana, +55 48 99999-0001, dana@example.com")
            .is_some()
    );
    app.tap("Choose the crew");
    app.settle();
    assert!(app.find("Dana, Leo").is_some());
}

#[test]
fn a_visit_is_in_the_calendar_if_the_user_keeps_it() {
    let mut app = open();
    app.tap("Plan a visit");
    app.settle();
    assert!(app.find("In your calendar").is_some());
    assert_eq!(appointments(), [visit_of_tomorrow()]);
    keep_appointments(false);
    app.tap("Plan a visit");
    app.settle();
    assert!(app.find("Not in your calendar").is_some());
    assert_eq!(appointments().len(), 1);
}

#[test]
fn a_ticket_goes_to_an_app_the_clipboard_and_the_photos() {
    let give = |answer| {
        answer_requests_with(answer);
        let mut app = open();
        for row in ["Share a ticket", "Copy a ticket", "Save a ticket"] {
            app.tap(row);
            app.settle();
        }
        app
    };
    let app = give(Permission::Denied);
    assert!(app.find("Not saved").is_some() && saved_photos().is_empty());

    let app = give(Permission::Granted);
    assert!(app.find("Among your photos").is_some());
    let [Shared::File(sent)] = &shared()[..] else {
        panic!("a picture, not {:?}", shared());
    };
    let copied = copied_image().expect("a picture");
    for file in [sent, &copied, &saved_photos()[0]] {
        let ticket = fs::read(file).expect("a file");
        let ticket = decode(&ticket, Size::Whole).expect("a picture");
        assert_eq!(ticket.width(), 320 * 3, "as sharp as the phone");
        assert!(ticket.height() > 160 * 3, "all of it: {ticket:?}");
    }
}

#[test]
fn the_photo_that_is_taken_is_shown() {
    let mut app = open();
    let photo = photo_of_test();
    take_photos_with(move || Some(photo.clone()));
    answer_requests_with(Permission::Granted);
    app.tap("Take a photo");
    app.settle();
    assert_eq!(photos_shown(&app), 1);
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
    let asked_for = "for notifications, the camera and the place";
    assert_eq!(count(&app, "Ask"), 3, "{asked_for}");

    answer_requests_with(Permission::Granted);
    app.tap("Show notifications");
    app.settle();
    assert_eq!([count(&app, "Ask"), count(&app, "Allowed")], [2, 1]);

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
    assert_eq!(photos_shown(&app), 1);
}

#[test]
fn the_viewfinder_tells_a_code_that_comes_into_view() {
    answer_requests_with(Permission::Granted);
    let mut app = open();
    app.tap("Open the viewfinder");
    app.settle();
    show_code(Code::new(CodeKind::Itf, "14012345678905"));
    app.settle();
    assert!(app.find("14012345678905").is_some());
}

fn photo_of_a_code(text: &str) -> PathBuf {
    let grid = QrGrid::new(text).expect("a code");
    let side = (grid.size() + 8) as f32;
    let photo = draw([side; 2], 5.0, |canvas| {
        canvas.fill(&Shape::rect(Rect::new(0.0, 0.0, side, side)), Rgba::WHITE);
        for at in 0..grid.size().pow(2) {
            let [x, y] = [at % grid.size(), at / grid.size()];
            if grid.is_dark([x, y]) {
                let [left, top] = [x, y].map(|place| place as f32 + 4.0);
                canvas.fill(&Shape::rect(Rect::new(left, top, 1.0, 1.0)), Rgba::BLACK);
            }
        }
    });
    let file = Headless::directory().join("code.png");
    fs::create_dir_all(Headless::directory()).expect("the disk of the phone");
    fs::write(&file, encode(&photo, Format::Png).expect("a PNG")).expect("a file");
    file
}

#[test]
fn a_photo_is_searched_for_codes() {
    let mut app = open();
    let photo = photo_of_a_code("https://tide.example/7");
    pick_photos_with(move |_| vec![photo.clone()]);
    app.tap("Read the codes in a photo");
    app.settle();
    assert!(app.find("https://tide.example/7").is_some());

    let without = photo_of_test();
    pick_photos_with(move |_| vec![without.clone()]);
    app.tap("Read the codes in a photo");
    app.settle();
    assert!(app.find("No code is in it").is_some());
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
fn the_safe_is_open_for_its_owner_while_they_look() {
    let mut app = open();
    app.tap("Number of the safe");
    app.settle();
    assert!(app.find("2580").is_none(), "nobody answered");
    authenticate_with(|_| Ok(()));
    app.tap("Number of the safe");
    app.settle();
    assert_eq!(count(&app, "2580"), 1);
    app.set_app_state(AppState::Hidden);
    assert_eq!(count(&app, "2580"), 0);

    set_method(Method::Nothing);
    app.set_app_state(AppState::Active);
    let row = "Number of the safe, This phone lets anybody in, Show";
    assert!(app.find(row).is_some());
    app.tap("Number of the safe");
    app.settle();
    let told = "the phone has nothing to know its owner by";
    assert!(app.find(told).is_some());
}

#[test]
fn the_phone_is_found_and_then_followed() {
    let harbor = Place::new(-27.5954, -48.5480);
    let mut app = open();
    app.tap("Where am I?");
    app.settle();
    assert!(app.find("the app may not know the place").is_some());
    answer_requests_with(Permission::Granted);
    set_position(Ok(Position::at(harbor)));
    app.tap("Use the place");
    app.settle();
    app.tap("Where am I?");
    app.settle();
    let told = "At -27.5954, -48.5480, to 5 meters";
    assert!(app.find(told).is_some(), "{:?}", app.read());

    app.tap("Follow the phone");
    app.settle();
    assert_eq!(count(&app, "0 meters away"), 1);
    set_position(Ok(Position::at(Place::new(-27.5964, -48.5480))));
    app.settle();
    assert_eq!(count(&app, "111 meters away"), 1);
}

#[test]
fn the_screen_stays_on_and_loses_its_bars_as_the_switches_say() {
    let mut app = open();
    assert!(!is_kept_awake() && !app.are_system_bars_hidden());
    app.tap("Keep the screen on");
    app.tap("Hide the bars");
    assert!(is_kept_awake() && app.are_system_bars_hidden());
    let room = "Clear of the bars: 59 above, 34 below";
    app.scroll_to(room);
    assert!(app.find(room).is_some(), "as much as with the bars");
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
    app.advance(3.5);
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

#[test]
fn a_note_is_spoken_and_heard_while_the_sea_stands_still() {
    answer_requests_with(Permission::Granted);
    let mut app = open();
    app.tap("Play the sea");
    app.settle();
    speak(0.5);
    app.tap("Record a note");
    app.advance(3.0);
    assert_eq!(count_heard(), 0, "nobody wants the sea in a note");
    app.tap("Pause the note");
    app.advance(2.0);
    assert_eq!(count_heard(), 1);
    assert!(app.find("Go on with the note").is_some() && app.find("0:03").is_some());
    app.tap("Go on with the note");
    app.advance(4.0);
    app.tap("Keep the note");
    app.settle();
    assert!(app.find("Keep the note").is_none());
    app.tap("Hear the note");
    app.advance(1.0);
    assert_eq!(count_heard(), 2);
}

#[test]
fn a_film_comes_while_the_app_is_away() {
    respond_after(Duration::from_secs(10), |_| {
        Ok(Response {
            status: 200,
            headers: vec![("ETag".into(), "\"7\"".into())],
            body: vec![7; 2_000_000],
            ..Response::default()
        })
    });
    let mut app = open();
    app.tap("Bring a film from there");
    app.advance(5.0);
    let is_going = |app: &Headless| app.read().iter().any(|text| text.ends_with("tap to stop"));
    assert!(is_going(&app), "{:?}", app.read());
    app.relaunch(start);
    app.settle();
    assert!(app.find("2000 kB, tap to forget").is_some());
    app.tap("local/films/trailer.mp4");
    app.settle();
    assert!(app.find("local/films/trailer.mp4").is_none());
}
