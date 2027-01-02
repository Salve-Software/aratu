# What to know of each topic

`scripts/list_api.py` puts these lines before the functions of each topic, in `docs/API.md` and so
in `aratu docs`. They say what the lines of the functions do not: where to begin, and what goes
wrong.

## elements

A screen is a tree of elements, which functions return: `column().gap(8.0).child(text("Hi"))`. Look
in `components` first: pages, buttons, rows of a list, cards and fields are ready-made there. What
comes and goes is in a `show`, what there is for each item in an `each`, and one of several states,
such as loading, failed and there, in a `one_of`. A text that is `None` takes no room.

## layout

As flexbox in CSS. `flex(1.0)` takes the room that is left, and the children of a `column` are as
wide as it is. What has to cover the padding of its column, as a photo at the top of a card, is
`.edge_to_edge()`, unless a signal gives that padding, as the safe area. A `page`, of `components`,
scrolls and keeps clear of the notch, the bars and the keyboard by itself. A screen without one
takes `.padding_edges(safe_area)`. `aratu docs poster` has words over a picture, labels that wrap
and a button that stays at the bottom.

## texts

`title`, `heading`, `body` and `caption` of `components` have the sizes and the colors of the theme.
Letters grow as the user asks the system for, so give a text no height: it wraps, and pushes the
rest. Only what has no room to grow, such as an icon in a bar of your own, gets a bound, with
`.max_text_scale(1.4)`. The usual icons are there, as `icon(icons::STAR)`, and `components` lists
them. Another one is an SVG file in one color, such as those of Lucide or Feather: `Icon::new` takes
its text, by `include_str!` or written there. `icons::STAR.filled()` is the star that was given.

## colors

The colors of the theme are given with no parentheses, and follow light and dark mode then:
`.background(theme::surface)`. So does one of your own, as
`light_dark(Rgba::hex(0xffffff), Rgba::hex(0x18201e))`. A color that is read at once stays as it
was, but in a closure it follows: `.background(move || theme::accent().with_opacity(0.1))`.

An image has a size, shows its `background` until it is there, and has over it what is its child.
A GIF, a WebP or a PNG with several frames moves by itself, and rests while nobody sees it. In a test
its next frame comes with `advance`. The image of the next page can be loaded ahead, with
`preload_image`. One from a server that was lost with the network loads again by itself with it. It
tells a signal how far it is, which asks for it again once that is `Loading`:

```rust
let state = signal(ImageState::Loading);
let failed = move || state.get() == ImageState::Failed;
let try_again = move || button("Try again").on_tap(move || state.set(ImageState::Loading));
image(ImageSource::url(photo))
    .size(320.0, 200.0)
    .background(theme::field)
    .image_state(state)
    .center()
    .child(show(failed, try_again))
```

## gestures

What is tapped and is no button or row shows it with `.fade_on_press()`, as
`card().fade_on_press().on_tap(open)`.

Ready-made: `swipeable`, `refreshable`, `sheet` and `slider` in `components`, `reorderable` in
`lists`, and `zoomable` here, which is all that a photo needs. `on_pan` hears a drag along its axis
and leaves the others to what scrolls: `x.update(|x| *x += pan.step[0])` goes along with the finger.
`on_touch` takes the finger as it goes down, so that nothing scrolls: to draw, or to turn a knob.
A line is drawn up to `touch.ahead`, and keeps `touch.at`: `aratu docs ink` has a place to sign, and
`aratu docs cards` cards to throw to a side. Any element can be off for a while with all that is in
it: `form.disabled(is_sending)`.

## lists

A `scroll` with `each` is for some hundreds of items, and `list_of` for more, or for rows to drag. A
row gets a signal of its item in both, and stays with it by its key: its `id`, not its place.
`list` and `measured_list` give a row its index and use it again for another one: for tens of
thousands, or what is in no `Vec`. With `keys` such a row may read `boats[index.get()]` with no
check. `aratu docs rows` has rows to drag to another place and to swipe away.

A row whose item gets another place, as a conversation with a new message goes to the top, is there at once.
With `.animate_layout(Spring::default())` on each row it glides there, and the others make room.
`.folding(Spring::default())` does the same, and opens a row that comes and closes one that goes.

Lists whose rows go from one to another, as the cards of a kanban do, share a `Board`. It is made while the
screen is described, and each list is `reorderable_on` it, by a number, a case of an enum or an id:

```rust
let board = Board::new(move |from: Slot<usize>, to: Slot<usize>| {
    jobs.update(|jobs| {
        let job = jobs[from.list].remove(from.index);
        jobs[to.list].insert(to.index, job);
    });
});
list_of(jobs_of(stage), |job| job.id, job_card).reorderable_on(board, stage)
```

An element that is a `drop_zone` of it takes what is let go over it, as a trash can does. What a finger
holds a row over is `board.held_over()`, to light it up. `aratu docs board` has all of it.

A grid is a list with `columns`, or with `columns_at_least(110.0)` for as many as fit, more on a tablet. All that
a list does is for it too: only the cells near sight are built, they go to their new places as others come, and
they are put in order when it is `reorderable`. A line is as tall as the tallest cell in it, and a photo is a
square by `aspect_ratio(1.0)`:

```rust
list_of(photos, |photo| photo.id, photo_cell).columns_at_least(110.0).gap(3.0)
```

People by letter, messages by day and photos by month are one list, in which the headers are entries like the
others. `headers` tells which ones they are. `sticky_headers` keeps the last one at the top, and in a grid each has
a line for itself. `aratu docs album` has photos by month:

```rust
let is_month = move |index: usize| entries.with(|all| matches!(all[index], Entry::Month(_)));
list_of(entries, |entry| *entry, entry_view).headers(is_month).sticky_headers()
```

A shelf of cards goes across and stops at each of them. They are narrower than the screen, so the next one shows,
and a fast finger goes past some. `paged` stops at the size of the scroll itself, as for photos over the whole screen:

```rust
let shelf = horizontal_scroll().snap_every(CARD + GAP).gap(GAP);
shelf.content_insets(Insets::horizontal(16.0)).children(cards)
```

`aratu docs chat` has a conversation, whose end is in sight. `position.set(0.0)` is at the top at
once, and `scroll_to(position, 0.0)` goes there. A tap on the status bar of an iPhone and a second
one on a tab do so by themselves.

## fields

Use `text_field` of `components`: it has a label, an error and the looks of the theme, and takes
most of what is here. `text_input` is only the line that is written in, with no box around it. A
`form`, of `components`, checks its fields together: `aratu docs form` has one. The keyboard of an
iPhone for numbers has no return key, so there is a bar over it with what `return_key` says: "Next" or
"Done", if it is not set. In a test `press_key(Key::Enter, …)` is that button too.

A password is `text_field(password).secure()`, with an eye that shows it, which a test finds as "Show
password". The phone fills it in, and offers to save what was typed, with the user name of the field
before it, once both have left the screen: sign in, and go on to another screen. An app that gives up
empties the fields first. For all of this there is nothing to write, and a computer does none of it.

A new password says so, and then an iPhone offers a strong one: `.autofill(Autofill::NewPassword)`. Two of
them are new without a word. Other fields say what they are for in the same way: `Autofill::OneTimeCode` is
for the code in a message, and `Name`, `StreetAddress` or `City` for what the phone knows of its user. The
passwords of a site are for the app too if `Cargo.toml` names it: see `aratu docs links`. In a test,
`app.autofill(&[(Autofill::Username, "ana"), (Autofill::Password, "tide")])` is a user who takes what the
phone offers, and `app.offered_password()` has what it would save. `aratu docs sign_in` has all of it.

`paste_button(move |text| code.set(text))` pastes what was copied. An iPhone draws that button itself, in
the colors of the theme, as it asks its user each time that an app pastes by any other one. In a test
`system::copy("314159")` comes first, and then a tap on "Paste". Beside a field it may be an icon, with
`.icon_only()`.

A number is a `number_field(pages, 1..=9_999)`, with a signal of the number itself or, for a field that
may be empty, of an `Option` of one. It tells by itself what is no number of the range, and nothing
is parsed by hand. What is changed by a few is a `stepper`, and an amount a `slider`.

A `masked_field(phone, "(##) ####-####|(##) #####-####")` is for what is written with signs that nobody
types, as a phone number, a card or a plate. In its mask `#` is a digit, `A` a letter and `*` either. A `|`
leads on to a longer mask, as from the number of a house to that of a mobile phone. The signal has what was
typed alone, "11987654321", and `masked(&phone, mask)` shows it in the same way elsewhere.

## values

Make signals while an element is described: they end with it. A handler, as that of a tap, has no
scope: an `effect` made there never ends, and `context` finds nothing, so ask for the context
before. A function that describes an element runs once. What changes on the screen is read in a
closure or a `memo`. `saved` comes back when the system ended the app out of sight. What has to stay
is `persisted`, of `system`. A field or a switch for a part of something, such as the title of a
book, gets a `binding`:

```rust
let title = binding(move || book.get().title, move |title| book.update(|book| book.title = title));
```

## screens

The screens are the values of an enum, and a function returns the element of each: a `page`, of
`components`, has the bar with a button to go back. What two screens share, such as what one chooses
for the other, is a signal made above the `stack`, which both get. `Stack::saved` needs `Serialize`
and `Deserialize` on the enum: the open screens come back after the system ended the app.
`aratu docs trip` has a screen that asks another one for something. `screens.current()` is the one on
top: a message that comes in for the chat that is open is read already.

## animation

What follows a state: `.rotation(sprung(move || if is_open.get() { PI } else { 0.0 }, MOTION))`.
What comes and goes: a `transition` on it, in a `show`, an `each` or a list with keys, or `folding`
for a row that closes. What others push aside: `animate_layout`. One thing on two screens:
`shared_element`, with the same key on both. An animation begun while the screen is described plays
as it opens. A `set` of the signal ends it. `aratu docs questions` has cards that open, and
`aratu docs shared` a picture that grows into a screen.

For a user who asked for less motion there is nothing to write. What would slide or grow fades in its
place, or is there at once and calls its `then`. What fades, what a finger moves, what turns while it
loads and what takes a second or more goes on. `.essential()`, on a transition or on what `animate` and
`repeat` return, is for what has to move, as in a game. Only a `canvas` that is drawn on and on has to
ask: begin its `repeat` where `prefers_reduced_motion()` is false.

## async

What is spawned while a screen is described ends with the screen, and in an `effect` when that runs
again. What a tap or another handler spawns goes on to its end, also when its screen was closed.
What it sets there is ignored then, but reading a signal that is gone ends the app: read them before
the first `await`.

Somebody may search again before the answer has come, and the late one is not to come over the new one. Keep what was
asked in a signal, and `fetch` it in an `effect`: it ends the request before.

What takes longer than a frame, such as a large search or a file, goes in `background`: `aratu docs search` has one,
which each letter that is typed begins again. For what stays open, as a database does, `aratu docs libraries` has a
thread of its own.

A screen comes sooner if nothing else begins with it. `settled().await` ends once the app is open and stands
still, and nobody writes in it: the moment to count a visit, or to load what the next screen shows.

Android may end an app that is out of sight, also while the user takes a photo for it or signs in with the browser.
`saved` brings the screen back, but the future that waited for the photo is gone. A `resumable` begins again there:

```rust
let send = resumable("send", move || async move {
    let Some(photo) = open_camera().await else { return };
    let address = step(|| upload(photo)).await;
    message.set(address);
});
list_row("Send a photo").on_tap(move || send.start())
```

It runs from its start, with what other apps gave it before: the user takes one photo. What comes of a `step` is kept
too, so the photo is not sent twice. That goes by the order of the steps, and is for small things: a path, not the
photo. `is_running` is for a spinner, and `app.restart(run)` tries it in a test.

## languages

Say in `Cargo.toml` which languages the app has. The first one is for who reads none of them:

```toml
[package.metadata.aratu]
name = { en = "Shopping", pt = "Compras" }
languages = ["en", "pt"]
```

`src/words.rs` has what the app says, each word in all of them. A value stands in braces, and must be in
each language. What is counted has the forms that each language needs, and `zero` where none is said in
another way. The compiler tells what is missing, and for which numbers:

```rust
aratu::words! {
    shopping { en: "Shopping", pt: "Compras" }
    bought(done, all) { en: "{done} of {all} bought", pt: "{done} de {all} comprados" }
    items(count) {
        en: { zero: "Nothing to buy", one: "{count} item", other: "{count} items" },
        pt: { zero: "Nada para comprar", one: "{count} item", other: "{count} itens" },
    }
}
```

`page(words::shopping())` and `text(move || words::items(count.get()))` show them in the language of the
user. `Config` has `languages: aratu::languages!()`. A sentence is one word with values, never two that are
put together, as another language has them in another order. For a link or a bold name in the middle, the
word says `accept(terms: Span)`, and `rich(words::accept(span(words::terms()).on_tap(open)))` shows it.

`Headless::set_locale("pt-BR")`, before the app is opened, shows it in another language, and
`words::items(2)` is what a test looks for in any.
A user changes the language in the settings of the phone, where each app has its own.

An app in Arabic, Hebrew, Persian or Urdu is mirrored by itself, and there is nothing to write for it.
`left` is where a line begins, which is at the right there: so it is for `padding_left`, `Corners::LEFT`,
`offset` and a `transition`, and the `x` that a handler tells counts from the right. Rows, what scrolls
across, sliders and the screens of a `stack` follow, and so do `icons::BACK` and those like it. What an
`image` shows stays as it is, and so does a telephone number. A `canvas` is drawn from its left side, and
what a finger does on it is told from there.

What has a left side of its own says `.left_to_right()`, for all that is in it: a player, a map with pins,
a chess board, a compass, a photo where a tap marks something. An icon of your own that points along a
line is `Icon::new(…).directional()`.

Before there are words for it, a test sees the app mirrored with `Headless::set_right_to_left(true)`, and
`explore(|| { Headless::set_locale("ar"); run() })` tries all of it.

## dates

`Date::today()` in a closure or a `memo` follows the clock: what it is read for runs again at midnight,
when the app is opened again on another day, and after a flight. Keep a `Date` and a `Time` as they are, in `persisted`
or in a column: they are texts there, `2026-03-09` and `07:30`, and sort. So what was done on which
day is a set of days, and nothing has to be cleared at night. `day.weekday()` is 0 on a Monday.

Never put a date, a price or a number with decimals together by `format!`: each language has another
order and other signs. Name the parts, and they are written as the user does: `day.written("EEEE d MMMM")`
is "Thursday, January 15" and "quinta-feira, 15 de janeiro". `EEE` and `MMM` are short, `EEEEE` is a letter
for the top of a calendar, and `d M y` is "1/15/2026". `day.written_from_today("EEE d MMM")` is "Today",
"Yesterday" or that day, and `time.written()` is "7:30 AM" or "07:30", as the clock of the user is.

`sent.written_briefly()` is what a list of messages shows: the time today, "Yesterday", the weekday, and
then the day. `sent.written_from_now()` is "3 minutes ago", and goes on as time passes. `number(1234.5, 1)`,
`percent(0.25)` and `money(9.9, "EUR")`, by the letters of the currency, have the signs of the language.

A test writes English, with a clock of 24 hours, and `Headless::set_locale("de-DE")` as somebody there does.

What was done, planned or booked on each day is a `calendar_view`, of `components`, with a function that
returns a `DayLook`: `calendar_view(move |day| DayLook::ring(done_on(day)))`. One with no days to come has a
range that goes on with the clock: `.range(move || first..=Date::today())`. `calendar(day).looks(…)` is
one to choose from: `aratu docs looks` has nights with their prices.

What a server tells, `"2026-03-09T18:04:00Z"`, is a `Moment`: so in the struct that `json` reads, in
`persisted` and in a column. A later one is greater. `sent.date()` and `sent.time()` are what the clock of
the user shows then, so the hours of the text itself are never shown. `Moment::now()` is for what is sent
now, and `Moment::at(day, time)` for a meeting that the user planned.

`time_zone()` is the name of where that clock is, `America/Sao_Paulo`: for a server that writes to the user at
seven in the morning, and for the crate `jiff`, which knows what the clocks show in all the other places. A
test is in `UTC`, until `app.set_time_zone("America/Sao_Paulo", -3.0)` takes it on a journey.

`calendar(day)` and `time_picker(time)`, of `components`, change a signal of yours, as all controls do:
`aratu docs calendar` and `aratu docs time_picker` have code. A test opens on Thursday, 2026-01-15, at
10:00, and `app.set_local_time(Date::today().add_days(1), Time::default())` goes to the next day.

## net

`fetch(address).await?.ok()?.json()` is all that most requests need: without `ok`, an error status
is an answer as any other. What was heard last is `persisted`, for the app to open with it, and to
have it without a network: `aratu docs server` has such a list, and what it shows while it loads, if
that failed and if there is nothing. `aratu docs chat` has a socket that is opened again when it
ends, and messages to send once more. In a test, `respond_with` answers for the server. An Android
app has no network without `permissions = ["android.permission.INTERNET"]` under
`[package.metadata.aratu.android]` in `Cargo.toml`, where `aratu new` writes it.

With no network a request fails at once, with `Error::Unreachable`. One that has to arrive some time
waits instead, and is sent when there is one: `fetch(request).wait_for_network().await`. `is_online()`
is for what the screen says, as in `show(|| !is_online(), || caption("Offline"))`, and not to refuse a
request: the system is wrong at times. In a test, `app.set_online(false)` takes the network away, and
`app.relaunch(run)` opens the app again with what it kept. One that has kept nothing yet is a
`Headless::launch(run)` with no `respond_with` before it: no server is there.

What a user typed has letters that an address cannot have: `Request::get(address).query([("q",
typed)])`, or `encoded(name)` in the middle of one. `Request::post(address, "")` sends `json(&value)?`,
`form([("code", code)])`, or a photo with its words: `.part("title", title).file("photo", "boat.jpg",
path)`. The path is what `pick_photos` gives, and a file is read as it is sent, so a long video takes no
memory. Bytes go there too, and a path alone is a whole body: `Request::new(Method::Put,
address).body(path)`. `fetch` takes them all.

How far a file is, for who waits: `fetch(request).upload_progress(sent)`, where `sent` is a signal from
0 to 1, as `progress_bar(sent)` takes it. In a test it goes on through the time of `respond_after`. All of
this ends with the app. A film to keep, or photos that have to arrive, are for `transfers`.

A server needs a certificate, as phones ask for one. In development an app reaches a server without one, and
one that is shipped still does on the phone itself and in the home, as `http://printer.local`.

## device

Read these where a signal may be read, and what reads them runs again when they change:
`memo(|| window_size()[0] > 700.0)` tells when there is room for a second column, and an `effect`
that finds `app_state() == AppState::Hidden` is the last chance to stop or to keep something. What
is `persisted`, of `system`, is written then by itself. What a server told is old when the app comes
back an hour later: `on_resume(load)` asks again. An app opens as `Inactive`, and is `Active` a moment later.

A photo or a drawing over the whole screen calls `hide_system_bars(true)` in its function, or gives
it a signal that a tap changes. The bars are back when that screen closes. `safe_area` stays as it is
with them, so what is laid out by it does not jump.

The clock and the signs of the phone are light or dark by what is under them, by themselves. So a photo
or a header with a color goes up to the edge, as in `aratu docs header`.

## links

An address opens the app: one of its own, as `my-app://boats/3`, or one of the web. `Cargo.toml` has them:

```toml
[package.metadata.aratu]
links = ["my-app", "https://example.com/boats"]
```

`on_link`, called above the `stack`, gets each, also the one that started the app:

```rust
on_link(move |link| {
    if let Some(Ok(boat)) = link.split("boats/").nth(1).map(str::parse) {
        screens.push(Screen::Boat(boat));
    }
});
```

A site has to agree to it, by two files. `aratu links` writes them and tells where they go, and
`aratu links --check` whether they are there: without them the phones open the browser. On the phone
that `aratu run android` uses they open the app all the same. In a test,
`Headless::open_link("https://example.com/boats/3")` is somebody who taps one.

The passwords that a phone keeps for a site are offered in the app too, and the other way round, with the
same two files and `passwords = ["https://example.com"]` in `Cargo.toml`. An iPhone makes up a strong
password only for an app that names a site.

## accessibility

The components say all of this by themselves. An element with `on_tap` is a button, called as the
texts in it: one that has only an icon needs an `accessibility_label`, also for a test to find it. A
`span` with `on_tap` is a link. What opens a page of its own among a few others, as in a bar at the
bottom, is `.accessibility_role(Role::Tab)`, with `accessibility_selected`.
What is dragged or drawn needs a label, a value, and steps or named actions for who does not see it:
`aratu docs stars` has all of them. What only shows for a moment is told with `announce("Sent")`, and
has to wait if there is something to tap in it: ask `is_screen_reader_on()`, as a `toast` does.

What the user set on the phone for all apps is followed by itself: larger and bold letters, less
motion, more contrast in the colors of `theme`, and a `material` that nothing shines through, which is
the `background` of its element then. So give each `material` a `background`. A color of your own reads
`prefers_more_contrast()`. In a test, `app.set_bold_text(true)` and the others change it while the app
runs, and `Headless::set_preferences` before it opens.

## tests

Write `let mut app`, as all that uses the app or takes its picture changes it. `find` takes what a
screen reader says of what is in sight: a whole label, or else a part of one, and the first that
there is. `scroll_to` goes to the rest, as `tap` does by itself. `settle` plays what moves and waits
for servers and other threads, but not for `sleep` and `after`: that is `advance`. A test opens on
2026-01-15, at 10:00, so what its server tells should be from before that, or what the user sends is
older. `app.set_local_time` goes to another day. A drag goes from point to point, which the `frame`
of what was found tells: left, top, width and height. What shows for a moment is over once it has
settled: for a cheer it is `app.tap("Read")`, `app.advance(0.3)` and then the picture. That of a
drag is taken before `lift`. `aratu docs rows_test` has the tests of a list whose rows are dragged
and swiped. `heaviest_frame` tells what a tap or a scroll had to make, and at which line, for a
limit that a change must not pass.

What somebody did on a phone or in a window is in `target/aratu/sessions`, a file for each time that
`aratu run` opened the app. `aratu replay` tells the last of them, and `aratu replay 7 --pictures` draws
another one after each thing that happened. It is no text: a file that somebody sent is told by
`aratu replay lost.aratu`. The letters of the phone are in `letters`, beside the sessions. Without them words
are wider or narrower, which is told as the first difference, and all else is as it was.

A session becomes a test. Copy it to `tests`, a folder beside `src`, and ask what the user should see:

```rust
let mut replay = Replay::open("tests/7-pixel-9.aratu", run);
replay.play();
assert_eq!(replay.find("Coffee").unwrap().state.checked, Some(true));
```

`play` fails if a finger does not find what it touched, and not because something else is on the screen: that is
what the `assert` is for. `find` and `read` tell what is there after it, as in any test. Take the correction away
once, to see the test fail.

What the app finds out by itself is not in the file and is another one each time: a random number, the time of
`SystemTime::now()`, or a file that is not in its folder. `from_outside(|| rand::random::<u32>())` puts it
there. `Moment::now()` and `now()` follow the clock of the session by themselves.

Work in `background` belongs to its app: in a test and in a session it writes in the folder of that, and never in
one of the user. A thread of `std::thread` knows nothing of a test: `aratu docs libraries` says what it needs.

An app that is shipped keeps one with `record_session(file)`, called before `run` and only for somebody who
agrees, and sends the file itself. In it are what was touched and written, what servers and the phone
answered, the files of the app, the language and the clock: 32 MB at most. Not in it are
what is written in a `secure` field, the value of a `secret`, and what JSON, an address or a header has by a
name such as `token`, `password` or `api_key`. `end_session()` ends the file, as before a screen with what
nobody else may see. Say this to who is asked, in the words of the app.

## canvas

What it draws with is not in the prelude: `use aratu::canvas::{Canvas, Path, Stroke};`. Points are counted from the
top left corner, and a place is a `Rect::new(x, y, width, height)`. The function runs again when a signal that it
reads changes, and only what differs is painted. `clip` shows a part of a drawing, as of a line that draws itself.
Letters grow as the user asks the system for, so `measure_text` tells the room for the words of an axis.
`aratu docs chart` has a chart that a finger reads, and `aratu docs ink` a place to sign.

## images

`image`, of `elements`, shows a file or an address by itself. This is for the pixels: to cut, to
turn or to send a photo. It takes longer than a frame, so it goes in `background`:
`images::encode(&images::decode(&file, Size::Within(1_600, 1_600))?, Format::Jpeg(80))`. A photo of
the user comes from `pick_photos`, of `system`, or from `camera`.

A receipt, a ticket or a score goes to other apps as a picture. `picture` makes one of an element that
is on no screen, with the function that describes it on yours:

```rust
let file = cache_directory().join("Receipt.png");
picture(360.0, move || receipt(order)).save_to(&file).await?;
share_file(&file);
```

It is as high as its element, waits for the images in it, and has the theme, the colors and the letters
of the app unless it is told others. The function runs on another thread, so it takes values, as those of
`order.get_untracked()`, and no signals. `aratu docs receipt` is a whole screen that shares one.

## nodes

An app seldom needs this. `element_ref` tells where an element is, as a `menu` has to know, and with
`in_sight` whether it is on the screen, as to count who saw it or to stop what moves:

```rust
let card = element_ref();
let is_seen = card.in_sight(0.5);
effect(move || if is_seen.get() { seen.update(|seen| *seen += 1) });
```

`.reference(card)` makes it that of an element. The rest is for who keeps a tree of elements by hand, such
as an editor or another framework.

## arrange

Look first whether `wrap`, `flex` and `width_fraction`, of `layout`, are enough. Rules of your own
are a type that implements `Arrange`: `size` returns how large the element is in some room, and
`place` gives each child its place. The other functions of the trait have defaults.
`aratu docs wall` puts each card under the shorter one of two columns.

## start

`aratu new` writes this: `aratu::main!(run)` in `lib.rs`, and a `run` that calls
`aratu::run(config, app)`. `Theme::default().config()`, of `components`, has the colors of the theme
for behind the app and its texts.

Until the app has drawn something, a phone shows a color, and an image in the middle if there is one. They
are in `Cargo.toml`. A color that is not the one behind the app makes a flash, so `aratu run` compares them
and tells what to write. An SVG has its own size, and a PNG a third of its pixels:

```toml
[package.metadata.aratu.launch]
background = "#fdf6e3"
dark-background = "#1b1a17"
image = "assets/logo.svg"
```

## around

An app that exists, in Swift, Kotlin or React Native, can show this one as a screen. It gives a value as
it opens it, which `given::<T>()` reads, and hears what `answer(value)` tells. `aratu docs existing-app`
says how it is built for each phone, and what the code around it is. In a test `Headless::give(value)` is
the app around, and `Headless::answers::<T>()` what it heard.

## components

A control changes a signal of yours: `switch(is_on)`, `text_field(name)`, `sheet(is_open, content)`.
What its function returns has the functions under its name, and becomes an element when it is given
to a parent. Those of all elements come after `Element::from(button("Save"))`. The colors of the
theme are functions, to be given with no parentheses: `.color(theme::accent)`. The name of a control
prints code that has it, and all of its functions: `aratu docs sheet`. A page that is loading, that
failed or that has nothing yet is a `loading_state`, an `error_state` or an `empty_state`.

Rows are given to a `card` as they are. They go to its edges, and it draws the line between them:

```rust
card()
    .child(list_row("Wi-Fi").switch(has_wifi))
    .child(list_row("Language").value("English").chevron().on_tap(open_languages))
    .each(boats, |boat| boat.id, boat_row)
```

So a card of rows has no `.padding(0.0)` and no `separator()`. What else is in it, such as a `heading`
or a `button`, has its padding.

## system

`persisted` is all the store of a small app: the same key is the same signal everywhere, and what
changes is written by itself. All of it is written then, so thousands of rows want a database, which is
a library: `aratu docs libraries`. Tokens go in `secret`. In a test nothing is shared or copied, and
there are no photos to pick.

A phone may refuse to keep a value, as with a full disk. The signal has it all the same, so nobody sees it
until the app opens again without it. `on_storage_error` hears of that, and of what the phone does not give back:

```rust
pub fn run() -> Result<(), Error> {
    on_storage_error(|error| report(error.to_string()));
    aratu::run(Config::default(), app)
}
```

There it hears of all, and in a screen it can tell the user that a draft is not saved: `error.kind` and
`error.key` say what it is. No part of a value is in it, so it may go to a server. It comes once for each value,
which is tried again as it changes and as the app is left. In a test, `refuse_storage(true)` makes such a phone.

An app that breaks on the phone of somebody else tells nobody. `on_crash` hears of it at the next start:

```rust
pub fn run() -> Result<(), Error> {
    on_crash(|crash| async move {
        let report = Request::post("https://example.com/crashes", crash.to_string());
        fetch(report).await.is_ok_and(|answer| answer.ok().is_ok())
    });
    aratu::run(Config::default(), app)
}
```

It is `true` once the server has it. Until then it comes at each start, as somebody may have no network. An app that
broke as it opened waits for this before it opens again, for 3 seconds at most, or it would break before anything is
sent. If this breaks too, nothing more is told of either, so that the app opens.

`crash.place` is the file and the line of a panic, and `crash.calls` what led to it, without names: save the text that
your server got, and `aratu symbolicate crash.txt --symbols boats.symbols` puts them in. Without a `place` it was no
panic: Android says what it was, such as a signal in native code, and an iPhone only that the app was in front and is
gone. Nothing that the user wrote is in it, so what a panic said is there only if it has no values. In a test,
`leave_crash(Some("src/boats.rs:12:5"))` and then `app.relaunch(run)` is such a start. With the feature `updates`,
`crash.version` also tells the update that the app ran with, as in `1.4.0 (37), update 3`.

`pick_file(&["pdf"]).await` is a file of the user, from the phone or a cloud, and `pick_files` several.
They are copies in the cache directory: read them, and move what is to stay to `data_directory()`.
What is large and can be fetched again goes to `local_directory()`, which no backup has.
`save_file(path).await` lets the user keep a file of the app where they like, as `share_file` gives it
to another app, and `open_file(path).await` shows it as the phone does: a table, a letter, a film. It is
`false` if nothing on the phone can. None of them needs a permission.

All that opens another app is best asked for in a `resumable`, as Android may end this one meanwhile:
`aratu docs async`.

`pick_contact().await` is somebody whom the user chooses among their contacts, with their name, phone numbers and
addresses, and `pick_contacts` several. The app gets those alone, so nobody is asked for a permission. Android before
version 17 has one at a time, with the number that is tapped and no addresses.

```rust
let begins = Moment::at(Date::today().add_days(1), nine);
let visit = Appointment::new("Visit to Dana", begins, begins + Duration::from_hours(1));
let is_kept = visit.place("Pier 3").notes("Bring the charts").add().await;
```

opens the calendar of the phone, where the user may change it before they keep it, and `Appointment::on_days` is for
all of a day or of several. Android does not tell whether they kept it. In a test `pick_contacts_with` chooses, and
`appointments()` has what was kept.

`save_to_photos(path).await` adds a picture or a video to the photos of the user, and `copy_image(path)` puts
one on the clipboard. An iPhone asks the user before the first photo, so it may be `false`, and in a test
it is until `answer_requests_with(Permission::Granted)`.

`keep_awake(true)`, in the function of a screen such as a recipe or a map, has the display stay on
while that screen is there, and `keep_awake(is_playing)` while a signal is true. It ends by itself.

`request_review()` asks for a rating. On an iPhone it is for the moment after something went well,
and not for a button, as the system shows its dialog a few times a year and nothing the other times.
Android opens the page of the app in its store, which is only right after a tap on "Rate this app".

`load_framework("OneSignalFramework").await` loads an SDK that `frameworks` in `Cargo.toml` puts in the
app for iPhones, once the app is at rest. `load_framework_now` does not wait, for what the user just asked
for: `aratu docs sdks`.

## transfers

A film to see on the way, or the photos of a day without a signal: they come and go while another app is
open too, and after the system has ended this one. `fetch` is for all that a screen waits for.

```rust
let film = download(address, local_directory().join("films/harbor.mp4"));
film.title("Harbor").start();
upload("Photos of Ana", Request::post(address, "").file("photo", "boat.jpg", path)).start();
```

The same file is the same transfer wherever it is asked for, so a row and a page need no signal between them:
`film.state()`, `film.progress()` and `film.bytes()` are read as signals are. An upload has the name that you
give it. `transfers()` are all that were started and not removed, for a screen that lists them.

`stop()` keeps what is there, and `start()` goes on from it, also after an error. `remove()` ends it and
deletes the file. It is tried again by itself: a server that is busy, a connection that breaks and a phone
without a network are nothing to tell the user, and `State::Failed` is what a second tap may mend. The server
has to give an `ETag` for a file to go on from the middle. `finished().await` waits for the end, and the app
may be opened again before that, so what has to follow is asked of `state()` as it opens.

A `title` says that the user began it: Android shows it in a notification, with a button that stops it, and lets
it take as long as it needs. Without one it may pause after some minutes. `unmetered()` waits for Wi-Fi.
Who closes an app in the list of open ones on an iPhone ends its transfers until it is opened again.

In a test the server is that of `respond_with` or `respond_after`, `advance` lets it come, and
`app.relaunch(run)` opens the app again in the middle. `aratu docs films` is a whole screen.

## notifications

Ask when the user sees why: `if request_permission().await.is_granted()`. Then
`Notification::new("High tide").body("At 21:40").id("tide")` is shown with `show()`,
`show_after(Duration::from_hours(1))`, `show_at(day, time)` or, until it is cancelled,
`show_every([0, 2, 4], time)`: each Monday, Wednesday and Friday. The system does it, also when the app
is closed and after the phone was started again. The same `id` takes the place of the one before, with
all its days, so call it again when something changes, and `cancel("tide")` when it is deleted. In a test
`answer_requests_with(Permission::Granted)`, of `system`, allows them, and `notified()` has them. What a
server sends is in `push`.

Android may be some minutes late. A clock or a calendar, and Google Play allows it to no other app, is on
time with `permissions = ["android.permission.USE_EXACT_ALARM"]` under `[package.metadata.aratu.android]`.

## push

The phone asks for nothing and tells nobody until `token()` is read, so read it once somebody signed in:

`effect(move || if let Some(token) = push::token() { spawn(keep_token(token)); });`

`keep_token` sends it to your server, as JSON. `None` stays on a computer, and on an Android phone without
Google. The user has to allow notifications as well, by `request_permission` of `notifications`. A tap on one
calls `on_link` with the `link` that the server put beside it, also as it starts the app, so an app needs
nothing more to open the right screen.

While the app is open, `on_message(move |message| …)` hears of each message, and the user sees it if it
returns `true`, as they do without any. In the function of a chat, one that returns `false` for messages of
that chat ends with its screen. One without a `title` is only for the app, as to load something again. While
nobody sees the app, it goes to `on_refresh`: `aratu docs refresh`.

`aratu push "Ana" --body "On my way" --link my-chat://chats/7` sends one to the app on a simulator or an
emulator, with no server, and `aratu push --data chat=7` one that is only for the app. In a test
`receive(message)` does, and `set_token` gives a token. `aratu docs push-server` tells what Apple and Firebase
need, and what a server sends.

## refresh

The system starts a closed app now and then, or as its server says so, for work of less than 25 seconds that
nobody sees. It belongs in `run`, as nothing after `aratu::run` is done then:

```rust
pub fn run() -> Result<(), Error> {
    on_refresh(look_for_messages);
    aratu::run(Config::default(), app)
}

async fn look_for_messages(wake: Wake) {
    let chat = wake.data.get("chat");
    // Ask the server, keep what is new, and tell the user of it.
}
```

There `fetch`, `persisted`, `secret`, `background` and `Notification` work as they do in the app, and what needs a
screen does nothing. If the app is open behind another one, its own thread does it.

`refresh_every(Duration::from_hours(6))`, called as the app opens, has the system do it about that often, with
nothing in `wake.data`. It looks at the battery and at how much the app is used, so it may be much later. With the
feature `push`, a message without a title does it at once, and `wake.data` is what the server put beside it. While
the user looks at the app, `on_message` hears of such a message instead. An iPhone starts no app that its user
closed in the list of open apps, until they open it again.

`aratu refresh` does it now, in a simulator or an emulator, and `aratu push --data chat=7` as the server would. In a
test, `wake(&mut app, run, [("chat", "7")])` closes the app and does it, `notified()` has what the user was told,
and `app.relaunch(run)` opens the app after it.

A list that is pulled to load it again is another thing: `aratu docs refreshable`.

## widgets

What the app shows on the home screen of a phone, also while it is closed. A widget is a function, as a component
is, and a table in `Cargo.toml`, which the phone reads before anything runs:

```toml
[[package.metadata.aratu.widgets]]
name = "tide"
title = "Next tide"
about = "When it comes, and how high"
sizes = ["small", "medium"]
```

```rust
aratu::main!(run);
aratu::widgets!(look, tide);

fn tide(place: &mut Place) -> Element {
    let next: Tide = get("tide").unwrap_or_default();
    place.changes_at(next.time);
    place.opens("boats://tides");
    let buoy = link("boats://buoys/7", caption(next.buoy));
    column().padding(16.0).gap(4.0).child(heading(next.height)).child(buoy)
}
```

`look` returns the `Config` that `run` uses too, for the colors, the font and the languages. An app with a theme of
its own calls `set_theme` in it.

Nothing of the app is there, as a widget is drawn apart from it, on an iPhone even by another program. It has what
the app gave by `put("tide", &tide)`, which has the phone draw it again: `effect(move || put("tide", &tide.get()))`
in the app, and in `on_refresh` while nobody sees that. `T` is anything that `serde` writes.

It is a picture. Nothing in it moves, and a tap opens the app, whose `on_link` gets the link of the part that was
tapped, or that of `opens`. Android has links of parts since version 12. An image from the net is waited for, five
seconds at most, so one in a file is better.

An iPhone has the three sizes of `place.size()`. A user of Android pulls a widget to any size, which is told as the
nearest of them, and `place.room()` has its points. The first of `sizes` is the one that it is put there with.

`changes_at` has it drawn again for a moment, as for when the next tide comes. `Moment::now()` and `local_time()` are
at that moment then, also where an iPhone draws it hours before. No widget is drawn each minute: a phone does that a
few dozen times in a day.

`shown(look, tide, Size::Medium).read()` tells in a test what it says, with what the app of the test gave it, and its
`save_picture("tide.png")` what it looks like.

For iPhones, the tool makes the extension that has the widgets, and an App Group with the name `group.` and the
identifier of the app, where both find what was given. Before it goes to a phone, the site for developers of Apple
wants to know that group, and the identifier of the app with `.Widgets` behind, which has a profile of its own:
`aratu docs sdks`. A widget in Swift is told there too.

## updates

What changed in the code of an app reaches the phones without a store: a text, an error of yours, of a crate or of
Aratu itself. Each phone fetches a few KB with what changed, and has it from the next start of the app on, or at once if
it is urgent. There is nothing to call. `features = ["updates"]` of `aratu` turns it on, and this makes a key and prints
what else `Cargo.toml` needs:

```sh
aratu updates key
```

```toml
[package.metadata.aratu.updates]
address = "https://github.com/you/boats/releases/download/updates"
key = "a4dc1dd47ad3e7729987b28aa1bae1c8785f688c107d8e4a3fa9d1f2751644cc"
```

`address` is any place that gives out files, such as a release on GitHub. The other half of the key is in `~/.aratu`,
or where `ARATU_UPDATES_KEY` says. Keep a copy where nobody else sees it: who has it can change what the app does, and
without it the app in the store takes no update any more.

`aratu build ios --store`, or `android --store`, also leaves a file that ends in `.base` in `target/updates`. **Keep it
for each version that you publish**, as an update is made from what changed since then. To correct that version,
change the code, leave the version in `Cargo.toml` as it is, and make one for each system:

```sh
aratu patch android --share 10
aratu patch ios --share 10
gh release upload updates updates/* --clobber
```

Nobody gets an update that breaks something the tool can see. If one of these fails, `aratu patch` says why and writes
no file:

- `cargo test` passes, where the test `explorer` uses each screen by itself (`aratu docs explorer`).
- The update can read what the app of the store keeps with `persisted`, and that app what the update keeps, as a phone
  can go back. It knows of all that the tests of the app keep. A field that is new needs `#[serde(default)]`, and one
  that the store has stays. What else you keep, as in a file of your own, is up to you.
- The app does with the update what the new build does, down to each instruction.

`--no-tests` leaves out the first two.

`--base` takes the file of an earlier build. Ten of a hundred phones get this update, and `aratu updates share android
3 100` gives number 3 to all of them. `aratu updates withdraw android 3` has those who took it go back, and `aratu
updates list android` tells how it stands. Each changes a file in `updates`, which goes to the address again. An app
looks there 5 seconds after it opened, and as somebody comes back to it after half an hour.

**An urgent one does not wait for the next start.** With `aratu patch android --urgent` an app that is open begins again
with it as soon as it is there. Its window and its process stay, and so does what is in `saved` and `persisted`, such
as the screen of a `stack` that it shows. All else begins anew, also a text that somebody is writing and is not `saved`.
An app can take any update that waits in the same way, as from a button:

```rust
button("Update now").on_tap(updates::apply_now).disabled(|| updates::waiting().is_none())
```

`apply_now` returns whether it does, and `aratu patch` tells when an update can only come with the next start: when it
has another version of Aratu, and on Android when it uses a `thread_local!` of the app. One that uses a `static` of the
app comes at once only with `--urgent`, as more functions have to come with it then.

An app that breaks with an update goes back by itself: after one panic, or two starts that ended within 5 seconds. It
never takes that one again, and waits for the next. `on_crash` of the feature `system` then tells what broke it, and in
which update (`aratu docs system`). `aratu patch` leaves the names of the functions in a folder beside the `.base`,
which ends in `.3.symbols` for the third update: keep that too, and `aratu symbolicate` finds them.

`--share 0` is an update for nobody but a phone where the app has called `updates::take_early(true)`, as for those who
work on it. So it can be tried with the app of the store before anybody else has it.

`updates::running()` is the number of the update that the app runs with, for a page that tells its version, and
`updates::waiting()` that of one that waits for the next start. `updates::look().await` looks now. An app of
`cargo` or `aratu run` gets none. In a test `updates::arrive(4)` is one that waits, and `updates::run_with(Some(3))`
one that runs.

`aratu patch` tells what cannot come this way and needs a version in the store: Java and Swift, permissions, another
library, and what else is in `AndroidManifest.xml` or `Info.plist`. Pictures of the system for the app, such as its
icon, and the widgets of an iPhone stay as in the store. The compiler has to be that of the build in the store, and
the code that changed runs slower than the rest: a loop over all pixels of a photo is better left for the store.

## camera

`open_camera().await` is the camera of the system, for one photo. Android may end the app while that is open, so ask in
a `resumable`: `aratu docs async`. `Camera` is a live one in a screen of yours, and needs `request_permission` first.
With the feature `codes` it reads QR codes and bar codes, by `on_code`. A test has no camera: it takes photos by
`take_photos_with`, and holds a code before it by `show_code`.

## codes

`qr_code(text)` shows a QR code, and `bar_code(CodeKind::Ean13, text)` the bars of a product. Both are black on
white in the dark as well, as a scanner needs them, and have their margin. Give them a width, 150 or more
for a link, and an `accessibility_label`.

To scan, let the camera look for the kinds that the screen takes and no others. It tells each code once, until
it was out of view for a while:

```rust
let camera = Camera::new(Facing::Back);
camera.on_code([CodeKind::Qr], move |code| screens.push(Screen::Pay(code.text)));
column().child(camera.element().flex(1.0))
```

The camera is of the feature `camera`, and `request_permission` comes before that screen. For a photo that the
user picked, as a screenshot of a payment, `read_codes` takes an image. Both it and `decode` take a while:

```rust
let codes = background(move || {
    let photo = decode(&std::fs::read(photo)?, Size::Within(2_000, 2_000))?;
    Ok(read_codes(&photo, &[CodeKind::Qr]))
});
```

A bill of Brazil is `CodeKind::Itf`, and its 44 digits have a check digit that is yours to look at: bars of that
kind have none of their own. In a test `show_code(Code::new(CodeKind::Qr, "…"))`, of `camera`, holds one before
the camera.

## location

After `request_permission().await.is_granted()`, `find(Accuracy::Rough).await` is where the phone is now,
and `follow(Accuracy::Exact)`, in the function of a screen, a signal that goes with it until that screen
closes. `here.place.distance_to(shop.place)` is in meters. `Rough` is for the weather and the shops around,
and is there at once. `Exact`, for a map or a run, costs battery. `NotAllowed` has a button that calls
`open_settings()`, of `system`, and `TurnedOff` says to turn it on for the whole phone. It looks for
nothing while the app is out of sight.

An app that needs no more than the part of the town says `location = "rough"` under
`[package.metadata.aratu]`, and does not ask for the street. In a test nobody allows it and it is not
found: `answer_requests_with(Permission::Granted)`, of `system`, and
`set_position(Ok(Position::at(Place::new(-27.6, -48.5))))`, which also moves it later on.

## maps

`map(tiles, camera)` is a map that a finger drags, and two zoom and turn. Aratu draws it, the same on both
phones, and it needs the images of somebody who makes a map: `Tiles::url`, with their address, their key
and the `.credit` that they ask for. Such are MapTiler, Stadia Maps and Thunderforest. The server of
OpenStreetMap itself is not for an app with many users.

```rust
let tiles = Tiles::url("https://tiles.example/{z}/{x}/{y}@2x.png?key=…").credit("© OpenStreetMap contributors");
let camera = MapCamera::new(harbor, 13.0);
map(tiles, camera).pins(shops, |shop| shop.id, |shop| shop.place, shop_pin).on_tap(move |_| chosen.set(None))
```

`camera` is a signal: `camera.go_to(shop.place, 16.0)` flies there, `camera.show(places, Insets::all(40.0))`
has all of them in sight, and `camera.bounds()` is what is seen, to ask a server for what is there. A pin is
any element, of 44 points where it is tapped, and has its place in its middle. Thousands of them need
`.in_clusters(|count| …)`. `.line` is a way, `.area` a zone, and `.here` the user, as `location` knows it.

`open_way_to(shop.place)` leads there, in the app for maps of the phone. A small map in a page that
scrolls goes in a `column().hit_test(HitTest::Nothing)`, so that fingers scroll the page. In a test tiles are
colors: `Tiles::new(|_| images::blank([1, 1], Rgba::WHITE).into())`. `aratu docs places` is a whole screen.

## charts

`chart(items, |item| item.date)` with `.line`, `.area` or `.bars` is a whole chart: its scale has round steps,
days, hours, money and names are written as the user does, and no label is on another. Give it the items of
the app as they are, in a signal, a `Vec` or a closure:

```rust
chart(days, |day| day.date).bars("Steps", |day| day.steps).level("Goal", 8_000.0)
chart(spent, |it| it.on.start_of_month()).bars("Spent", |it| it.amount).written_as(|value| money(value, "EUR"))
chart(hours, |hour| hour.at).line("Air", |hour| hour.air).line("Water", |hour| hour.water).smooth()
```

Where an item is, is a `Date`, a `Moment`, a number or a `String`. Bars of one day or one name add up, and a
value of `None` is a gap. Several `bars` are beside each other, or on each other with `.stacked()`. The colors
come by themselves, eight that everybody can tell apart; `.color(theme::danger)` right after a series paints it.

A finger that is held, taps or goes sideways reads the nearest item, in a bubble. With `.selected(item)`, a
`signal(None)`, the page shows it instead, as in its title: `nights[at]` for `Some(at)`. `.visible(30)` shows so
many at a time, of any number of them, and a finger drags and zooms.

`donut_chart(items, |item| (item.kind, item.amount))` and `share_bar` are parts of a whole, with a row for each.
`bar_list` has a lying bar for each name, for those that are long or many. `sparkline(values)` is a line for a
row of a list: `list_row("Oslo").trailing(Element::from(sparkline(temperatures)).width(90.0))`.

Leave out a card or a title of your own if it only repeats the name. A chart moves as its data changes, and says
what it shows to a screen reader. In a test `app.find("Steps")` has that as its `value`, and `app.increase("Steps")`
goes to the next item. `aratu docs spending`, `sleep` and `weather` are whole screens. What none of these is, such
as a gauge, is drawn on a `canvas`.

## lottie

`lottie(file)` plays an animation that a designer made in After Effects or another tool and exported as the JSON of
Lottie. It plays once, when it comes into view. It has the size that the file says, but is never wider than the space
that it is given:

```rust
lottie(include_bytes!("saved.json")).width(96.0).label("Saved").on_end(move || screens.pop())
lottie(LottieSource::url(address)).looping().playing(is_sending)
lottie(BOAT).progress(pulled).color("Sail", theme::accent)
```

`.playing(signal)` pauses it while that is `false`. One that has ended starts again when it is `true` again. `.progress`
follows a value from 0.0 to 1.0 instead of the time, as for a drag. `.speed(-1.0)` plays it backwards, and
`.between("open", "close")` plays from one marker of the file to another. `.color` takes the name of a layer, a group, a
fill or a stroke: `LottieFile::read(BOAT)?.names()` lists them.

A file often has a `Fill 1` in each of its groups, and the name alone is for all of them. The names around it tell one
apart, from the outside in: `.color("Boat/Hull/Fill 1", theme::accent)`. The last ones are enough where no other shape
has them, as `Hull/Fill 1`, and none of those between them can be left out. `paths()` lists them, and one that is not in
the file is printed in development. The color of what is inside counts, and of two for the same shape the later one.

The compositor plays what only moves, turns or fades, and the app sleeps. On iOS and macOS it also draws shapes in
plain colors while they change. Other shapes that change, and all of them on other systems, are painted again in each
frame, so prefer files in which few do. Out of view, paused and at its end it costs nothing. If the user asked for
less motion, it shows its last frame, or one still picture if it is `looping`, and `on_end` is called at once.

Screen readers skip it without a `.label`. What a file contains that is not drawn, such as an expression or an effect,
is printed in development. A test asks for it: `assert!(LottieFile::read(BOAT)?.not_drawn().is_empty())`. A `.lottie`
file is an archive: use the JSON inside of it. `aratu docs crossing` is a whole screen.

## writing

`rich_area` is a field for a note, a mail or a comment, in which words are bold and lines are headings, lists or
boxes to check, and `rich_text` shows the same to who only reads it. The text is a `RichText`, which `saved` and
`persisted` keep as Markdown:

```rust
let editor = Editor::of(persisted("note", RichText::from_markdown("# Trip\n- [ ] Passport")));
page("Note").child(rich_area(editor).placeholder("Write something")).footer(format_bar(editor))
```

Make the `Editor` once, for the area and for its bar. Signs become what they are in Markdown as they are typed,
`- ` at the start of a line and `**bold**` in it, and an address becomes a link. The keys, the menu and the undo of the
phone know the styles, and what is copied keeps them, also between apps. The look is that of `text_area`: give it a
`font_size` and a `color`, and a `card` around it.

A button of yours calls `editor.toggle(&Mark::Bold)` and is on where `editor.has(&Mark::Bold)`, or comes after those of
the bar as a `child` of it. `editor.toggle(&Mark::link(address))` makes a link of what is selected. For a name, show who
fits `editor.typed_after('@')`, and call `editor.mention('@', "@Ana", &ana.id)` on a tap: it is one letter then, and
`rich_text(text).on_mention(|id| …)` hears a tap on it, as `on_link(open_url)` and `on_check` do.

A server or a database gets `editor.text().to_markdown()`, which `from_markdown` reads as it was, or `to_html()`. In a
test `app.type_text` writes, and a box is tapped by the words of its line. `aratu docs comments` is a whole screen, and
the `notes` example keeps such texts on the disk.

## media

`Player::new("https://…")` plays an address, a file or bytes, and `video(player)` shows its film. Make
the player while the screen is described: it ends with it. `toggle()`, `seek_by(15.0)`,
`set_speed(1.5)` and `slider(player.progress())` are for its controls, `is_playing()` says which icon the
button has, and `error()` why nothing is heard: `play()` tries again then. In a feed,
`video(player).autoplay()` plays with no sound while it is on the screen.

For one thing after the other, make a `Player::empty()` above the `stack`, and call `load(next)` and
`play()` as its `state()` becomes `PlayerState::Ended`. With `background-audio = true` under
`[package.metadata.aratu]` and `player.set_now_playing(NowPlaying::new("Low tide"))` it goes on out of
sight, with its buttons on the lock screen. Google Play then asks what the app plays there, and for a
video that shows it. `aratu docs episode` is a whole screen, and `aratu docs clips` a feed.

What is short, as a bell or the click of a key, is a `Sound::new(include_bytes!("bell.wav"))`: it is
loaded ahead, and `bell.play()` is heard at once. In a test nothing is heard: `playing()` has what would
be, `advance` lets it go on, and `begin_call()` or `press(MediaButton::Next)` is what happens outside of the
app. Linux and Windows play nothing yet.

## microphone

`Recorder::new()`, made while a screen is described, records what is said into a file. `start().await` asks for the
permission, and goes on after a `pause()`. `stop().await` is the file: AAC in an `m4a`, in the cache directory, so move
it if it has to stay. `player.load(file)`, of `media`, plays it, and `net::Request` sends it. `time()` and `level()`,
from 0 to 1, change twenty times in a second, for a clock and for bars that move with the voice:

```rust
let recorder = Recorder::new();
let toggle = move || {
    spawn(async move {
        if recorder.is_recording() {
            note.set(recorder.stop().await);
        } else if recorder.start().await == Err(Error::NotAllowed) {
            open_settings();
        }
    });
};
button(move || if recorder.is_recording() { "Done" } else { "Speak" }).on_tap(toggle)
```

A call pauses it, and so does leaving the app: what was said is kept, and the user goes on with `start`. What the app
and others play stands still while it records. A recording that nobody stopped ends with its screen, and is deleted.
In a test `answer_requests_with(Permission::Granted)`, of `system`, allows it, `speak(0.6)` is a voice, `advance` lets
the time go on, `begin_call()` is a call, and `record_with` gives the file. Linux and Windows record nothing yet.

## pdf

`Document::open(file).await` opens a PDF: the path of one, or the bytes that a server sent. It is an `Error` to show if
the file is damaged, and `Locked` if it wants a password, which goes to `Document::unlock`. `pdf(&document)` shows it,
in all of the element that it is in:

```rust
let bill = Document::open(fetch(address).await?.body).await?;
let shown = signal(0);
page("Bill")
    .trailing(text(move || format!("{} of {}", shown.get() + 1, bill.pages())))
    .filled_by(pdf(&bill).page(shown))
```

A finger scrolls the pages, two zoom, and so do two quick taps. `shown.set(3)` goes to the fourth. For a list of
documents, `bill.picture(0, 200).await` is an image of the first page, 200 pixels wide, and `text_of(page).await` has
the words of one, for a search. In a test a document has three white pages: `open_documents_with` gives another one, as
`Document::blank([[595.0, 842.0]; 9])`, or an error. Linux and Windows open none.

Other files, as a table or a letter, are for `open_file(path).await`, of `system`.

## auth

`sign_in(address, "my-app").await` opens the page and returns the link that it ends with, as in
`my-app://signed-in?code=…`. Keep what that gives in `secret`, of `system`. The user may take a while there, and
Android may end the app: sign in with a `resumable`, of `async`, with the secret of the request in a `step`.

## biometrics

`authenticate("See your cards").await` asks for the face, the finger or the code of the phone, and is
`Ok(())` when its owner holds it. After `Canceled` stay closed, with a button that asks again, and after
`NotSetUp` say that the phone needs a code. It guards what the app shows: a token is still for `secret`,
of `system`. `method()` is what the phone asks for, for the words of a switch, and is `Method::Unknown`
for the first few frames.

`aratu docs diary` is a whole app that only its owner opens. In a test nobody answers at first:
`authenticate_with(|_| Ok(()))` is the owner, and `set_method(Method::Nothing)` a phone without a code.

## web

`Page::from_url("https://example.com").element().flex(1.0)`. Make the page while the screen is
described: it ends with it. `has_loaded()` says that it is there, `http_error()` is the 404 of a page that is
shown, and `load_error()` why none came, for a button that tries again. iOS, macOS and Android have a web view. On
Linux and Windows no page loads, and `load_error()` says so.

A page that ends somewhere, as one for a payment does, stops there, and the app gets the address:

```rust
let page = Page::private();
page.stop_at(["my-app://done", "https://shop.example/done"], move |address| finish(address));
page.load("https://pay.example/begin?order=7");
```

Whether it is paid, only your server knows: that the page came to its end proves nothing.

`page.stay_within(["https://help.example"], system::open_url)` keeps it in one site, and opens the rest in the
browser. A place is a site, `https://*.help.example` for all below it, `https://help.example/faq` for a part, or a
scheme, `my-app:`. Redirects and forms count, and frames in the page do not. What the app loads itself is free. If
there are both rules, `stop_at` comes first: an address is for the first rule that catches it.

`Page::private()` is for a sign-in or a payment. It has no cookies of other pages, and deletes its own when it ends.
An iPhone has them in memory only. Android has them on the disk while the page is open and, if the system ends the
app then, until the next private page. An old web view of Android has no private pages, and `load_error()` says so.
An account of somebody else, such as Google, is for `sign_in` of `auth`: they refuse a page in an app, which could
read the password.

`page.load(Request::get(address).header("Authorization", key))` sends headers, and
`page.load(Request::post(address, "").form([("order", "7")]))` a form. `load_html_at(html, "https://help.example/")`
shows a text of the app, whose links and pictures begin there. `page.load("https://help.example/#low")` then leads to
that place in it, and loads nothing.

A script in the page says something by `app.postMessage("…")`, and the app hears it if it names the site:
`page.on_message("app", ["https://help.example"], |text| …)`. JSON is for more than a word.
`page.evaluate("document.title").await` asks the page. `show(move || page.has_reached_end(), agree)` brings a button
once the last line of the terms has been in sight. A page whose script brings the text after it has loaded is short
until then, and counts as read: let such a page say by a message that it was. On a Mac nobody tells how far a PDF is
scrolled, so it is never read to its end there.

In a test a page loads from `net::respond_with`, and `web::follow_link("/allow")` taps a link in it. An answer with the
status 302 and a `Location` sends it on, to an address that a rule catches as well. `web::post_message("app", "…")`,
`web::scroll_to_end()` and `web::answer_scripts_with(…)` are its scripts and its reader. `aratu docs club` is a whole
sign-in.

## explorer

`explorer::explore(run)`, in a test, uses the app by itself for a few seconds: it taps, types, scrolls,
goes back, and looks at each screen on eight phones: the usual one, in the dark, on its side, with text at
200%, a small one, a small one with such text or with bold letters, and one for more contrast and less
motion. The test ends with what is wrong, the worst first: the line, what to do, and a test that shows
it. Repair what it says and run it again. Pictures are in `target/explorer`. The one whose name ends
with `-screens` is there also if nothing is wrong: the screens on a small phone with text at 200%, side
by side. Look at it, for what is only ugly no rule tells.

An app that asks a server needs an answer here, as in any test: `explore(|| { serve(); run() })`, where
`serve` calls `net::respond_with`. What happens if the server is late, fails or has nothing is tried by
itself. An app that is empty at first shows more with something in it, in a second test:
`explore(|| { persisted("habits", samples()); run() })`, as whoever asks first for a key says what it
begins with.

`check(&mut app)` looks at the one screen that a test has open, and `is_drawn(&app, "Tides")` tells
whether the `canvas` with that label has something in it. What is meant to be so is left out by its rule
and its file:

```rust
Explorer::new(run).allow(Rule::SmallControl, "src/calendar.rs").explore();
```

## android

For an SDK that is only for Java, and for what a phone has and Aratu does not. `aratu docs sdks-android` shows how
the SDK and a class of your own get into the app, and how they are called.

- `run_on_main_thread` is for most calls, as SDKs want that thread. There `env.find_class` finds the classes of the
  app, and an exception ends it, as in an app of Java.
- `callback` makes a `Consumer` of Java from a closure, for one answer. A `NativeClass` has methods that Java calls
  again and again.
- `with_context` works also while the app has no screen.
