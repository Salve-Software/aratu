//! The files that the user of a headless app picks and keeps, which a test decides.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use aratu_ui::{Headless, on_test_phone};

use crate::files::place_for;

type Picker = Rc<dyn Fn(&[&str]) -> Vec<PathBuf>>;
type Keeper = Rc<dyn Fn(&str) -> bool>;

thread_local! {
    static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
    static KEEPER: RefCell<Option<Keeper>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct Saved(Vec<PathBuf>);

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

pub(crate) fn save(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default();
    let content = fs::read(path);
    let content = content
        .unwrap_or_else(|error| panic!("there is no file to save at {}: {error}", path.display()));
    let keeper = KEEPER.with_borrow(Clone::clone);
    let is_kept = keeper.is_none_or(|is_kept| is_kept(&name.to_string_lossy()));
    if is_kept {
        on_test_phone(|Saved(files)| {
            let folder = Headless::directory()
                .join("saved")
                .join(files.len().to_string());
            let copy = folder.join(name);
            let kept = fs::create_dir_all(&folder).and_then(|()| fs::write(&copy, content));
            kept.expect("the disk of the phone");
            files.push(copy);
        });
    }
    is_kept
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Config, Element, column, signal, spawn};

    use super::*;
    use crate::{cache_directory, pick_file, pick_files, save_file};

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
}
