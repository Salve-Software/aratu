//! Signing in on a page of your own site, which ends at an address of the app. An account of somebody else, such
//! as Google, is for `sign_in` of `aratu::auth`.

use aratu::net::{Request, Result};
use aratu::prelude::*;
use aratu::system::{open_url, secret};
use aratu::web::Page;

const SITE: &str = "https://club.example";
const SIGNED_IN: &str = "my-club://signed-in";

pub(crate) fn sample() -> Element {
    let key = secret("club-key");
    let is_signing_in = signal(false);
    let content = one_of(
        move || (key.with(Option::is_some), is_signing_in.get()),
        move |state| match state {
            (true, _) => member(key, is_signing_in),
            (false, true) => sign_in(key),
            (false, false) => guest(is_signing_in),
        },
    );
    page("Sailing club").filled_by(content).into()
}

fn guest(is_signing_in: Signal<bool>) -> Element {
    empty_state("Who sails today?")
        .icon(icons::LOCK)
        .message("Members know.")
        .action("Sign in", move || is_signing_in.set(true))
        .into()
}

fn member(key: Signal<Option<String>>, is_signing_in: Signal<bool>) -> Element {
    let sign_out = move || {
        is_signing_in.set(false);
        key.set(None);
    };
    empty_state("Ana, Bo and you")
        .message("High tide is at six.")
        .action("Sign out", sign_out)
        .into()
}

fn sign_in(key: Signal<Option<String>>) -> Element {
    let problem = signal(None);
    let page = Page::private();
    page.stop_at([SIGNED_IN], move |address| {
        let answer = address.split_once('?').map_or("", |(_, answer)| answer);
        let request = key_for(answer.to_owned());
        spawn(async move {
            match request.await {
                Ok(new) => key.set(Some(new)),
                Err(error) => problem.set(Some(error.to_string())),
            }
        });
    });
    page.stay_within([SITE], open_url);
    let begin = move || {
        problem.set(None);
        page.load(format!("{SITE}/sign-in"));
    };
    begin();
    let why = move || problem.get().or_else(|| Some(page.load_error()?.message));
    let content = one_of(why, move |why| match why {
        Some(why) => error_state("The club does not answer")
            .message(why)
            .action("Try again", begin)
            .into(),
        None => page.element(),
    });
    let line = move || progress_bar(move || page.progress());
    let line = show(move || page.is_loading(), line);
    column()
        .child(content.flex(1.0))
        .child(line.absolute().top(0.0).left(0.0).right(0.0))
}

// What the address ends with, `code=…`, is good once and for the server alone, as the form that it is already.
async fn key_for(answer: String) -> Result<String> {
    let kind = "application/x-www-form-urlencoded";
    let request = Request::post(format!("{SITE}/key"), answer).header("Content-Type", kind);
    fetch(request).await?.ok()?.json()
}
