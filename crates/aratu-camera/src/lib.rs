//! Photos taken with the camera of the system, or in a live preview inside the app.
#![cfg_attr(
    any(target_vendor = "apple", all(target_os = "android", feature = "codes")),
    expect(
        unsafe_code,
        reason = "AVFoundation and UIKit are Objective-C, and the frames of Android are in Java"
    )
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(feature = "codes")]
mod codes;
#[cfg(target_os = "ios")]
mod system_camera;
mod test_camera;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod unsupported;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

pub use aratu_system::Permission;
use aratu_system::{ServicePermission, ask_for_file};
use aratu_ui::{Element, Headless, Signal, effect, fact_of_now, native, signal, step};

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_vendor = "apple")]
use apple as platform;
#[cfg(feature = "codes")]
pub use codes::show_code;
pub use test_camera::take_photos_with;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use unsupported as platform;

/// Why there is no photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("the camera is not on the screen, not allowed or missing")]
    Closed,
    #[error("the photo could not be taken")]
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Facing {
    #[default]
    Back,
    Front,
}

thread_local! {
    static PERMISSION: ServicePermission =
        const { ServicePermission::new(platform::permission, platform::request_permission) };
}

/// Returns whether the user lets the app use the camera. Reactive: it follows the settings.
pub fn permission() -> Permission {
    PERMISSION.with(ServicePermission::get)
}

/// Asks the user to allow the camera, if that is undecided.
pub async fn request_permission() -> Permission {
    aratu_system::request_permission(&PERMISSION).await
}

/// Opens the camera of the system, and returns the photo that the user takes, in the cache
/// directory. Desktops have none.
pub async fn open_camera() -> Option<PathBuf> {
    let open = |sender| {
        if Headless::is_running() {
            test_camera::open_camera(sender);
        } else {
            platform::open_camera(sender);
        }
    };
    step(|| ask_for_file("camera", open)).await
}

type Preview = Rc<RefCell<Option<platform::Preview>>>;
type Prepare = Rc<dyn Fn(&platform::Preview)>;
type Options = (Facing, bool, Option<Prepare>);

/// A camera with a live preview, which is open while its element is on the screen. It needs the
/// permission, and lives as long as the scope that created it.
#[derive(Clone, Copy)]
pub struct Camera {
    facing: Signal<Facing>,
    is_torch_on: Signal<bool>,
    prepare: Signal<Option<Prepare>>,
    preview: Signal<Preview>,
}

impl Camera {
    pub fn new(facing: Facing) -> Self {
        Self {
            facing: signal(facing),
            is_torch_on: signal(false),
            prepare: signal(None),
            preview: signal(Rc::default()),
        }
    }

    /// Returns the element with the preview, which covers it. Mount only one at a time.
    pub fn element(self) -> Element {
        let preview = self.preview.get_untracked();
        let shown = Rc::clone(&preview);
        effect(move || {
            let (facing, is_torch_on) = (self.facing.get(), self.is_torch_on.get());
            let prepare = self.prepare.get();
            if let Some(shown) = &*shown.borrow() {
                shown.set_facing(facing);
                shown.set_torch(is_torch_on);
                if let Some(prepare) = prepare {
                    prepare(shown);
                }
            }
        });
        if Headless::is_asked() {
            test_camera::show(self.facing);
        }
        let options = (
            self.facing.get_untracked(),
            self.is_torch_on.get_untracked(),
            self.prepare.get_untracked(),
        );
        native(platform::native_view(preview, options))
    }

    /// Takes a photo of what the preview shows, and writes it in the cache directory.
    pub async fn take_photo(self) -> Result<PathBuf, Error> {
        if Headless::is_asked() {
            return test_camera::take_photo(self.facing);
        }
        let preview = self.preview.get_untracked();
        let is_open = fact_of_now("camera is open", || preview.borrow().is_some());
        if !is_open {
            return Err(Error::Closed);
        }
        let photo = ask_for_file("photo", |sender| {
            if let Some(preview) = &*preview.borrow() {
                preview.take_photo(sender);
            }
        });
        photo.await.ok_or(Error::Failed)
    }

    pub fn facing(self) -> Facing {
        self.facing.get()
    }

    pub fn set_facing(self, facing: Facing) {
        self.facing.set(facing);
    }

    pub fn is_torch_on(self) -> bool {
        self.is_torch_on.get()
    }

    /// Lights the flash all the time, on cameras that have one.
    pub fn set_torch(self, is_on: bool) {
        self.is_torch_on.set(is_on);
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::{column, spawn};

    use super::*;

    #[test]
    fn a_camera_that_is_not_on_the_screen_takes_no_photo() {
        let result = signal(None);
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            let camera = Camera::new(Facing::Front);
            spawn(async move { result.set(Some(camera.take_photo().await)) });
            column()
        });
        app.settle();
        assert_eq!(result.get(), Some(Err(Error::Closed)));
    }

    fn answer<T: 'static>(ask: impl Future<Output = T> + 'static) -> Option<T> {
        let answer = Rc::new(RefCell::new(None));
        let told = Rc::clone(&answer);
        let ask = RefCell::new(Some(ask));
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            let (ask, told) = (ask.take().expect("one app"), Rc::clone(&told));
            spawn(async move { drop(told.replace(Some(ask.await))) });
            column()
        });
        app.settle();
        answer.take()
    }

    fn photo_of_test(name: &str) -> PathBuf {
        let photo = std::env::temp_dir().join(format!("{name}-{}.jpg", std::process::id()));
        std::fs::write(&photo, name).expect("a file");
        photo
    }

    #[test]
    fn a_test_gives_the_photo_that_the_camera_takes() {
        let photo = photo_of_test("camera");
        let given = photo.clone();
        take_photos_with(move || Some(given.clone()));
        aratu_system::answer_requests_with(Permission::Denied);
        assert_eq!(answer(open_camera()), Some(None), "it is not allowed");
        aratu_system::answer_requests_with(Permission::Granted);
        let copy = answer(async {
            let taken = open_camera().await.expect("a photo");
            (
                taken.extension().is_some_and(|it| it == "jpg"),
                std::fs::read(&taken).ok(),
                taken,
            )
        });
        let (is_jpeg, content, taken) = copy.expect("an answer");
        assert_eq!((is_jpeg, content.as_deref()), (true, Some(&b"camera"[..])));
        assert_ne!(taken, photo, "an app may delete what it gets");
        std::fs::remove_file(photo).expect("the file of this test");
    }

    #[test]
    fn a_preview_takes_a_photo_once_it_is_allowed_and_shown() {
        let photo = photo_of_test("preview");
        let given = photo.clone();
        take_photos_with(move || Some(given.clone()));
        aratu_system::answer_requests_with(Permission::Granted);
        let results = signal(Vec::new());
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            let camera = Camera::new(Facing::Back);
            spawn(async move {
                let before = camera.take_photo().await;
                request_permission().await;
                results.set(vec![before, camera.take_photo().await]);
            });
            column().child(camera.element())
        });
        app.settle();
        let is_taken: Vec<_> = results.with(|all| all.iter().map(Result::is_ok).collect());
        assert_eq!(is_taken, [false, true]);
        take_photos_with(|| None);
        std::fs::remove_file(photo).expect("the file of this test");
    }

    #[test]
    fn a_test_answers_for_the_user_and_nobody_takes_a_photo() {
        let answers = signal((Permission::Undecided, None));
        aratu_system::answer_requests_with(Permission::Granted);
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            spawn(async move {
                let allowed = request_permission().await;
                answers.set((allowed, Some(open_camera().await)));
            });
            column()
        });
        app.settle();
        assert_eq!(answers.get(), (Permission::Granted, Some(None)));
    }
}
