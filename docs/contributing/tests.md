# Tests

`cargo test --workspace`. Every module with logic has tests, and every test runs without
interaction.

## Where they live

- Unit test of a private function → in the same file, in `#[cfg(test)] mod tests`
- Tests of a whole crate that need its private parts → `src/tests.rs` for the shared helpers, and
  `src/tests/<subject>.rs`, one file per subject. No `*_tests.rs` files.
- Test that uses only the crate's public API → `crates/<crate>/tests/`
- Drawing test → a case in `crates/aratu-render/src/conformance/<subject>.rs`, listed in
  `conformance_tests!` and run by each backend from its own `tests/` on the real GPU

## Drawing is tested with pixels

The test builds a small scene, draws it offscreen and checks exact pixels and uploaded bytes. A
backend implements `Stage` and gets every case through `conformance_tests!`; a backend that uploads
nothing sets `COUNTS_UPLOADS = false` and runs the pixel checks alone. Use pure colors (0 or 255 per
channel) so the comparison is exact, and a non-square viewport to catch a flipped axis.

On a machine without a GPU the test **skips** instead of failing: `Stage::open` returns `None`. A
Mac has no Vulkan, so there `cargo test` skips that backend. `sh crates/aratu-vulkan/test.sh` runs
it on the drivers that come with the Android emulator, with the validation layer on, and with
`device` inside a phone or an emulator. Run it after touching the backend: the layer and the
software drivers find what a GPU lets pass.

## Changing is compared with starting over

What is kept up to date by small changes must end up as if made at once. Two tests make random
changes and compare: `tests/random.rs` in `aratu-ui`, a screen with the same one mounted anew, and
`random_changes_look_as_if_drawn_anew`, the pixels of each backend with those of a new one. A
failure prints its seed. When adding a feature to the host or to a backend, add its changes there.

## An app is tested without a window

`aratu_ui::Headless` runs a root element at a size and drives it as a person would: `tap` and `find`
go by the text on the screen, `drag`, `type_text` and `go_back` by the same input the shell sends,
and `settle` runs animations to their end. `examples/mail/src/tests.rs` shows it.

## Performance is tested with counts, not with a clock

Time varies with the machine; bytes and draw calls do not. The rule "the cost follows the size of
the change" is locked in by a test that counts:

```rust
scene[layer].set_position(ids[5_000], 2.0, 200.0);
assert_eq!(stage.sync(&mut scene), SyncStats { bytes: PAGE_SLOTS as u64 * RECT_BYTES, writes: 1 });
```

Clock numbers go in `docs/benchmarks/`, measured by the protocol in `performance.md`.

## How to write

- **The name is a sentence that states the behavior:** `moving_a_layer_uploads_only_its_uniform`,
  not `test_offset`.
- **Three cases:** the happy path, what must **not** happen, and the edge case.
- **One behavior per test.** If the name needs "and", it is two tests.
- **No `unwrap()` hiding what failed:** `assert_eq!` with a message at the point it checks.
- **A bug fix starts with the failing test.**
