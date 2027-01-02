# A first app

This guide builds a shopping list with three screens, for iOS, Android and the desktop. The finished
app is [`examples/shopping`](../examples/shopping), and every piece of code here is taken from it.

It assumes that you know Rust, and nothing about Aratu.

## 1. Install

You need stable Rust, 1.95 or newer. For phones you also need

- iOS: a Mac with Xcode, and `rustup target add aarch64-apple-ios-sim`
- Android: the SDK with the NDK, a JDK, and `rustup target add aarch64-linux-android`

Then the tool of Aratu, which makes apps, runs them and builds them for the stores:

```sh
curl -fsSL https://raw.githubusercontent.com/Salve-Software/aratu/main/scripts/install.sh | sh
aratu doctor
```

`aratu doctor` lists what it found for each platform, and what is missing. The page of
[each version](https://github.com/Salve-Software/aratu/releases) also has the line that builds the tool with
cargo, and `| sh -s -- 0.2.0-beta.1` takes that beta.

## 2. Create and run

```sh
aratu new shopping
cd shopping
aratu run
```

A window opens with a claw that snaps, and under it is how much of a frame that takes. Change a text in
`src/welcome.rs` and save: the running app takes the new code in less than a second. `aratu run ios
android` runs it on both phones at the same time.

That screen is there to be replaced: call your own in `app`, in `src/lib.rs`, and delete `src/welcome.rs`
and its folder.

If the new code does not build, the app goes on with the old one and shows the errors. To know what
something on the screen is, type `i` and Enter in the terminal and tap it: the app tells its size,
its padding and the line of the code that makes it.

If Aratu itself breaks, and not your app, the terminal says so and in which line. `b` and Enter open a page of
GitHub that reports it, filled in without a name of your code. You read it, and send it or not.

All that is done in the app is kept, each time that it opens, and also if it ends in a panic. In another
terminal, `aratu replay` plays the last session again with the code as it is now, and tells it:

```text
    5.18 s  submits what is written
            + "2 to buy", "Bread"
            - "1 to buy"
    6.65 s  taps the row "Milk" (src/list.rs:54) at 206, 243
```

It needs no window and no phone. `--pictures` draws the app after each of these, and `--at 2.5` shows it
at one moment.

The app is a library, so that phones can load it. `src/lib.rs` has its entry point, and `Cargo.toml`
its name, identifier and icon. The ready-made components and the disk are features, and `serde` is
for what is kept:

```toml
[dependencies]
aratu = { path = "…", features = ["components", "system"] }
serde = { version = "1", features = ["derive"] }
```

## 3. Describe a screen

An interface is a tree of elements, made by functions. `use aratu::prelude::*;` brings them into a
file. `column` and `row` arrange their children as flexbox does, and the components are made of
them:

```rust
let remove = button(words::remove())
    .kind(ButtonKind::Danger)
    .on_tap(take_away);
let fields = card()
    .child(text_field(name).label(words::name()))
    .child(stepper)
    .child(remove);
page(words::item()).child(fields).into()
```

This app is in two languages, so it takes what it says from `src/words.rs`, which is part 9. One in a
single language writes it in place, as `page("Item")`.

A `page` is a whole screen: a bar with a title, and its children in what scrolls. It keeps clear of
the notch, of the bars of the system and of the keyboard. There are no classes and no macros: a
component of your own is a function that returns an `Element`. `examples/components` is a gallery
with all the ready-made ones, each beside its code.

The components have the colors of a theme, for light and for dark mode. `Config` takes them for what
is behind the app, and for texts with no color of their own:

```rust
fn look() -> Config {
    Config {
        title: words::shopping().into(),
        size: (420.0, 800.0),
        languages: aratu::languages!(),
        ..Theme::default().config()
    }
}
```

Sizes are in points. An element takes its content's size, or a share of the free space with `flex`.
If there is too little room, a size in points is kept and the rest gives way: a text wraps, and a
list is as short as the room that is left, and scrolls. The root of the app and the screens of a
`stack` take all of the room by themselves.

`gap` keeps children apart from each other, `padding` from the edges, and `margin` a single element
from what is around it. With `length`, all of them can be a part of the room around, as in
`.length(Side::PaddingLeft, Length::Fraction(0.05))`. A screen that is no `page` keeps clear of what
the phone covers with `.padding_edges(safe_area)`, which changes as the keyboard comes and goes.

## 4. Change it

A `signal` is a value that the interface follows. Give it to an element instead of a value, or give
a closure that reads some: the closure runs again whenever a signal that it reads changes:

```rust
.child(step("−").on_tap(move || count.update(|count| *count = (*count - 1).max(1))))
.child(body(count))
.child(step("+").on_tap(move || count.update(|count| *count += 1)));
```

Three things to know:

- **The function of a component runs once.** Only its closures run again, so read signals inside of
  them. `body(count.get())` would show the first value forever, and the terminal tells its line once
  the signal changes. What is meant to be read once is read with `get_untracked`.
- Signals are `Copy`, and belong to the element that was being built. They end with it.
- `memo` is a value made from others, computed when one of them changes. `effect` runs code when a
  signal changes, for what is not on the screen.

```rust
let left =
    memo(|| store::items().with(|items| items.iter().filter(|item| !item.is_bought).count()));
```

## 5. Keep it

`persisted` is a signal that is kept on the disk. The same key gives the same signal everywhere, so
this is all of the app's store:

```rust
pub(crate) fn items() -> Signal<Vec<Item>> {
    persisted("items", Vec::new())
}
```

```rust
pub(crate) fn edit(id: u64, change: impl FnOnce(&mut Item)) {
    items().update(|items| {
        if let Some(item) = items.iter_mut().find(|item| item.id == id) {
            change(item);
        }
    });
}
```

All of the list is written at each change. An app with thousands of rows wants a database, which is a
library: `aratu docs libraries`. Tokens and passwords go in `secret`, which the system encrypts.

## 6. Show a list

`list_of` makes a row for each item, and tells them apart by a key. When the items change, it adds,
moves and removes only what is different, and it mounts only the rows near the visible part:

```rust
let items = list_of(
    visible_items,
    |item| item.id,
    move |item| item_row(item, screens),
);
```

A row is built once for its key, and gets a signal of its item, which it reads where it shows it:

```rust
fn item_row(item: Signal<Item>, screens: Stack<Screen>) -> Element {
    let id = item.get_untracked().id;
    let open = move || screens.push(Screen::Item(id));
    let row = list_row(move || item::title_of(&item.get()))
        .trailing(icon_button(icons::EDIT, words::edit(), open))
        .on_tap(move || store::edit(id, |item| item.is_bought = !item.is_bought));
```

The list goes under the edge of the phone, and rests clear of it, because it fills its page:

```rust
page(words::shopping())
    .action(icons::SETTINGS, words::settings(), open_settings)
    .filled_by(column().child(header()).child(items.flex(1.0)))
    .into()
```

`each` does the same for the children of any element, all of them mounted, as for the photos of a
card.

## 7. Go from screen to screen

Screens are the values of an enum, on a stack:

```rust
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Screen {
    List,
    Item(u64),
    Settings,
}
```

```rust
let screens = Stack::saved("screens", Screen::List);
```

The element that `app` returns is that stack, with what each of them looks like:

```rust
stack(screens, move |screen| match screen {
    Screen::List => list::screen(screens),
    Screen::Item(id) => item::screen(id),
    Screen::Settings => settings::screen(),
})
```

`screens.push` opens one, and `go_back` leaves it. The button in the bar of a `page` does that too,
and so do the gestures and buttons of each phone. `saved` keeps the open screens when the system
ends the app out of sight, and also when `aratu run` reloads it, so you stay where you are while you
work.

## 8. Ask a server

`fetch` sends a request through the system. It is a future, and `spawn` runs futures on the thread
of the interface, where they can set signals:

```rust
async fn import(address: String) -> Result<usize> {
    let names: Vec<String> = fetch(address).await?.ok()?.json()?;
    for name in &names {
        store::add(name);
    }
    Ok(names.len())
}
```

```rust
let load = move || {
    is_loading.set(true);
    spawn(async move {
        result.set(match import(address.get_untracked()).await {
            Ok(count) => words::items_added(count),
            Err(error) => error.to_string(),
        });
        is_loading.set(false);
    });
};
```

A future that is spawned while a screen is described ends with it. One that a tap spawns, as here,
goes on after the screen was left: the items are added, and what it sets on the screen is ignored.
Work that takes long goes to another thread with `background`, which is awaited in the same way.

On Android an app has no network without this in its `Cargo.toml`, where `aratu new` writes it:

```toml
[package.metadata.aratu.android]
permissions = ["android.permission.INTERNET"]
```

## 9. Say it in another language

The languages of an app are in its `Cargo.toml`, and what it says in each of them side by side:

```toml
[package.metadata.aratu]
name = { en = "Shopping", ar = "التسوق" }
languages = ["en", "ar"]
```

```rust
aratu::words! {
    shopping { en: "Shopping", ar: "التسوق" }
    settings { en: "Settings", ar: "الإعدادات" }
```

Each word is a function: `words::shopping()`, or `words::to_buy(3)` where something is counted. What one
language lacks does not compile, nor does a value that it leaves out, so a language can be added by
somebody who does not know the app. The phone chooses the one that its user reads, and offers all of them in its settings.

An app in Arabic, Hebrew, Persian or Urdu is mirrored by itself: rows begin at the right, screens come
from the left, and `icons::BACK` points the other way. `left` is where a line begins, in each app, so
nothing is written twice. What has a left side of its own, as a player or a map, says `.left_to_right()`.
In a test, `Headless::set_locale("ar")` comes before the app is opened. `aratu docs languages` has the
rest, and `aratu docs dates` how days, numbers and prices are written.

## 10. Test it

`Headless` is the app on a phone without a screen, used as a person would. Servers and permissions
answer what the test tells them:

```rust
#[test]
fn what_is_bought_can_be_hidden() {
    let mut app = open();
    add(&mut app, "Milk");
    app.tap("Milk");
    app.tap("Settings");
    app.settle();
    app.tap("Hide what is bought");
    app.go_back();
    app.settle();
    assert!(app.find("Milk").is_none());
}
```

`Headless::launch(run)` opens it by the function that opens a window otherwise, on a phone of 390 by
844 points with nothing on its disk. A keyboard covers the bottom while a field is written in, and
`tap` refuses what is under it, as nobody could touch that. A finger scrolls to what is further
down before it taps it, and `app.scroll_to("Row 300")` looks for a row of a long list, which is made
as it comes in sight. `app.relaunch(run)` closes the app and opens it again, where what was
kept has to be found, and `app.restart(run)` does it as the system ends an app that nobody looks at.
`app.save_picture(file)` writes what is on the screen. Elements are found by what a screen reader
would say, so an app that is tested this way is also one that can be used with VoiceOver and
TalkBack.

`net::respond_with` answers for the servers once time passes: `launch` ends with what the app shows
while it waits, and `settle` with the answer. `net::respond_after` is a slow server, and
`net::reach_servers` lets a test ask real ones. A web page loads from the servers of the test too, and
`web::follow_link` taps a link in it. `Headless::open_link` opens the app with a link, and
`system::opened`, `system::shared` and `system::copied` tell what the app gave to others. Measure
time with `now()`, not with `Instant::now()`: in a test it goes on with `app.advance(seconds)`.

What you did not think of, `explorer` tries. It uses the app by itself for a few seconds, on small
phones, with large letters, in the dark, and with a server that is slow or fails. The test ends with
what is wrong, each with its line, what to do, and a test that shows it:

```rust
#[test]
fn nothing_is_wrong_on_any_phone() {
    explorer::explore(run);
}
```

It is a feature of `aratu` for tests alone, under `[dev-dependencies]` in `Cargo.toml`, so nothing of it
is in an app that ships. `aratu docs explorer` has the rest.

A session that `aratu run` kept is a test as it is, so a mistake that somebody saw on a phone is one in a
minute. Copy its file from `target/aratu/sessions`:

```rust
#[test]
fn what_somebody_hid_on_a_phone_is_hidden() {
    let mut replay = Replay::open("tests/hidden.aratu", run);
    replay.play();
    assert!(replay.find("Milk").is_none());
    assert!(replay.find("Bread").is_some());
}
```

It has the touches, the answers of the servers, the clock, the language and the files of then. The app may
have changed since: a finger finds what it touched by what that says, also in another place, and `play`
fails if it is gone. `replay.go_to(time)` goes to a moment, forward or back, and then `find`, `read` and
`picture` tell what there is.

`app.needs_frames()` tells whether something that moves needs the app in each frame. What only
moves, fades or turns does not: the compositor plays it, also while the app is busy.

`app.heaviest_frame()` counts what the frame with the most to do had to make: elements, texts and
closures. That is the same on each computer, which time is not. After a tap or a scroll,
`let frame = app.heaviest_frame(); assert!(frame.elements < 100, "{frame}");` fails on the day that
a change makes all rows of a long list at once, and names their line.

`app.assert_looks_like("tests/home.png")` compares the whole screen with a picture kept beside the
tests. `ARATU_WRITE_PICTURES=1 cargo test` makes the picture, and makes it again after a change that
was meant. When it fails, the screen is left in `tests/home.new.png`. The processor draws it, so it
needs no simulator and no GPU. Letters come from the fonts of the system, so a picture is for the
system it was made on. `app.save_picture("home.png")` just writes it, for you to look at.

## 11. Show it on the home screen

A widget is a function too, which the phone calls while the app is closed. It is behind the feature `widgets`, and has
nothing of the app but what that gives it, by a name. This one gets the items each time that they change:

```rust
effect(|| widgets::put(ITEMS, &store::items().get()));
```

```rust
pub(crate) fn to_buy(place: &mut Place) -> Element {
    let mut items: Vec<Item> = widgets::get(ITEMS).unwrap_or_default();
    items.retain(|item| !item.is_bought);
    let rows = if place.size() == Size::Large { 9 } else { 3 };
    let row = |item: &Item| {
        let title = body(item::title_of(item)).max_lines(1);
        link(format!("shopping://item/{}", item.id), title)
    };
    column()
        .padding(16.0)
        .gap(8.0)
        .child(heading(words::to_buy(items.len())))
        .children(items.iter().take(rows).map(row))
}
```

`src/lib.rs` names it, after the function that has the `Config`, and `Cargo.toml` tells the phones what to call it in
the list where a user finds it:

```rust
aratu::widgets!(look, to_buy);
```

```toml
[[package.metadata.aratu.widgets]]
name = "to_buy"
title = { en = "To buy", ar = "للشراء" }
about = { en = "What is left on the list", ar = "ما تبقى في القائمة" }
```

It is a picture, in which a tap opens the app. A part of it can be a `link`, which the app hears of as of any other
that opens it, by `links = ["shopping"]` in `Cargo.toml` and this above its `stack`:

```rust
on_link(move |link| {
    if let Some(Ok(id)) = link.split("item/").nth(1).map(str::parse) {
        screens.set([Screen::List, Screen::Item(id)]);
    }
});
```

A test sees it with what the app gave, and `save_picture` shows it to you:

```rust
let widget = shown(look, to_buy, Size::Small);
assert_eq!(widget.read(), ["1 to buy", "Bread"]);
```

`aratu docs widgets` tells the rest, as of widgets that change with the clock.

## 12. Build it

| Command                         | Result                                        |
| ------------------------------- | --------------------------------------------- |
| `aratu build android`           | an `.apk`, to install on phones               |
| `aratu build android --store`   | an `.aab`, for Google Play                    |
| `aratu build android --library` | an `.aar`, for another app to show this one   |
| `aratu build ios`               | an app for the simulator                      |
| `aratu build ios --store`       | an `.ipa`, for the App Store and TestFlight   |
| `aratu build ios --library`     | an `.xcframework`, for another app to show it |
| `aratu build desktop`           | an app for the Mac                            |

Each prints the path of the result. The stores take only what is signed.

For Google Play, make a key once and keep it safe, because an update has to be signed with the same
one:

```sh
keytool -genkeypair -keystore upload.jks -alias upload -keyalg RSA -keysize 2048 -validity 10000
export ARATU_KEYSTORE=$PWD/upload.jks ARATU_KEYSTORE_PASSWORD=…
aratu build android --store
```

For the App Store, make a distribution certificate and a provisioning profile of the app in the site
for developers of Apple. `security find-identity -v` shows the name of the certificate:

```sh
export ARATU_SIGNING_IDENTITY="Apple Distribution: …"
export ARATU_PROVISIONING_PROFILE=$PWD/shopping.mobileprovision
aratu build ios --store
```

An app that only makes sense upright says so in its `Cargo.toml`, with `orientation = "portrait"` under
`[package.metadata.aratu]`, or `"landscape"`. On a tablet it turns all the same, as both systems want it.

The screen that a phone shows until the app has drawn one has the color of the theme. For an app with
another one, or with a logo there, it goes under `[package.metadata.aratu.launch]`: `aratu docs start`.

Apple asks what an app collects, and why it calls some functions of the system. For those of Aratu it
has the answers. Data that your app sends to you, and functions that your other crates call, go in a
`PrivacyInfo.xcprivacy` of your own, which is added to them. `aratu build ios --store` tells you if a
reason is missing:

```toml
[package.metadata.aratu.ios]
privacy = "PrivacyInfo.xcprivacy"
```

An app that is in the stores already keeps the identifier that it has in each. The App Store takes
dashes in them and Google Play underscores, so there may be two, in `Cargo.toml`:

```toml
[package.metadata.aratu.ios]
identifier = "com.example.my-notes"

[package.metadata.aratu.android]
identifier = "com.example.my_notes"
```

A build for release does not have the names of its functions, which would make it larger. They are
left beside it, in `shopping.symbols`. Keep them for each version that you publish: they put the
names back in the report of a crash, and the bundle has them for the reports of Google Play.

```sh
aratu symbolicate crash.txt --symbols shopping.symbols
```

An app hears of its own crashes at the next start, with `on_crash`: `aratu docs system`.

An error that is out needs no new version in the stores. With the feature `updates` the app fetches what changed in
its code from an address of yours, has it from its next start on or at once, and goes back by itself if that breaks it.
`aratu patch android` makes such an update: `aratu docs updates`.

An app that exists, in Swift, Kotlin or React Native, can have a screen made with Aratu among its
own, and an app of Aratu an activity of its own: `aratu docs existing-app`.

SDKs of others, such as those for payments and maps, and what else is in Swift or
Java are named in `Cargo.toml`, and the tool puts them in the app: `aratu docs sdks` tells how on iOS, and
`aratu docs sdks-android` on Android.

## Where to look next

| To                                                  | Use                                                  | Example        |
| --------------------------------------------------- | ---------------------------------------------------- | -------------- |
| pick from the ready-made controls                   | feature `components`                                 | `components`   |
| animate                                             | `spring`, `animate`, `Transition`, `animate_layout`  | `cards`        |
| hear the end of an animation, or pause or stop it   | the `Animation` that `animate` returns               |                |
| play a Lottie file, the animation of a designer     | feature `lottie`: `lottie`, `looping`, `progress`    | `samples`      |
| fly an element from one screen to another           | `shared_element`                                     | `gallery`      |
| fade one screen into another, or move it your way   | `Stack::transition`, `StackTransition`, `Curve`      |                |
| say how screens follow the back gesture of Android  | `Stack::back_look`, `BackLook`                       |                |
| fill a bar from nothing, or mirror an element       | `scale_axes`                                         |                |
| start with several screens, or replace them         | `Stack::with_screens`, `Stack::set`                  |                |
| show an icon of ours, of yours or of Apple          | `icon`, `icons::STAR`, `Icon::new`, `Icon::system`   | `components`   |
| show an image in one color                          | `image`, `tint`, `ImageSource::system`               |                |
| show the system's icons in one scale, as in a bar   | `ImageSource::size_beside_text`                      |                |
| show an image at its own size                       | `Fit::Center`, `pixels_per_point`                    |                |
| show a button where an image did not come           | `image_state`                                        |                |
| have the picture of the next page before it opens   | `preload_image`                                      |                |
| cut, scale or turn a photo, and write it to a file  | `images`, `background`                               |                |
| handle drags and pinches                            | `on_pan`, `on_held_pan`, `on_pinch`                  | `photo`        |
| show data as lines, bars, a donut or a sparkline    | feature `charts`: `chart`, `donut_chart`, `sparkline` | `samples`      |
| let somebody write with styles, lists and names     | feature `writing`: `rich_area`, `format_bar`         | `notes`, `samples` |
| show Markdown or HTML                               | feature `writing`: `rich_text`, `RichText`           | `samples`      |
| draw a ring, a shape or a chart of your own         | `canvas`, `text`, `measure_text`, `image`            | `drawing`      |
| follow each finger yourself, to draw or to play     | `on_touch`                                           | `drawing`      |
| let touches go through a veil or a badge            | `hit_test(HitTest::Nothing)`                         |                |
| turn a button, or a whole form, off for a while     | `disabled`                                           |                |
| put content over a picture that fills its card      | `absolute`, `inset`, and `relative` for the content  |                |
| recognize a gesture of your own in a list           | `on_touch_within`                                    |                |
| show a long list                                    | `list_of`, `list`, `measured_list`                   | `list`, `mail` |
| show photos or products side by side                | `columns`, `columns_at_least`                        | `gallery`      |
| keep the header of a section at the top             | `headers`, `sticky_headers`                          |                |
| show a conversation, over the keyboard              | `stick_to_end`, `keyboard_dismiss`                   | `chat`         |
| put a panel of your own in place of the keyboard    | `hide_keyboard`, `show_keyboard`                     | `chat`         |
| open a list at a row, and keep it in place          | `anchored`, `keys`                                   |                |
| show a shelf of cards, from left to right           | `horizontal`, `snap_every`                           |                |
| show photos over the whole screen, one by one       | `horizontal`, `paged`                                |                |
| show a table or a plan that scrolls both ways       | `both_ways`, `position_across`                       |                |
| scroll through rows of several kinds                | `kinds`                                              |                |
| scroll something only from the app, or not now      | `scroll_locked`, `position`                          |                |
| go to the end of a list, or to its top              | `scroll_to`, `scroll_to_top`                         |                |
| scroll under a header or a tab bar                  | `content_insets`                                     | `gallery`      |
| put the system's glass or blur behind a bar         | `material`, with a `background` for the others       | `gallery`      |
| load more near the end of a list                    | `near_end`, `near_start`                             | `chat`         |
| load a list again when it is pulled                 | `refreshable`, or `pull` for a look of your own      | `components`   |
| delete or archive a row with a swipe                | `swipeable`, `swipe_action`                          | `notes`        |
| let the user put rows in order                      | `reorderable`, `reorder_handle`                      | `tasks`        |
| let cards go from list to list, or into the trash   | `Board`, `reorderable_on`, `drop_zone`               | `samples`      |
| close the gap that a row leaves                     | `animate_layout`, `Transition::height_fraction`      | `notes`        |
| close a menu when something else is pressed         | `on_press_outside`                                   |                |
| open a sheet, half or whole, over a list            | `sheet`, `stops`, `on_inner_drag`                    | `components`   |
| give a sheet another look, as that of iOS 26        | `SheetLook`, `material`                              | `components`   |
| keep rows in a database                             | a crate such as `rusqlite`, `aratu docs libraries`   |                |
| notify, take photos, share, sign in                 | features `notifications`, `camera`, `system`, `auth` | `services`     |
| tell the user of something from your server         | feature `push`: `token`, `on_message`, `aratu push`  | `push`         |
| look for news while the app is closed               | feature `refresh`: `on_refresh`, `refresh_every`     | `push`         |
| show something on the home screen of the phone      | feature `widgets`: `Place`, `put`, `get`, `link`     | `shopping`     |
| ask for the face, the finger or the code of the user | feature `biometrics`: `authenticate`                 | `services`     |
| bring a film or send photos while the app is away   | feature `transfers`: `download`, `upload`            | `samples`      |
| know where the phone is, once or as it moves        | feature `location`: `find`, `follow`                 | `services`     |
| show places on a map, a way or a zone               | feature `maps`: `map`, `pins`, `line`, `area`        | `samples`      |
| let the user pick files, or keep one                | `system::pick_files`, `system::save_file`            | `services`     |
| have the photo, also if Android ended the app       | `resumable`, `step`                                  | `services`     |
| show a PDF in the app                               | feature `pdf`: `Document`, `pdf`                     | `services`     |
| show another file, as a table or a letter           | `system::open_file`                                  | `services`     |
| let the user choose one of their contacts           | `system::pick_contact`                               | `services`     |
| offer an appointment to the user's calendar         | `system::Appointment`                                | `services`     |
| show a QR code, or the bars of a product            | feature `codes`: `qr_code`, `bar_code`               | `services`     |
| scan a code, or find those in a photo               | feature `codes`: `on_code`, `read_codes`             | `services`     |
| share a receipt or a card as a picture              | `images::picture`, `system::share_file`              | `samples`      |
| add a picture to the photos, or copy it             | `system::save_to_photos`, `system::copy_image`       | `services`     |
| play an episode, a bell or a film                    | feature `media`: `Player`, `Sound`, `video`          | `samples`      |
| record a note that is spoken                        | feature `microphone`: `Recorder`                     | `services`     |
| have addresses open the app, also those of a site   | `links` in `Cargo.toml`, `on_link`                   | `services`     |
| know if another app opens an address                | `system::can_open_url`, `opens` in `Cargo.toml`      | `services`     |
| open an address, and know if an app took it         | `system::open_url`, `system::try_open_url`           | `services`     |
| read an answer as it arrives, or keep a socket open | `fetch(…).stream()`, `net::WebSocket`                |                |
| show a web page                                     | feature `web`                                        | `browser`      |
| sign in or pay on a web page, and know when it ends | `Page::private`, `stop_at`                           | `samples`      |
| keep a web page in its site, or hear what it says   | `stay_within`, `on_message`                          | `browser`      |
| fade a list out at its ends, or shape a picture     | `mask`                                               | `masks`        |
| fill with colors that follow each other             | `gradient`, `Gradient::between`                      | `masks`        |
| round one corner more than another                  | `corner_radius`                                      |                |
| lift a card, or make a hollow in the screen         | `shadow`, `inner_shadow`                             | `drawing`      |
| lift an image by its shape                          | `drop_shadow`                                        | `masks`        |
| choose the keyboard of a field, and its capitals    | `keyboard`, `capitalize`                             |                |
| fill in passwords, codes and addresses, or save one | `secure`, `autofill`, `passwords` in `Cargo.toml`    | `samples`      |
| paste with a button, which asks nobody              | `paste_button`                                       | `components`   |
| keep the system from correcting what is typed       | `autocorrect`                                        |                |
| select text in a field                              | `selection`                                          |                |
| put the signs of a phone number or a card by itself | `masked_field`, `masked`                             | `samples`      |
| color the caret and what is selected apart          | `tint`, `selection_color`                            |                |
| color what an empty field says                      | `placeholder_color`                                  |                |
| have the lines of a text reach both sides           | `justified`                                          |                |
| cut a text at a number of lines                     | `max_lines`, `without_ellipsis`                      |                |
| have a text in the lines a `TextView` would give it | `snap_letters`, `optimal_line_breaks`                |                |
| lay children out by rules of your own               | `arrange`                                            |                |
| have dark colors, or let the user choose them       | `dark_background`, `light_dark`, `set_appearance`    | `components`   |
| show a view of the system, in a list                | `native`, `contain_drags`                            | `views`        |
| have a screen in an app that exists                | `given`, `answer`, and `aratu docs existing-app`     | `notes`        |
| write a crate for other apps                       | `FirstAnswer`, `listen`, and `aratu docs libraries`  |                |
| change elements by hand, from a tree of your own    | `Node`                                               |                |
| animate an element that is changed by hand          | `Node::set_scale` and others, `animate`              |                |
| make many copies of an element by hand              | `Template`                                           |                |
| know why something works as it does                 | [`docs/adrs`](adrs)                                  |                |
