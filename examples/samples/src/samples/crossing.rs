//! Animations of Lottie files: a boat that rocks while something is sent, and a check mark that draws itself
//! once it is there. Both have the color of the theme where the files have one of their own.

use std::time::Duration;

use aratu::lottie::lottie;
use aratu::prelude::*;

const BOAT: &[u8] = include_bytes!("../../assets/boat.json");
const CHECK: &[u8] = include_bytes!("../../assets/check.json");

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Ready,
    Sending,
    Sent,
}

pub(crate) fn sample() -> Element {
    let step = signal(Step::Ready);
    let send = move || {
        step.set(Step::Sending);
        spawn(async move {
            sleep(Duration::from_secs(2)).await;
            step.set(Step::Sent);
        });
    };
    let boat = move || {
        let boat = lottie(BOAT)
            .looping()
            .playing(move || step.get() == Step::Sending);
        boat.color("Sail", theme::accent).height(140.0)
    };
    let check = move || {
        let check = lottie(CHECK).color("Disc", theme::accent);
        check.height(140.0).label("Sent")
    };
    let is_sent = move || step.get() == Step::Sent;
    let picture = one_of(is_sent, move |is_sent| {
        let picture = if is_sent { check() } else { boat() };
        row().height(160.0).center().child(picture)
    });
    let told = move || match step.get() {
        Step::Ready => "Nine photos of the crossing",
        Step::Sending => "On the way…",
        Step::Sent => "All of them are there",
    };
    let is_busy = move || step.get() == Step::Sending;
    let action = button(move || if is_sent() { "Send them again" } else { "Send" });
    let card = card()
        .child(picture)
        .child(body(told).text_align(TextAlign::Center));
    page("Crossing")
        .child(card)
        .child(action.on_tap(send).disabled(is_busy))
        .into()
}
