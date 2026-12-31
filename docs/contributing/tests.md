# Tests

`cargo test --workspace`, or `sh scripts/check.sh` with the lints. Every module with logic has
tests, and every test runs without a user.

## Where they live

- A test of a private function → the same file, in `#[cfg(test)] mod tests`
- Tests of a whole crate that need its private parts → `src/tests.rs` for the shared helpers, and
  `src/tests/<subject>.rs`, one file per subject. No `*_tests.rs` files.
- A test of the public API → `crates/<crate>/tests/`
- A drawing test → a case in `crates/aratu-render/src/conformance/<subject>.rs`, listed in
  `conformance_tests!`, which each backend runs from its `tests/` on the real GPU
- A test that needs an app on a phone → `test.sh` in `aratu-metal`, `aratu-android`, `aratu-web`,
  `aratu-system`, `aratu-media`, `aratu-push` or `aratu-updates`, which build an example and drive it from inside or
  with the accessibility services. Those of iOS take the booted simulator, or the one whose number is in
  `ARATU_SIMULATOR`: `xcrun simctl list devices` has them
- A test of what the shell has only on Android → beside it, as any other. The `test.sh` of
  `aratu-android` runs it on a device, which `cargo test` on a computer does not
- What every platform's network must do → a case in `crates/aratu-net/src/conformance/`, which
  `request_cases!` and `socket_cases!` run on each of them against a server in the test
- What `aratu patch` makes → `crates/aratu-patch/src/tests/sample`, a program that is built as it was and with
  `cfg(is_after)`, where all kinds of parts change. With a patch it has to show what the new one shows.
  `ARATU_SAMPLE_TARGET`, `ARATU_SAMPLE_LINKER` and `ARATU_SAMPLE_RUNNER` have a phone run it
- Reading data from outside → damaged copies of a good file, from `aratu-damage`: each one is read
  or is an error, and none ends the app
- The code in `docs/GUIDE.md` → `examples/shopping`, whose test finds every block in its source
- What `aratu new` makes → `examples/starter`, which is copied
- `docs/API.md` → `python3 scripts/list_api.py`, after any change of the public API. The check fails
  if it is old
- `shaders.metal` and `shaders.spv` → `ARATU_WRITE_SHADERS=1 cargo test -p aratu-metal -p aratu-vulkan
  --test shaders`, after any change of a shader. The same tests fail if they are old (ADR-0060)

## On Linux and on a Mac

The CI runs them on Linux, where machines are free (ADR-0166), and all of them on a Mac for each
version. A text has the font of Ubuntu there. A test that is about the font of an iPhone, or about
what only its system does, says so and is left out: `#[cfg_attr(not(target_vendor = "apple"),
ignore = "it is about the fonts of an iPhone")]`. Others hold with any font: they compare two
texts, or ask for the frame of one, and expect no width of letters as a number.

## On older phones

What needs a phone runs on a new system, day by day. **Before a version, and after a change of what only an older one
does, it runs on older ones too** (ADR-0172).

- **Android 11**: `sdkmanager "system-images;android-30;default;arm64-v8a"`, then `avdmanager create avd -n oldest -d
  pixel_5 -k "system-images;android-30;default;arm64-v8a"` and `emulator -avd oldest`. With `ANDROID_SERIAL` as `adb
  devices` has it, `sh crates/aratu-android/test.sh` runs there. Its web view is of 2020, where a phone has a new one
  from the store. What that one cannot do, such as a private page, the tests know.
- **Android 12 to 16**: the same with `android-31` to `android-36`. The way to the window, to the keyboard of a native
  view and to a web page is another one on almost each. `ONLY="RestTest FieldTest PageTest"` before the command runs
  these three, in a few minutes.
- **iOS 18**: Xcode downloads it under Settings, Components, and `xcrun simctl create oldest "iPhone 16"
  com.apple.CoreSimulator.SimRuntime.iOS-18-3` makes the phone. `ARATU_SIMULATOR` has its number. It hides the keyboard
  until it is told not to, after each start: `xcrun simctl spawn <number> defaults write
  com.apple.keyboard.preferences AutomaticMinimizationEnabled -bool false`.

Where an old system does something else, the test asks for the version and says what it expects there. The keyboard of
each phone is another one, so a test that writes brings its own, `PlainKeyboard`.

## Pixels

A drawing test builds a small scene, draws it offscreen and checks exact pixels and uploaded bytes.
A backend implements `TestBackend` and gets every case from `conformance_tests!`; one that uploads
nothing sets `COUNTS_UPLOADS = false` and only runs the pixel checks. Use pure colors (0 or 255 per
channel), so that the comparison is exact, and a viewport that is not square, to catch a flipped
axis.

Without a GPU the test is **skipped**: `TestBackend::open` returns `None`. A Mac has no Vulkan, so
`cargo test` skips that backend there, and the CI has a driver for it on Linux; `sh
crates/aratu-vulkan/test.sh` runs it on the drivers of the Android emulator with the validation
layer, and with `device` on a phone or an emulator. Run it after any change to the backend: the
software drivers find what a real GPU tolerates.

## Incremental against from scratch

What is updated by small changes must end up equal to what is built at once. Tests make random
changes and compare. In `aratu-ui`: `tests/random.rs` with the same screen mounted again,
`tests/nodes/random.rs` with a tree described at once that leaves nothing out, `tests/walk.rs`
with an app that opens where a walk by finger and by code ended, and `tests/measured_rows.rs`
with rows that are measured alone. `random_changes_look_as_if_drawn_anew` has the pixels of a
new backend. In `aratu-vector` a drawing that changes ends as if it were painted anew. A
failure prints its seed, and `FIRST_SEED` and `SEEDS` run others. A new feature of the host or
of a backend adds its changes to them.

A walk also has the app sleep while the compositor plays what moves, as on a phone, and expects no
jump when a finger takes that back. `Headless::play` does it in other tests: what is thrown, slides
or flies is right in each frame of the app and may still be wrong as it is played.

## Used in real time, and played again

`tape_live` runs an app in real time while a script touches it, with threads and a real server, and `Replay`
plays its session again (ADR-0133). Each call has to show the same: `tests/tape/servers.rs` in `aratu-ui`,
`tests/library.rs` in `aratu` and `tests/session.rs` in `examples/mail`. `SEED` and `SECONDS` run
others. What comes to an app by a new way belongs in one of them.

## All of it as data

What `aratu patch` brings to an app is run by an interpreter. `python3 -B scripts/as_data.py aratu-layout` runs the
tests of a crate with **each of its functions as data**, and expects the same of them. So whatever the framework does is
a test of the interpreter, too. Nothing unwinds through data, so tests that panic are left out, and told. It takes a
minute for a small crate, and ten for `aratu-ui`. Run that one after a change of `aratu-interpreter` or `aratu-patch`:
the CI does it for a version. Parts of the interpreter are only there in an optimized build, so its own tests need one
as well: `cargo test --release -p aratu-interpreter`.

## Apps without a window

`aratu_ui::Headless` runs a root element and drives it like a user: `tap` and `find` take the text
on the screen, `drag`, `type_text` and `go_back` send the input that the shell sends, and `settle`
runs the animations to their end. It does what a person can, and ends the test where one could not
go on (ADR-0121): what is out of sight takes a `scroll_to` first. See `examples/mail/src/tests.rs`.

`picture` returns the pixels of the screen, drawn by `aratu-raster`, and `save_picture` writes them to
a PNG file. **Look at the picture of a screen you changed** before saying that it looks right. No
picture of letters is kept in the repository, for each system draws them in its own way.

## Performance is tested with counts, not with a clock

Time depends on the machine; bytes and draw calls do not. A test that counts locks in the rule that
the cost follows the size of the change:

```rust
scene[layer].quads.set_position(ids[5_000], 2.0, 200.0);
assert_eq!(backend.sync(&mut scene), SyncStats { bytes: PAGE_SLOTS as u64 * RECT_BYTES, writes: 1 });
```

Times go in `docs/benchmarks/` (`performance.md`).

## How to write one

- **The name is a sentence that states the behavior**, with the words a user of the crate would use:
  `an_invalid_url_is_rejected`, not `test_url` nor `an_address_that_is_none_is_refused`.
- **Three cases:** what should happen, what should **not**, and the edge case.
- **One behavior per test.** If the name needs "and", it may be two tests.
- **No `unwrap()` that hides what failed:** `expect("a response")`, or `assert_eq!` with a message.
- **A bug fix starts with the test that fails.**
