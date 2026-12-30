//! The files that the user of a headless app picks and keeps, which a test decides.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use aratu_ui::{Headless, on_test_phone};

use crate::files::place_for;
use crate::{Permission, ServicePermission, request_permission};

type Picker = Rc<dyn Fn(&[&str]) -> Vec<PathBuf>>;
type Keeper = Rc<dyn Fn(&str) -> bool>;
type Viewer = Rc<dyn Fn(&str) -> bool>;

thread_local! {
    static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
    static KEEPER: RefCell<Option<Keeper>> = const { RefCell::new(None) };
    static VIEWER: RefCell<Option<Viewer>> = const { RefCell::new(None) };
    static ADDING: ServicePermission =
        const { ServicePermission::new(|| Permission::Denied, |sender| sender.send(())) };
}

#[derive(Default)]
struct Saved(Vec<PathBuf>);

#[derive(Default)]
struct Photos(Vec<PathBuf>);

#[derive(Default)]
struct Opened(Vec<PathBuf>);

/// Picks the files for the user of a headless app, for tests: gets the kinds that the app asks for, and
/// returns files, of which the app gets copies. Without it the user picks none.
pub fn pick_files_with(pick: impl Fn(&[&str]) -> Vec<PathBuf> + 'static) {
    PICKER.set(Some(Rc::new(pick)));
}

/// Decides by its name whether the user of a headless app keeps a file of `save_file`, for tests.
/// Without it they keep all.
pub fn save_files_with(is_saved: impl Fn(&str) -> bool + 'static) {
    KEEPER.set(Some(Rc::new(is_saved)));
}

/// Returns the files that the user of a headless app kept, in order, for tests.
pub fn saved_files() -> Vec<PathBuf> {
    on_test_phone(|Saved(files)| files.clone())
}

/// Decides by its name whether the phone of a headless app shows a file of `open_file`, for tests. Without it, it shows
/// all.
pub fn open_files_with(is_shown: impl Fn(&str) -> bool + 'static) {
    VIEWER.set(Some(Rc::new(is_shown)));
}

/// Returns the files that a headless app opened by `open_file`, in order, for tests.
pub fn opened_files() -> Vec<PathBuf> {
    on_test_phone(|Opened(files)| files.clone())
}

/// Returns the photos and the videos that a headless app added to those of the user, in order, for tests.
/// `answer_requests_with` says whether the user lets it.
pub fn saved_photos() -> Vec<PathBuf> {
    on_test_phone(|Photos(files)| files.clone())
}

pub(crate) fn pick(kinds: &[&str], are_several: bool) -> Vec<PathBuf> {
    let picker = PICKER.with_borrow(Clone::clone);
    let picked = picker.map_or_else(Vec::new, |pick| pick(kinds));
    for file in &picked {
        assert!(
            is_of(kinds, file),
            "a phone lets nobody pick {} here: the app asks for {kinds:?}",
            file.display()
        );
    }
    let count = if are_several { picked.len() } else { 1 };
    picked.iter().take(count).map(|file| copy(file)).collect()
}

fn is_of(kinds: &[&str], file: &Path) -> bool {
    let extension = file.extension().unwrap_or_default();
    let is_it = |kind: &&str| {
        let is_type = kind.contains('/');
        is_type || extension.eq_ignore_ascii_case(kind.trim_start_matches('.'))
    };
    kinds.is_empty() || kinds.iter().any(is_it)
}

fn copy(file: &Path) -> PathBuf {
    let copied = place_for(file.file_name().unwrap_or_default())
        .and_then(|copy| fs::copy(file, &copy).map(|_| copy));
    copied.unwrap_or_else(|error| panic!("no file at {}: {error}", file.display()))
}

#[track_caller]
pub(crate) fn expect(path: &Path, to: &str) {
    let is_there = path.exists();
    assert!(is_there, "there is no file to {to} at {}", path.display());
}

pub(crate) fn open(path: &Path) -> bool {
    expect(path, "open");
    let viewer = VIEWER.with_borrow(Clone::clone);
    let is_shown = viewer.is_none_or(|is_shown| is_shown(&name_of(path)));
    if is_shown {
        on_test_phone(|Opened(files)| files.push(path.to_owned()));
    }
    is_shown
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

pub(crate) fn save(path: &Path) -> bool {
    expect(path, "save");
    let keeper = KEEPER.with_borrow(Clone::clone);
    let is_kept = keeper.is_none_or(|is_kept| is_kept(&name_of(path)));
    if is_kept {
        on_test_phone(|Saved(files)| keep(path, "saved", files));
    }
    is_kept
}

pub(crate) async fn add_to_photos(path: &Path) -> bool {
    expect(path, "add to the photos");
    let is_allowed = request_permission(&ADDING).await.is_granted();
    if is_allowed {
        on_test_phone(|Photos(files)| keep(path, "photos", files));
    }
    is_allowed
}

fn keep(path: &Path, folder: &str, files: &mut Vec<PathBuf>) {
    let number = files.len().to_string();
    let folder = Headless::directory().join(folder).join(number);
    let copy = folder.join(path.file_name().unwrap_or_default());
    let kept = fs::create_dir_all(&folder).and_then(|()| fs::copy(path, &copy));
    kept.expect("the disk of the phone");
    files.push(copy);
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Config, Element, column, signal, spawn};

    use super::*;
    use crate::{
        answer_requests_with, cache_directory, open_file, pick_file, pick_files, save_file,
        save_to_photos,
    };

    fn open(root: impl FnOnce() -> Element + 'static) -> Headless {
        Headless::launch(|| aratu_ui::run(Config::default(), root))
    }

    fn file_of_test(name: &str, content: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("aratu-files-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let file = folder.join(name);
        fs::write(&file, content).expect("a file");
        file
    }

    fn names(files: &[PathBuf]) -> Vec<String> {
        let names = files.iter().filter_map(|file| file.file_name());
        names
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn an_app_gets_copies_of_files_that_keep_their_names() {
        let ticket = file_of_test("Ticket 7.pdf", "a ticket");
        let given = ticket.clone();
        pick_files_with(move |kinds| {
            assert_eq!(kinds, ["pdf", "image/*"]);
            vec![given.clone(); 2]
        });
        let (one, several) = (signal(None), signal(Vec::new()));
        let mut app = open(move || {
            spawn(async move {
                one.set(pick_file(&["pdf", "image/*"]).await);
                several.set(pick_files(&["pdf", "image/*"]).await);
            });
            column()
        });
        app.settle();
        let one = one.get().expect("the first of them");
        let several = several.get();
        assert_eq!(names(&several), ["Ticket 7.pdf", "Ticket 7.pdf"]);
        assert!(several[0] != several[1] && one.starts_with(cache_directory()));
        assert_eq!(fs::read_to_string(&one).expect("a copy"), "a ticket");
        fs::remove_file(one).expect("a copy of its own");
        assert!(ticket.exists());
    }

    #[test]
    #[should_panic(expected = "a phone lets nobody pick")]
    fn a_file_of_another_kind_is_not_shown_to_the_user() {
        let list = file_of_test("list.txt", "bread");
        pick_files_with(move |_| vec![list.clone()]);
        let mut app = open(|| {
            spawn(async { drop(pick_file(&["pdf"]).await) });
            column()
        });
        app.settle();
    }

    #[test]
    fn who_picks_nothing_gives_nothing() {
        let picked = signal(vec![PathBuf::new()]);
        let mut app = open(move || {
            spawn(async move { picked.set(pick_files(&[]).await) });
            column()
        });
        app.settle();
        assert_eq!(picked.get(), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_file_is_shown_by_what_the_phone_has_for_it() {
        open_files_with(|name| name == "bill.pdf");
        let shown = signal(Vec::new());
        let [bill, letter] = ["bill.pdf", "letter.docx"].map(|name| file_of_test(name, "words"));
        let there = bill.clone();
        let mut app = open(move || {
            spawn(async move {
                shown.set(vec![open_file(&bill).await, open_file(&letter).await]);
            });
            column()
        });
        app.settle();
        assert_eq!(
            (shown.get(), opened_files()),
            (vec![true, false], vec![there])
        );
    }

    #[test]
    fn a_file_is_kept_where_the_app_does_not_reach_it() {
        save_files_with(|name| name != "draft.txt");
        let told = signal(Vec::new());
        let mut app = open(move || {
            spawn(async move {
                for name in ["draft.txt", "report.txt"] {
                    let file = cache_directory().join(name);
                    fs::write(&file, name).expect("a file");
                    let is_saved = save_file(&file).await;
                    told.update(|told| told.push(is_saved));
                    fs::remove_file(file).expect("the one of the app");
                }
            });
            column()
        });
        app.settle();
        assert_eq!(told.get(), [false, true]);
        assert_eq!(names(&saved_files()), ["report.txt"]);
        let kept = fs::read_to_string(&saved_files()[0]);
        assert_eq!(kept.expect("the copy of the user"), "report.txt");
    }

    #[test]
    #[should_panic(expected = "there is no file to save at report.txt")]
    fn a_file_that_is_not_there_cannot_be_saved() {
        let mut app = open(|| {
            spawn(async {
                let _ = save_file("report.txt").await;
            });
            column()
        });
        app.settle();
    }

    #[test]
    fn a_picture_is_among_the_photos_if_the_user_lets_the_app() {
        let picture = file_of_test("Receipt.png", "a receipt");
        let add_twice = |answer: Option<Permission>| {
            let (added, picture) = (signal(Vec::new()), picture.clone());
            if let Some(answer) = answer {
                answer_requests_with(answer);
            }
            let mut app = open(move || {
                spawn(async move {
                    for _ in 0..2 {
                        let is_added = save_to_photos(&picture).await;
                        added.update(|added| added.push(is_added));
                    }
                });
                column()
            });
            app.settle();
            (added.get(), names(&saved_photos()))
        };
        assert_eq!(add_twice(None), (vec![false, false], Vec::new()));
        let both = vec!["Receipt.png".to_owned(); 2];
        assert_eq!(add_twice(Some(Permission::Granted)), (vec![true; 2], both));
        fs::remove_file(picture).expect("the file of this test, which the phone has a copy of");
    }
}
