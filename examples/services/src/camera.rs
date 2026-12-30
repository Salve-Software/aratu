//! Photos from the camera app, and a viewfinder inside the app, which reads codes.

use std::path::PathBuf;

use aratu::camera::{Camera, Facing, open_camera, permission, request_permission};
use aratu::components::{ButtonKind, button, list_row, page};
use aratu::{
    Element, Fit, Rgba, Signal, Stack, column, image, resumable, row, show, signal, spawn,
    system_bars,
};

use crate::codes::KINDS;
use crate::permission::permission_row;
use crate::{Message, Screen, section};

pub(crate) fn section_with(message: Message, screens: Stack<Screen>) -> Element {
    let photo: Signal<Option<PathBuf>> = signal(None);
    let take = resumable("photo", move || async move {
        if let Some(taken) = open_camera().await {
            photo.set(Some(taken));
        }
    });
    let take = list_row("Take a photo")
        .chevron()
        .on_tap(move || take.start());
    let open = list_row("Open the viewfinder").chevron().on_tap(move || {
        spawn(async move {
            if request_permission().await.is_granted() {
                screens.push(Screen::Viewfinder);
            } else {
                message.set(Some("The camera is not allowed".into()));
            }
        });
    });
    let taken = show(
        move || photo.with(Option::is_some),
        move || {
            let source = photo.get_untracked().unwrap_or_default();
            let picture = image(source)
                .size(160.0, 160.0)
                .fit(Fit::Cover)
                .radius(12.0)
                .accessibility_label("The photo that you took");
            column().padding(16.0).child(picture)
        },
    );
    let allow = permission_row("Use the camera", permission, request_permission);
    column()
        .child(section("Camera", [allow, take.into(), open.into()]))
        .child(taken)
}

pub(crate) fn viewfinder(message: Message) -> Element {
    let camera = Camera::new(Facing::Back);
    camera.on_code(KINDS, move |code| message.set(Some(code.text)));
    let is_taking = signal(false);
    let taken: Signal<Option<PathBuf>> = signal(None);
    let take = move || {
        is_taking.set(true);
        spawn(async move {
            match camera.take_photo().await {
                Ok(photo) => taken.set(Some(photo)),
                Err(error) => message.set(Some(error.to_string())),
            }
            is_taking.set(false);
        });
    };
    let flip = move || {
        camera.set_facing(match camera.facing() {
            Facing::Back => Facing::Front,
            Facing::Front => Facing::Back,
        });
    };
    let last = show(
        move || taken.with(Option::is_some),
        move || {
            image(move || taken.get().unwrap_or_default().into())
                .size(56.0, 56.0)
                .fit(Fit::Cover)
                .radius(8.0)
        },
    );
    let controls = row()
        .shrink(0.0)
        .center()
        .gap(12.0)
        .padding(16.0)
        .child(row().size(56.0, 56.0).child(last))
        .child(button("Take a photo").busy(is_taking).on_tap(take))
        .child(button("Flip").kind(ButtonKind::Secondary).on_tap(flip));
    let content = column()
        .background(Rgba::BLACK)
        .child(camera.element().flex(1.0))
        .child(controls)
        .child(column().height(|| system_bars().bottom));
    page("Viewfinder").filled_by(content).into()
}
