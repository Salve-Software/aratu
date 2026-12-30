//! What an app asks of the system in a test, where there is none: it is noted, and the test answers.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use aratu_ui::{
    Headless, Signal, on_active_again, on_test_phone, signal, test_clipboard, test_clipboard_image,
    unowned,
};

use crate::test_files::expect;
use crate::{Permission, ServicePermission, cache_directory};

const SETTINGS: &str = "app-settings:";

/// A text or a file that a headless app shared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shared {
    Text(String),
    File(PathBuf),
}

#[derive(Default)]
struct Asked {
    opened: Vec<String>,
    shared: Vec<Shared>,
    photos: usize,
    reviews: usize,
}

#[derive(Default)]
struct Permissions(Vec<(usize, Signal<Permission>)>);

#[derive(Default)]
struct IsStorageRefused(bool);

type Taker = Rc<dyn Fn(&str) -> bool>;
type Picker = Rc<dyn Fn(usize) -> Vec<PathBuf>>;

thread_local! {
    static ANSWER: Cell<Permission> = const { Cell::new(Permission::Denied) };
    static TAKER: RefCell<Option<Taker>> = const { RefCell::new(None) };
    static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
}

/// Returns the addresses that a headless app opened in another app, in order, for tests. The page of
/// `open_settings` is `app-settings:`.
pub fn opened() -> Vec<String> {
    on_test_phone(|asked: &mut Asked| asked.opened.clone())
}

/// Returns the texts and the files that a headless app shared, in order, for tests.
pub fn shared() -> Vec<Shared> {
    on_test_phone(|asked: &mut Asked| asked.shared.clone())
}

/// Returns how many times a headless app asked for a rating, for tests.
pub fn reviews_requested() -> usize {
    on_test_phone(|asked: &mut Asked| asked.reviews)
}

/// Returns the text on the clipboard of a headless app, for tests. A test puts one there with `copy`, as
/// another app would.
pub fn copied() -> Option<String> {
    test_clipboard()
}

/// Returns the file whose image is on the clipboard of a headless app, for tests.
pub fn copied_image() -> Option<PathBuf> {
    test_clipboard_image()
}

/// Decides which addresses another app opens for a headless app, for tests. Without it only those of
/// the web are opened.
pub fn open_urls_with(is_taken: impl Fn(&str) -> bool + 'static) {
    TAKER.set(Some(Rc::new(is_taken)));
}

/// Picks the photos for the user of a headless app, for tests: gets the limit and returns files, of
/// which the app gets copies. Without it the user picks none.
pub fn pick_photos_with(pick: impl Fn(usize) -> Vec<PathBuf> + 'static) {
    PICKER.set(Some(Rc::new(pick)));
}

/// Sets how the user answers when a headless app requests a permission, for tests: `Denied` at first.
/// An answer stays, as on a phone, until the app comes back from `open_settings`.
pub fn answer_requests_with(answer: Permission) {
    ANSWER.set(answer);
}

/// Has the phone of a headless app refuse to keep a `secret` and a `persisted` value, and to give them back, for
/// tests, until it is called with `false`: as one with a full disk, or that was not unlocked since it started.
pub fn refuse_storage(is_refused: bool) {
    on_test_phone(|IsStorageRefused(is)| *is = is_refused);
}

pub(crate) fn storage_answers() -> Result<(), String> {
    let is_refused = Headless::is_running() && on_test_phone(|IsStorageRefused(is)| *is);
    if is_refused {
        return Err("the phone of this test refuses it".into());
    }
    Ok(())
}

pub(crate) fn is_taken(url: &str) -> bool {
    let is_web = || url.starts_with("https://") || url.starts_with("http://");
    let taker = TAKER.with_borrow(Clone::clone);
    taker.map_or_else(is_web, |taker| taker(url))
}

pub(crate) fn open(url: &str) -> bool {
    let is_taken = is_taken(url);
    if is_taken {
        on_test_phone(|asked: &mut Asked| asked.opened.push(url.to_owned()));
    }
    is_taken
}

pub(crate) fn share(what: Shared) {
    if let Shared::File(path) = &what {
        expect(path, "share");
    }
    on_test_phone(|asked: &mut Asked| asked.shared.push(what));
}

pub(crate) fn request_review() {
    on_test_phone(|asked: &mut Asked| asked.reviews += 1);
}

pub(crate) fn pick(limit: usize) -> Vec<PathBuf> {
    let picker = PICKER.with_borrow(Clone::clone);
    let picked = picker.map_or_else(Vec::new, |pick| pick(limit));
    picked
        .iter()
        .take(limit)
        .map(|photo| copy_photo(photo))
        .collect()
}

/// Copies a file of a test to where the system leaves the photos that it gives an app.
#[doc(hidden)]
pub fn copy_photo(photo: &Path) -> PathBuf {
    let number = on_test_phone(|asked: &mut Asked| {
        asked.photos += 1;
        asked.photos
    });
    let folder = cache_directory().join("photos");
    let mut copy = folder.join(number.to_string());
    copy.set_extension(photo.extension().unwrap_or_default());
    let copied = fs::create_dir_all(&folder).and_then(|()| fs::copy(photo, &copy));
    if let Err(error) = copied {
        panic!("no photo at {}: {error}", photo.display());
    }
    copy
}

pub(crate) fn permission_of(service: &ServicePermission) -> Signal<Permission> {
    let place = std::ptr::from_ref(service).addr();
    let is_it = |(of, _): &&(usize, Signal<Permission>)| *of == place;
    let known = on_test_phone(|Permissions(known)| known.iter().find(is_it).copied());
    known.map_or_else(
        || {
            let new = unowned(|| signal(Permission::Undecided));
            on_test_phone(|Permissions(known)| known.push((place, new)));
            new
        },
        |(_, known)| known,
    )
}

pub(crate) fn ask(current: Permission) -> Permission {
    if current == Permission::Undecided {
        ANSWER.get()
    } else {
        current
    }
}

pub(crate) fn open_settings() {
    on_test_phone(|asked: &mut Asked| asked.opened.push(SETTINGS.to_owned()));
    let mut is_back = false;
    unowned(|| {
        on_active_again(move || {
            if !std::mem::replace(&mut is_back, true) {
                choose_in_settings();
            }
        });
    });
}

fn choose_in_settings() {
    let answer = ANSWER.get();
    let known = on_test_phone(|Permissions(known)| known.clone());
    let asked = known.iter().map(|(_, permission)| permission);
    for permission in asked.filter(|it| it.get_untracked() != Permission::Undecided) {
        if answer != Permission::Undecided {
            permission.set(answer);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use aratu_ui::{
        AppState, Config, Element, Error, Headless, column, resumable, saved, sleep, spawn, text,
    };

    use super::*;
    use crate::{
        can_open_url, copy, copy_image, open_url, paste, pick_photos, request_permission, share,
        share_file, try_open_url,
    };

    fn open(root: impl FnOnce() -> Element + 'static) -> Headless {
        Headless::launch(|| run(root))
    }

    fn run(root: impl FnOnce() -> Element + 'static) -> Result<(), Error> {
        aratu_ui::run(Config::default(), root)
    }

    #[test]
    fn what_an_app_gives_to_others_is_told_in_order() {
        let mut app = open(|| {
            spawn(async {
                open_url("https://tide.example");
                share("low at six");
                let file = cache_directory().join("tide.txt");
                fs::write(&file, "low at six").expect("a file");
                share_file(file);
                copy("first");
                copy("second");
            });
            column()
        });
        app.settle();
        assert_eq!(opened(), ["https://tide.example"]);
        let file = cache_directory().join("tide.txt");
        let expected = [Shared::Text("low at six".into()), Shared::File(file)];
        assert_eq!(shared(), expected);
        assert_eq!(copied().as_deref(), Some("second"));
    }

    #[test]
    #[should_panic(expected = "there is no file to share at tide.txt")]
    fn a_file_that_is_not_there_cannot_be_shared() {
        let _app = open(column);
        share_file("tide.txt");
    }

    #[test]
    fn only_the_web_is_opened_until_a_test_says_more() {
        let took = signal(Vec::new());
        let ask = move || {
            spawn(async move {
                let web = try_open_url("https://tide.example").await;
                let map = try_open_url("maps:?q=Florianopolis").await;
                took.set(vec![web, map]);
            });
            column()
        };
        open(ask).settle();
        assert_eq!((took.get(), opened().len()), (vec![true, false], 1));
        open_urls_with(|url| url.starts_with("maps:"));
        let mut app = open(ask);
        app.settle();
        assert_eq!(took.get(), [false, true]);
        assert_eq!(opened(), ["maps:?q=Florianopolis"]);
        assert!(can_open_url("maps:") && !can_open_url("https://tide.example"));
    }

    #[test]
    fn a_rating_is_asked_for_and_no_store_is_opened() {
        let mut app = open(|| text("Done").padding(80.0).on_tap(crate::request_review));
        assert_eq!(reviews_requested(), 0);
        app.tap("Done");
        assert_eq!((reviews_requested(), opened()), (1, Vec::new()));
        let _another_phone = open(column);
        assert_eq!(reviews_requested(), 0);
    }

    #[test]
    fn an_app_pastes_what_it_or_the_test_copied() {
        let pasted = signal(None);
        let mut app = open(move || {
            let tap = move || spawn(async move { pasted.set(paste().await) });
            text("Paste").padding(80.0).on_tap(tap)
        });
        app.tap("Paste");
        app.settle();
        assert_eq!(pasted.get(), None);
        copy("from another app");
        app.tap("Paste");
        app.settle();
        assert_eq!(pasted.get().as_deref(), Some("from another app"));
    }

    #[test]
    fn the_clipboard_has_a_text_or_an_image() {
        let _app = open(column);
        let file = cache_directory().join("card.png");
        fs::write(&file, "a card").expect("a file");
        copy("low at six");
        copy_image(&file);
        assert_eq!((copied(), copied_image()), (None, Some(file)));
        copy("high at noon");
        assert_eq!(copied().as_deref(), Some("high at noon"));
        assert_eq!(copied_image(), None);
    }

    #[test]
    fn a_task_that_begins_again_has_the_photos_that_were_picked() {
        let asked = Rc::new(Cell::new(0));
        let count = Rc::clone(&asked);
        pick_photos_with(move |_| {
            count.set(count.get() + 1);
            Vec::new()
        });
        let app = || {
            run(|| {
                let sent = saved("sent", false);
                let send = resumable("send", move || async move {
                    let photos = pick_photos(2).await;
                    sleep(Duration::from_secs(5)).await;
                    sent.set(photos.is_empty());
                });
                let state = move || if sent.get() { "Sent" } else { "Send" };
                column().child(text(state).on_tap(move || send.start()))
            })
        };
        let mut phone = Headless::launch(app);
        phone.tap("Send");
        phone.advance(1.0);
        phone.restart(app);
        phone.advance(6.0);
        assert_eq!(phone.read(), ["Sent"]);
        assert_eq!(asked.get(), 1, "the user picked them once");
    }

    #[test]
    fn an_app_gets_copies_of_the_photos_up_to_its_limit() {
        let folder = std::env::temp_dir().join(format!("aratu-photos-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let photos = ["a.png", "b.jpg", "c.jpg"].map(|name| folder.join(name));
        for photo in &photos {
            fs::write(photo, photo.to_string_lossy().as_bytes()).expect("a file");
        }
        let given = photos.clone();
        pick_photos_with(move |limit| {
            assert_eq!(limit, 2);
            given.to_vec()
        });
        let picked = signal(Vec::new());
        let mut app = open(move || {
            spawn(async move { picked.set(pick_photos(2).await) });
            column()
        });
        app.settle();
        let names = |paths: &Vec<PathBuf>| -> Vec<String> {
            let names = paths.iter().filter_map(|path| path.file_name());
            names
                .map(|name| name.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(picked.with(names), ["1.png", "2.jpg"]);
        for copy in picked.get() {
            assert!(copy.starts_with(cache_directory()));
            fs::remove_file(copy).expect("a copy of its own");
        }
        assert!(photos.iter().all(|photo| photo.exists()));
        fs::remove_dir_all(folder).expect("the files of this test");
    }

    thread_local! {
        static SERVICE: ServicePermission =
            const { ServicePermission::new(|| Permission::Denied, |sender| sender.send(())) };
    }

    fn service() -> Result<(), Error> {
        run(|| {
            let ask = || {
                spawn(async {
                    request_permission(&SERVICE).await;
                })
            };
            let state = || format!("{:?}", SERVICE.with(ServicePermission::get));
            let settings = text("Settings").padding(40.0).on_tap(crate::open_settings);
            let ask = text("Ask").padding(40.0).on_tap(ask);
            column()
                .padding(60.0)
                .child(text(state))
                .child(ask)
                .child(settings)
        })
    }

    fn ask(app: &mut Headless) -> String {
        app.tap("Ask");
        app.settle();
        app.read()[0].clone()
    }

    #[test]
    fn who_answered_is_not_asked_again() {
        let mut app = Headless::launch(service);
        assert_eq!(app.read()[0], "Undecided");
        answer_requests_with(Permission::Undecided);
        assert_eq!(
            ask(&mut app),
            "Undecided",
            "the user left without an answer"
        );
        answer_requests_with(Permission::Denied);
        assert_eq!(ask(&mut app), "Denied");
        answer_requests_with(Permission::Granted);
        assert_eq!(ask(&mut app), "Denied");
    }

    #[test]
    fn a_user_changes_a_permission_in_the_settings_and_comes_back() {
        let mut app = Headless::launch(service);
        assert_eq!(ask(&mut app), "Denied");
        answer_requests_with(Permission::Granted);
        app.tap("Settings");
        assert_eq!(opened(), ["app-settings:"]);
        assert_eq!(app.read()[0], "Denied", "not there yet");
        app.set_app_state(AppState::Hidden);
        app.set_app_state(AppState::Active);
        assert_eq!(app.read()[0], "Granted");
        answer_requests_with(Permission::Denied);
        app.set_app_state(AppState::Hidden);
        app.set_app_state(AppState::Active);
        assert_eq!(
            app.read()[0],
            "Granted",
            "without the settings nothing changes"
        );
    }

    #[test]
    fn a_phone_keeps_what_its_app_did_and_another_has_nothing() {
        answer_requests_with(Permission::Granted);
        let mut app = Headless::launch(service);
        ask(&mut app);
        copy("low at six");
        app.relaunch(service);
        assert_eq!(app.read()[0], "Granted");
        assert_eq!(copied().as_deref(), Some("low at six"));
        let other = Headless::launch(service);
        assert_eq!(other.read()[0], "Undecided");
        assert_eq!((copied(), opened()), (None, Vec::new()));
    }
}
