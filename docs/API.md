# The public API

Every public function of Aratu, with what it does. `scripts/list_api.py` makes this file from the
sources. `aratu docs` prints a part of it by the word that begins its heading.

- `~f32` is a value that may change: an `f32`, a signal or a memo of one, or a closure that returns
  one, as in `.width(200.0)` and `.width(move || size.get())`. The closure runs again when a signal
  that it reads changes.
- `~text` is a `&str`, a `String`, a number or an `Option` of one, and may change in the same ways:
  `text("Hi")`, `text(count)`, `text(move || format!("{} left", count.get()))`.
- A method that returns nothing here returns what it is called on, to go on with, as in
  `column().gap(8.0).child(text("Hi"))`.
- The traits of a type are at the end of its line, as `Copy + Ord + Hash + Serialize`, without those that come
  with them: what is `Copy` is `Clone`, what is `Ord` is `Eq`, and what is `Serialize` is `Deserialize`.
- `use aratu::prelude::*;` is for all files of an app: it has what is in `aratu`, the controls of
  `aratu::components`, and `persisted`. The rest is in the module that a heading names. Some modules
  need a feature of `aratu` in `Cargo.toml`.

## elements: What a screen is made of

A screen is a tree of elements, which functions return: `column().gap(8.0).child(text("Hi"))`. Look
in `components` first: pages, buttons, rows of a list, cards and fields are ready-made there. What
comes and goes is in a `show`, what there is for each item in an `each`, and one of several states,
such as loading, failed and there, in a `one_of`. A text that is `None` takes no room.

- `.child(child: impl Into<Element>)`
- `.children<E: Into<Element>>(children: impl IntoIterator<Item = E>)`
- `struct Element`: The description of an element and its children, consumed when it is mounted.
- `column() -> Element`
- `row() -> Element`
- `text(content: ~text) -> Element`: A line or a paragraph. It takes no room while it is `None`.
- `rich(spans: ~Vec<Span>) -> Element`: A text made of spans.
- `span(words: impl Into<String>) -> Span`: A `Span` with this text.
- `struct Span`: A part of a `rich` text. Without properties of its own, it has the style of the text.
- `.bold()`
- `.weight(weight: Weight)`
- `.italic()`
- `.color(color: ~Rgba)`
- `.font(family: &'static FontFamily)`
- `.underline()`
- `.background(color: ~Rgba)`: Paints a color behind the letters, as of a word that is looked for.
- `.strike()`: Draws a line through the text.
- `.on_tap(tap: impl FnMut())`: Makes the span a link.
- `icon(icon: ~Icon) -> Element`: An icon in one `color`. Its side is the `font_size`, 24 by default.
- `image(source: ~ImageSource) -> Element`: An image, decoded at the size of its box. Set its size, or one side and the aspect ratio. A GIF, a WebP or a PNG with several frames moves while it is in sight.
- `canvas(draw: impl Fn(&mut Canvas)) -> Element`: An element that the app draws, and draws again when its size or a signal that `draw` read changes. A screen reader says the texts on it, or its `accessibility_label` if it has one.
- `native(view: NativeView) -> Element`: A `UIView`, `NSView` or Android `View`, created when the element is mounted, with the size of the element. What its events change in the thread of the app is drawn by itself.
- `show(when: ~bool, child: impl Fn() -> Element) -> Element`: Mounts `child` while `when` is true.
- `overlay(when: ~bool, child: impl Fn() -> Element) -> Element`: Mounts `child` over the whole app while `when` is true, for sheets, dialogs and menus. The last one to open is on top. It can be anywhere in the tree, where it takes no space.

## layout: Sizes, room and places

As flexbox in CSS. `flex(1.0)` takes the room that is left, and the children of a `column` are as
wide as it is. What has to cover the padding of its column, as a photo at the top of a card, is
`.edge_to_edge()`, unless a signal gives that padding, as the safe area. A `page`, of `components`,
scrolls and keeps clear of the notch, the bars and the keyboard by itself. A screen without one
takes `.padding_edges(safe_area)`. `aratu docs poster` has words over a picture, labels that wrap
and a button that stays at the bottom.

- `.length(side: Side, length: ~Length)`: Sets any of the lengths, in points, as a fraction of what it is in or automatic.
- `.width(pixels: ~f32)`
- `.height(pixels: ~f32)`
- `.size(width: f32, height: f32)`
- `.width_fraction(part: ~f32)`: Sets the width as a fraction of the parent's, from 0 to 1.
- `.height_fraction(part: ~f32)`: Sets the height as a fraction of the parent's, from 0 to 1.
- `.min_width(pixels: ~f32)`
- `.max_width(pixels: ~f32)`
- `.min_height(pixels: ~f32)`
- `.max_height(pixels: ~f32)`
- `.fill()`: Takes the whole size of the parent, or what its siblings leave. The root of the app and the screens of a `stack` or `tabs` do it by themselves, if they are given no size.
- `.grow(factor: ~f32)`
- `.shrink(factor: ~f32)`: Sets the share of the element when its line is too full. Without it a size in points is kept, and the rest gives way: a text wraps, and what scrolls gets shorter.
- `.flex(share: ~f32)`: Takes a share of the free space of the parent, whatever the size of the content.
- `.hidden(hidden: ~bool)`: Removes the element from the layout and the screen while true. Said more than once, it is hidden while any of them is.
- `.wrap()`
- `.padding(pixels: ~f32)`
- `.padding_horizontal(pixels: ~f32)`: Sets the padding of the left and of the right. Of two that set the same side, the later one counts: `.padding(16.0).padding_top(0.0)`.
- `.padding_vertical(pixels: ~f32)`: Sets the padding of the top and of the bottom.
- `.padding_top(pixels: ~f32)`
- `.padding_right(pixels: ~f32)`
- `.padding_bottom(pixels: ~f32)`
- `.padding_left(pixels: ~f32)`
- `.padding_edges(insets: ~Insets)`: Sets the padding of all sides, as those that `safe_area` returns. Sides add up: `Insets::horizontal(16.0) + Insets::top(8.0)`.
- `.aspect_ratio(ratio: f32)`: Sets the ratio of width to height, used when only one of them is set.
- `.absolute()`: Places the element with `top`, `right`, `bottom` and `left` inside its parent. It covers what is in the flow and is not `relative`, and the absolute elements before it.
- `.relative()`: Paints the element over the ones before it in the same parent, also over the absolute ones, as in CSS. It stays in the flow.
- `.top(pixels: ~f32)`
- `.right(pixels: ~f32)`
- `.bottom(pixels: ~f32)`
- `.left(pixels: ~f32)`
- `.inset(pixels: f32)`: Sets the same distance from the four edges of the parent.
- `.margin(pixels: ~f32)`: Keeps the four sides apart from what is around the element. Less than zero pulls it over its neighbors.
- `.margin_edges(insets: ~Insets)`: Sets a margin for each side.
- `.margin_auto()`: Lets the margins take the room that is left, the same on opposite sides.
- `.gap(pixels: ~f32)`
- `.column_gap(pixels: ~f32)`: Sets the gap between children side by side, apart from the one between those over others.
- `.row_gap(pixels: ~f32)`: Sets the gap between children over others, apart from the one between those side by side.
- `.reverse()`: Lays the children out from the other end, the first one last.
- `.arrange(rules: Rc<dyn Arrange>)`: Lays out the children by rules of the app, in the place of the ones of rows and columns. A child that they put over another has to be `absolute`.
- `.align(align: Align)`: Aligns the children across the main axis. By default they fill it.
- `.align_self(align: Align)`: Aligns this element across the main axis of its parent.
- `.justify(justify: Justify)`: Distributes the children along the main axis.
- `.center()`: Centers the children on both axes.
- `.edge_to_edge()`: Takes the element to the edges of the column around it, over a padding that follows no signal, as a photo at the top of a card. Its own padding at the sides is no less then, and two such have no gap.
- `enum Align { Stretch, Start, Center, End, Baseline }`: How children align on the cross axis. `Copy + Default + Eq`
- `enum Justify { Start, Center, End, SafeEnd, SpaceBetween, SpaceAround, SpaceEvenly }`: How children are distributed on the main axis when there is room left. Those that do not fit go past the start with `End`, and past the end with `SafeEnd`. `Copy + Default + Eq`
- `enum Side { Width, Height, MinWidth, MinHeight, MaxWidth, MaxHeight, Left, Top, Right, Bottom, Basis, MarginLeft, MarginTop, MarginRight, MarginBottom, PaddingLeft, PaddingTop, PaddingRight, PaddingBottom, ColumnGap, RowGap }`: The lengths of a style. A margin that is `Auto` takes what is left of the room. A fraction of a margin or a padding is of the width of the parent, and one of a gap of the element itself. `Copy + Eq`
- `Side::{MARGINS, PADDINGS, GAPS}`
- `enum Length { Auto, Points(f32), Fraction(f32) }`: A length: set by the content, in points, or a fraction of the parent. `Copy + Default + PartialEq`
- `struct Insets { top: f32, right: f32, bottom: f32, left: f32 }`: Distances from the edges of a rectangle, in points. `Copy + Default + PartialEq`
- `Insets::all(value: f32)`
- `Insets::horizontal(value: f32)`
- `Insets::vertical(value: f32)`
- `Insets::top(value: f32)`
- `Insets::right(value: f32)`
- `Insets::bottom(value: f32)`
- `Insets::left(value: f32)`

## texts: Fonts, lines and icons

`title`, `heading`, `body` and `caption` of `components` have the sizes and the colors of the theme.
Letters grow as the user asks the system for, so give a text no height: it wraps, and pushes the
rest. Only what has no room to grow, such as an icon in a bar of your own, gets a bound, with
`.max_text_scale(1.4)`. The usual icons are there, as `icon(icons::STAR)`, and `components` lists
them. Another one is an SVG file in one color, such as those of Lucide or Feather: `Icon::new` takes
its text, by `include_str!` or written there. `icons::STAR.filled()` is the star that was given.

- `.font(family: &'static FontFamily)`: Sets the font family. The system's fonts are used for the characters it lacks.
- `.font_size(pixels: f32)`
- `.max_text_scale(scale: f32)`: Limits how much a text or an icon grows for a user who asks the system for large text, in a place that does not grow with it: 1.3 is a third more at most, and 1 as it is written.
- `.color(color: ~Rgba)`
- `.line_height(pixels: f32)`: Sets the distance between baselines, in points. Without it lines are as tall as their font, as in the system's own texts.
- `.weight(weight: Weight)`
- `.bold()`
- `.italic()`
- `.letter_spacing(points: f32)`: Adds space between characters, in points; it can be negative.
- `.tabular_figures()`: Gives all digits the same width, so that a changing number does not move.
- `.text_align(align: TextAlign)`: Aligns the lines inside the width of the element.
- `.text_align_vertical(align: TextAlign)`: Places the lines in an element that is taller than them. By default they start at its top.
- `.line_align(align: TextAlign)`: Places the letters in lines that a `line_height` makes taller than their font. By default they are in the middle.
- `.snap_lines_to_last()`: Keeps the lines whole pixels above the last one, as a `UILabel` does. By default each is at its nearest pixel, and stays there as others come after it.
- `.snap_letters()`: Starts each letter at a whole pixel, as a `TextView` does. By default letters stand between pixels too, closer to where their font has them.
- `.optimal_line_breaks()`: Chooses the lines of a paragraph together, for them to end near each other. A `TextView` does it. By default each line takes all the words that fit in it.
- `.justified()`: Widens the spaces of each line that wraps, for it to reach both sides. The last line of a paragraph is where `text_align` places it.
- `.max_lines(lines: u32)`: Limits the number of lines. A text ends with an ellipsis; a field scrolls, and has at most three fifths of what the keyboard leaves of the window.
- `.without_ellipsis()`: Ends a text that has more than `max_lines` after the last word that fits, with no ellipsis.
- `enum TextAlign { Start, Center, End }`: Where a text stands in the room it has: across in the direction of the text, and down from the top. `Copy + Default + Eq`
- `struct Weight`: A font weight from 100 to 900. `Copy + Eq + Hash`
- `Weight::{THIN, LIGHT, REGULAR, MEDIUM, SEMIBOLD, BOLD, HEAVY, BLACK}`
- `struct FontFamily`: A font family: files bundled with the app, or a design of the system font. `PartialEq`
- `FontFamily::{MONOSPACED, SERIF, ROUNDED}`
- `FontFamily::new(files: &'static [&'static [u8]])`: Creates a family from font files, as `include_bytes!` returns them.
- `.files() -> &'static [&'static [u8]]`
- `.design() -> Option<Design>`
- `struct Icon`: An icon, drawn at the size and in the color of the text around it. `Copy + PartialEq`
- `Icon::new(svg: &'static str)`: An icon from the text of an SVG file.
- `Icon::system(name: &'static str)`: An icon of the system, by its name in SF Symbols, with lines as heavy as the text. Only Apple's systems have them: on others nothing is drawn.
- `.on_android(svg: &'static str)`: The same icon with another drawing on Android, from the text of an SVG file, for what people there know in another shape.
- `.filled()`: The same icon with what its lines close filled, as a star that was given. One of the system is its variant that ends in `.fill`.
- `.directional()`: The same icon for what points along a line, as an arrow to the next page does: it points the other way in an app that runs from right to left.

## colors: Backgrounds, borders, shadows and images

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

- `.background(color: ~Rgba)`
- `.gradient(gradient: ~Gradient)`: Sets a gradient, which replaces the background.
- `.shadow(shadow: ~Shadow)`: Adds a shadow under the element, and under those that it has. It does not receive taps.
- `.inner_shadow(shadow: ~Shadow)`: Adds a shadow inside of the border, over the background and under what is in the element, as an `inset` one of CSS.
- `.mask(mask: impl Into<Self>)`: Shows the element only where `mask` is opaque, whatever its color, and as much as it is. It is laid out in a column as large as the element, and takes no touches.
- `.radius(radius: f32)`
- `.corners(corners: Corners)`: Sets which corners `radius` rounds.
- `.corner_radius(corners: Corners, radius: f32)`: Gives some corners another radius than the one `radius` gave to all of them before.
- `.border(width: f32, color: ~Rgba)`
- `.border_edges(widths: Insets, color: ~Rgba)`: Adds a border with its own width on each side.
- `.material(material: ~Material)`: Shows a material of the system behind what is in the element, as round as it is, in the place of its `background`. That shows where there is none: on Android, and with less transparency.
- `.fit(fit: Fit)`
- `.pixels_per_point(pixels: f32)`: Sets how many pixels of an image go in a point with `Fit::Center`: 3 for one that was made for screens with as many. It is 1 by default. Drawings and icons have their size in points.
- `.keep_loaded()`: Loads the image also while it is out of sight, and keeps it then, as for what comes in sight fast.
- `.image_state(state: Signal<ImageState>)`: Tells a signal whether the image is there, for what to show in its place: a child of the image is over it. Setting `Loading` after it failed asks for it again.
- `.drop_shadow(shadow: ~Shadow)`: Adds a shadow with the shape of what shows of an image, and not of its box as `shadow` does. The first one goes over the others. What it spreads does not count.
- `.tint(color: ~Rgba)`: Paints all that shows of an image in one color. In a field, it is the color of the caret, the selection and its handles, which is that of the text by default.
- `struct Rgba`: An sRGB color with straight alpha, one byte per channel. `Copy + Default + Eq + Hash`
- `Rgba::{TRANSPARENT, BLACK, WHITE}`
- `Rgba::rgb(r: u8, g: u8, b: u8)`
- `Rgba::new(r: u8, g: u8, b: u8, a: u8)`
- `Rgba::hex(rgb: u32)`
- `.with_opacity(opacity: f32)`: Returns the same color with another opacity, from 0 to 1.
- `.mix(other: Self, amount: f32)`: Returns the color between this one and another, at `amount` of the way from 0 to 1.
- `.over(below: Self)`: Returns the color that is seen when this one is painted over another.
- `light_dark(light: Rgba, dark: Rgba) -> impl Fn() -> Rgba + Copy`: Returns a color for light mode and another for dark mode. Pass it where a color is reactive.
- `struct Gradient`: A linear gradient, from the top to the bottom by default. Colors are mixed as in CSS: one that fades into `Rgba::TRANSPARENT` keeps its hue. `Clone + Default + PartialEq`
- `Gradient::new(stops: impl IntoIterator<Item = impl Into<ColorStop>>)`: Spreads the colors evenly, or puts those that come with a place there, as in `[(0.0, SKY), (0.7, SAND), (1.0, SEA)]`.
- `.angle(radians: f32)`: Goes at an angle from the way up, clockwise: at 0 to the top, and from corner to corner in between, as in CSS.
- `.between(start: [f32; 2], end: [f32; 2])`: Goes from one point of the box to another. `[0.0, 0.0]` is its top left corner, and `[1.0, 1.0]` its bottom right one.
- `.stretched_between(start: [f32; 2], end: [f32; 2])`: Goes from one point to another in a square, which is then stretched into the box, as in a `CAGradientLayer`.
- `struct ColorStop { color: Rgba, place: Option<f32> }`: A color of a gradient. Those with no place are evenly between the others. `Copy + PartialEq`
- `struct Shadow { color: Rgba, blur: f32, offset: [f32; 2], spread: f32 }`: A box shadow, with the meaning its parts have in CSS. `Copy + Default + PartialEq`
- `Shadow::new(blur: f32)`: The shadow of something that lies over the rest, and higher with a larger `blur`. Its parts can be others: `Shadow { color, ..Shadow::new(12.0) }`.
- `struct Corners`: A set of corners of a box. `Copy + Default + Eq + Hash`
- `Corners::{NONE, TOP_LEFT, TOP_RIGHT, BOTTOM_LEFT, BOTTOM_RIGHT, TOP, BOTTOM, LEFT, RIGHT, ALL}`
- `.contains(other: Self) -> bool`
- `enum ImageSource { Pixels(Image), Static(&'static [u8]), Bytes(Arc<[u8]>), File(PathBuf), Url(Arc<str>), System(Arc<str>, Weight), Drawing(Sketch) }`: The source of an image. Elements with an equal source share the decoded image. `Clone + Eq`
- `ImageSource::url(address: impl Into<Arc<str>>)`: An image requested over HTTP when it is about to become visible. Its cache is the system's.
- `ImageSource::system(name: impl Into<Arc<str>>)`: An icon of the system, in black or in the color of its `tint`.
- `.weight(weight: Weight)`: Makes the lines of an icon of the system as heavy as those of a text. Others stay as they are.
- `.size_beside_text(font_size: f32) -> Option<[f32; 2]>`: The size in points of an icon of the system beside a text of that size, for boxes that show several in one scale. `None` for other images.
- `enum ImageState { Loading, Shown, Failed }`: Whether an image is there, as `image_state` tells. `Copy + Default + Eq`
- `preload_image(source: impl Into<ImageSource>, size: [f32; 2])`: Loads an image before anything shows it, such as that of the next page, for a box of `size` points. An element that shows it then has it at once.
- `enum Fit { Cover, Contain, Fill, Center }`: How an image is fitted to its box: cropped, letterboxed, stretched, or at its own size in the middle and cropped where it is larger. `Copy + Default + Eq + Hash`
- `struct Material { kind: MaterialKind, tint: Option<Rgba>, group: Option<GlassGroup>, is_interactive: bool }`: What the system shows behind its bars, menus and sheets, made of what is under it. An app takes one of its constants and changes that, as a version may give it more parts. `Copy + Eq + Hash`
- `Material::{GLASS, CLEAR_GLASS, BAR, ULTRA_THIN, THIN, REGULAR, THICK}`
- `.tint(color: Rgba)`: Gives it a color. Over a blur the color is painted, so it has to let some of it through.
- `.group(group: GlassGroup)`: Puts glass in a group, which is painted where its lowest glass is. Only iOS 26 and macOS 26 have them.
- `.interactive()`: Lets glass light up and grow under a finger, for buttons and other controls. Only iOS has it.
- `enum MaterialKind { Glass, ClearGlass, Bar, UltraThin, Thin, Regular, Thick }`: How a material lets what is under it through. `Copy + Eq + Hash`
- `struct GlassGroup`: Glass that is one piece where it is close together, and that the system draws at once. `Copy + Eq + Hash`
- `GlassGroup::new(spacing: f32)`: Makes a group whose glass begins to join when it is as close as this, in points.
- `.spacing() -> f32`

## gestures: Taps, drags, pinches and fingers

What is tapped and is no button or row shows it with `.fade_on_press()`, as
`card().fade_on_press().on_tap(open)`.

Ready-made: `swipeable`, `refreshable`, `sheet` and `slider` in `components`, `reorderable` in
`lists`, and `zoomable` here, which is all that a photo needs. `on_pan` hears a drag along its axis
and leaves the others to what scrolls: `x.update(|x| *x += pan.step[0])` goes along with the finger.
`on_touch` takes the finger as it goes down, so that nothing scrolls: to draw, or to turn a knob.
A line is drawn up to `touch.ahead`, and keeps `touch.at`: `aratu docs ink` has a place to sign, and
`aratu docs cards` cards to throw to a side. Any element can be off for a while with all that is in
it: `form.disabled(is_sending)`.

- `.hit_test(finds: ~HitTest)`: Sets what a finger finds in the element and in all that is inside: each box, which is the default, only those that hear of fingers, as in the views of Android, or none.
- `.measure(size: Signal<[f32; 2]>)`: Tells a signal the size that the layout gives the element, in points.
- `.on_touch(handler: impl FnMut(Touch))`: Called for each finger that goes down on the element, at once, and with each of its moves. The finger is the element's: it scrolls nothing. What is inside and takes gestures keeps its own.
- `.on_touch_within(handler: impl FnMut(Touch) -> bool)`: Called for each finger in the element, as it goes down and moves, before it scrolls or taps. `true` takes the finger for the element, except one that stopped a list: it is the list's.
- `.on_tap(handler: impl FnMut())`
- `.on_tap_at(handler: impl FnMut(TapPosition))`: Like `on_tap`, and tells where the tap was. One of a screen reader is at the center.
- `.on_double_tap(handler: impl FnMut(TapPosition))`: Called on the second of two quick taps, and on the fourth. `on_tap` is called for each.
- `.on_press(handler: impl FnMut(bool))`: Called with `true` when a pointer goes down on the element, and with `false` when it lifts or leaves.
- `.on_press_outside(handler: impl FnMut())`: Called when a finger or the mouse goes down outside of the element, or a wheel starts to scroll there, before what is there hears of it. For what goes away then, as a menu.
- `.on_long_press(handler: impl FnMut())`: Called when a pointer has been held still on the element for half a second. No tap follows.
- `.on_long_press_at(handler: impl FnMut(TapPosition))`: Like `on_long_press`, and tells where the pointer went down, for what opens there.
- `.on_pan(axis: PanAxis, handler: impl FnMut(Pan))`: Called while a pointer drags the element, if the drag started along `axis`. It cancels taps and scrolling. Drags that start in another direction are for what is around.
- `.on_held_pan(handler: impl FnMut(Pan))`: Called while a finger that was held on the element for half a second drags it, from the moment that it was, and nothing scrolls. A mouse does not have to wait.
- `.on_inner_drag(handler: impl FnMut(InnerDrag) -> f32)`: Called while a finger drags a vertical scroll element inside, before its content moves and with what is left of the drag at an end of it. Returns the part it takes, which moves no content.
- `.contain_drags()`: Keeps the drags and the wheel over the element from moving what is around it. A list at its end or a map inside of a page can use it.
- `.on_pinch(handler: impl FnMut(Pinch))`: Called while two fingers move, scale or rotate the element.
- `.fade_on_press()`: Fades the element while a finger is on it, as what can be tapped does. The buttons and rows of `components` show it by themselves.
- `.disabled(disabled: ~bool)`: Turns the element and all that is in it off while `disabled` is true: it takes no taps, drags nor text, a screen reader says so, and it is faded. What scrolls still does.
- `.zoomable(most: f32)`: Zooms the element up to `most` times with a pinch or a double tap, and pans it while zoomed.
- `struct TapPosition { about: [f32; 2], size: [f32; 2] }`: Where an element was tapped, relative to its center, in points. `Copy + PartialEq`
- `enum PanAxis { Horizontal, Vertical, Left, Right, Up, Down, Any }`: The direction a drag must have to start a pan. `Copy + Eq`
- `struct Pan { phase: PanPhase, from: [f32; 2], at: [f32; 2], by: [f32; 2], step: [f32; 2], speed: [f32; 2], size: [f32; 2] }`: A pan, in points and points a second. The finger went down at `from` and is `at`, in the element. It went `by` since the drag was taken for a pan, and `step` since the handler was called last. `Copy + PartialEq`
- `enum PanPhase { Moved, Released, Cancelled }`: `Copy + Eq`
- `struct Pinch { phase: PanPhase, about: [f32; 2], by: [f32; 2], scale: f32, turn: f32, speed: [f32; 2], size: [f32; 2] }`: A pinch. `about` is relative to the center of the element, in points; `scale`, `turn` and `by` are measured from its start. `Copy + PartialEq`
- `enum InnerDrag { Before(f32), Left(f32), Released(f32) }`: A drag of a vertical scroll element, as an element around it is offered it. `Copy + PartialEq`
- `struct Touch { phase: TouchPhase, holder: TouchHolder, finger: u32, at: [f32; 2], ahead: [f32; 2], in_window: [f32; 2], time: Duration, taps: u32, size: [f32; 2] }`: A finger on an element, in points from its top left corner, `time` after it went down. What is drawn goes `ahead`, where it will be as the frame shows, and `taps` is 2 if it may tap a second time. `Copy + PartialEq`
- `enum TouchHolder { Nobody, Own, Other }`: Who has a finger, seen from an element that hears of it: nobody yet, the element, or something else that scrolls, pans or took it. `Copy + Eq`
- `enum TouchPhase { Began, Moved, Ended, Cancelled }`: `Copy + Eq`
- `enum HitTest { Boxes, Listeners, Nothing }`: What a finger finds in an element and in all that is inside of it. `Copy + Default + Eq`
- `haptic(haptic: Haptic)`: Plays a vibration, on phones that can and whose user allows it.
- `enum Haptic { Selection, Light, Medium, Heavy, Success, Warning, Error }`: A vibration that goes with something the user did. `Copy + Eq`

## lists: Scrolling, lists and one child for each item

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

- `scroll() -> Element`: A column that scrolls vertically.
- `horizontal_scroll() -> Element`: A row that scrolls horizontally.
- `list(count: ~usize, row_height: f32, row: impl Fn(Signal<usize>) -> Element) -> Element`: A list of `count` rows of the same height. Only the rows near the visible area are mounted.
- `list_of<T: Clone + PartialEq, K: Hash>(items: ~Vec<T>, key: impl Fn(&T) -> K, row: impl Fn(Signal<T>) -> Element) -> Element`: A list with a row for each item, of which only those near the visible area are mounted. The key is what an item has for itself, such as its `id`. A row gets a signal of its item, as in `each`.
- `measured_list(count: ~usize, estimated_height: f32, row: impl Fn(Signal<usize>) -> Element) -> Element`: A list whose rows are measured when they are mounted; until then their height is estimated.
- `variable_list(heights: ~Vec<f32>, row: impl Fn(Signal<usize>) -> Element) -> Element`: A list with a height for each row. Every height must be positive and finite.
- `section_list(sections: impl IntoIterator<Item = Section>, row: impl Fn(Memo<SectionRow>) -> Element) -> Element`: A list of sections with headers. See `sticky_headers`.
- `struct Section { header_height: f32, row_heights: Vec<f32> }`: A header and its rows, with their heights in points. `Clone + PartialEq`
- `enum SectionRow { Header { section: usize }, Item { section: usize, index: usize } }`: The section and index that a row of a `section_list` shows. `Copy + Eq`
- `one_of<T: Clone + PartialEq>(state: ~T, child: impl Fn(T) -> Element) -> Element`: Shows what `child` makes of a state, such as one of loading, failed and there, and makes it anew once that is another one. What it shows is as large as the element.
- `.horizontal()`: Lays the content of a scroll element out from left to right, and scrolls it that way. The heights of a list are widths then, and its rows are as tall as the list.
- `.both_ways()`: Scrolls the other way too, as a table or a map does. All in it is as wide as the widest, or as tall as the tallest if it is `horizontal`.
- `.headers(is_header: impl Fn(usize) -> bool)`: Tells which rows are headers, for `sticky_headers`. Each takes a whole line of a list that has `columns`. All rows are asked for whenever the list changes.
- `.sticky_headers()`: Keeps the last of the `headers` that went by at the top of the list, until the next one comes.
- `.anchored(anchor: ~Option<Anchor>)`: Shows a row of the list wherever it is, and keeps it in place while rows are measured, come and go and the view changes size, until the content is scrolled. Another anchor takes the list to it.
- `.keys<K: Hash>(key: impl Fn(usize) -> K)`: Identifies the rows by key, so that each one follows its item when the list changes. The row of an item that went reads nothing more, so that `items[index.get()]` needs no check.
- `.kinds<K: Hash>(kind: impl Fn(usize) -> K)`: Tells the kind of each row, such as a header or a message. A row that scrolls out of sight is used again for others of its kind only, so that what is in it does not have to be built again.
- `.scroll_indicator(color: Rgba)`: Shows a scroll indicator while the content scrolls.
- `.scroll_indicator_across(color: Rgba)`: Shows one for the other way of a `both_ways`, while its content goes that way.
- `.columns(columns: ~usize)`: Shows the rows of a list side by side, this many in a line, as the cells of a grid. A `gap` is on all sides of them, and a line is as tall as the tallest cell in it.
- `.columns_at_least(points: f32)`: Like `columns`, with as many as fit if each has at least this width, in points: more on a tablet and on a phone that is turned.
- `.overscroll(enabled: bool)`: Enables the elastic effect at the ends of the content. It is on by default on iOS.
- `.paged()`: Makes the scroll stop at multiples of the size of the element.
- `.snap_every(step: ~f32)`: Makes the scroll stop at multiples of `step`, for a shelf of cards that are narrower than it: the width of a card and the gap after it. A fast finger goes past more than one.
- `.scroll_locked(when: ~bool)`: Keeps fingers and wheels from scrolling the element while `when` is true. Their drags go to what is around it, and the app can still scroll it.
- `.content_insets(insets: ~Insets)`: Has the content rest this far inside of the edges that it scrolls to, and go on under what covers them, as a header or a tab bar. At its start the position is under zero by the first.
- `.content_insets_within(insets: ~Insets)`: Gives `content_insets` to what scrolls down in the element, however deep, if it has none of its own, as to a list that is there only at times. The element clips what is in it.
- `.stick_to_end()`: Shows the end of the content first, and follows it as the content grows, until it is scrolled away. What is at the end of the view stays there when the view changes size.
- `.keyboard_dismiss(dismiss: KeyboardDismiss)`: Sets how dragging the content puts the soft keyboard away. By default it stays.
- `.position(position: Signal<f64>)`: Binds the scroll offset, in points, to a signal, both ways. An offset past the end is the end.
- `.position_across(position: Signal<f64>)`: Binds how far the content of a `both_ways` is the other way: sideways, or down if it is `horizontal`.
- `.near_start(within: f32, is_near: Signal<bool>)`: Tells a signal whether the start of the content is in sight, or no farther than `within` points.
- `.near_end(within: f32, is_near: Signal<bool>)`: Tells a signal whether the end of the content is in sight, or no farther than `within` points.
- `.pull(distance: Signal<f32>)`: Tells a signal how far a finger holds the content past its start, in points: less and less for each one that the finger goes, and 0 once it lets go.
- `.clip()`: Hides what the children have outside of the box of the element, also from touches: past its border and the corners that it rounds. Elements that scroll always do it.
- `.each<T: PartialEq, K: Hash>(items: ~Vec<T>, key: impl Fn(&T) -> K, child: impl Fn(Signal<T>) -> Element)`: Adds one child for each item, in their order. The key is what an item has for itself, such as its `id`. The child gets a signal of its item, and stays as long as the key does.
- `.each_value<T: Hash>(values: impl Fn() -> Vec<T>, child: impl Fn(T) -> Element)`: Adds one child for each value, in their order. A value is its own key, as a name or an `id` is: another value is another child.
- `.reorderable(on_move: impl Fn(usize, usize))`: Lets the rows of a `list_of`, or of a list with `keys`, be held and put in another order. As one passes another, `on_move` moves its item: `move |from, to| boats.move_item(from, to)`.
- `.reorderable_on<L: Clone + PartialEq>(board: Board<L>, list: L)`: Lets the rows of a list be held and put in another place of it, or into another list of the board. `list` is what the board calls this one: a number, a case of an enum or an id.
- `.drop_zone<L: Clone + PartialEq>(board: Board<L>, zone: L)`: Takes the rows that are let go over the element, as a list of the board with none of its own: a trash can, or a list that is closed. `on_move` hears of it only then, with an index of 0.
- `.reorder_handle()`: Makes an element inside of a row of a `reorderable` list take the row when it is dragged, without a hold.
- `struct Board`: Lists whose rows are held and dragged from one to another, as the cards of a kanban. Each is made `reorderable_on` the board, and they can be anywhere on the screen. `Copy`
- `Board::new(on_move: impl Fn(Slot<L>, Slot<L>))`: `on_move` takes an item out of one place and puts it into the other, while the finger still has it. It is called for each row that is passed, in a list and from one to another.
- `.held_over() -> Option<L>`: Returns the list or the zone that a row is held over, as to light it up, or `None` while no finger has one. Reactive.
- `struct Slot { list: L, index: usize }`: A place on a `Board`: one of its lists, and an index in that. `Copy + Eq`
- `struct Anchor { row: usize, at: f32 }`: A row that a list keeps in place, and where in the view it is: at the start for 0, at the end for 1. `Copy + Default + PartialEq`
- `enum KeyboardDismiss { Never, OnDrag, Interactive }`: What dragging the content of a scroll element does to the soft keyboard. `Copy + Default + Eq`
- `scroll_to(position: Signal<f64>, to: f64)`: Scrolls the element bound to `position` to an offset, fast at first and slower as it gets there, where `position.set` is there at once. Past the end is the end: `scroll_to(position, f64::MAX)`.
- `scroll_to_top()`: Scrolls the largest of what scrolls down in sight to its start, as a tap on the status bar of an iPhone and a second one on a tab of `tab_view` do.
- `fling(position: Signal<f64>, speed: f32)`: Scrolls the element bound to `position` by inertia, starting at `speed` points per second.

## fields: Texts to write in, and the keyboard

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

- `text_input(value: Signal<String>) -> Element`: A one-line text field that edits `value`. It takes the style properties of `text`.
- `text_area(value: Signal<String>) -> Element`: A multiline text field that edits `value` and grows with it, up to `max_lines`.
- `.min_lines(lines: u32)`: Sets the least number of lines a `text_area` is tall.
- `.placeholder(text: impl Into<String>)`: Sets the text shown while the field is empty.
- `.placeholder_color(color: ~Rgba)`: Sets the color of the placeholder. If not set, it is the one of the text, fainter.
- `.on_submit(handler: impl FnMut(&str))`: Called with the text of the field on Enter, or on Command+Enter in a `text_area`. Without it, Enter goes on to the next field, and ends the last one.
- `.on_blur(handler: impl FnMut(&str))`: Called with the text of the field when it loses the focus, also if it goes away.
- `.focused(focused: Signal<bool>)`: Binds the focus of the field to a signal, both ways.
- `.selection(selection: Signal<Selection>)`: Binds what is selected in the field to a signal, both ways. A place that the text does not have becomes the nearest one.
- `.selection_color(color: ~Rgba)`: Sets the color behind what is selected in a field, or in a text that is `selectable`. If not set, it is the `tint` at a quarter of its opacity.
- `.autofill(autofill: Autofill)`: Says what the field is for, so that the phone offers what it knows, and saves a password. If not set, a `secure` field takes a password, two of them a new one, and the field before them the user name.
- `.keyboard(keyboard: Keyboard)`: Sets the kind of soft keyboard shown for the field. If not set, it is the one for what the field is for.
- `.capitalize(capitalize: Capitalize)`: Sets which letters the soft keyboard starts in capitals. If not set, they are those of sentences in a field of plain text, and none in the others.
- `.return_key(key: ReturnKey)`: Sets what the return key of the soft keyboard says. If not set, it says that it goes on to the next field or ends the last one, which it does unless there is an `on_submit`.
- `.autocorrect(autocorrect: bool)`: Sets whether the system corrects what is typed. If not set, it does in a field of plain text, and not in the others. What is typed in a `secure` field is never corrected.
- `.secure()`: Hides the characters of a `text_input`, which can no longer be copied or read aloud.
- `.revealed(revealed: ~bool)`: Shows the characters of a `secure` field while `revealed` is true, on the screen and to a screen reader. The caret stays where it is, and the keyboard still takes it for a password.
- `.read_only()`: Makes the field read-only: its text can still be selected and copied.
- `.selectable()`: Allows a `text` or a `rich` to be selected and copied.
- `enum Autofill { Off, Username, Password, NewPassword, OneTimeCode, Email, Phone, Name, GivenName, FamilyName, StreetAddress, City, Region, PostalCode, Country }`: What a field is for, by which a phone offers what it knows of its user: a password that it keeps, the code of a message, their name or their address. `Copy + Default + Eq`
- `enum Keyboard { Text, Number, Decimal, SignedNumber, Phone, Email, Url }`: The kind of text a field takes, which sets its soft keyboard. `Copy + Default + Eq`
- `enum Capitalize { Never, Words, Sentences, Characters }`: The letters that a soft keyboard starts in capitals. `Copy + Default + Eq`
- `enum ReturnKey { Return, Next, Done, Go, Search, Send }`: What the return key of a soft keyboard says that it does. `Copy + Default + Eq`
- `struct Selection { anchor: usize, caret: usize, composing: Option<Range<usize>> }`: What is selected in a field, from `anchor` to `caret`, in bytes of its text. `Clone + Default + Eq`
- `.range() -> Range<usize>`: Returns what is selected from its start to its end.
- `show_keyboard()`: Shows the soft keyboard again for the field that has the focus.
- `hide_keyboard()`: Hides the soft keyboard, and the field keeps the focus. A touch in it brings the keyboard back.

## values: Signals, and what follows them

Make signals while an element is described: they end with it. A handler, as that of a tap, has no
scope: an `effect` made there never ends, and `context` finds nothing, so ask for the context
before. A function that describes an element runs once. What changes on the screen is read in a
closure or a `memo`. `saved` comes back when the system ended the app out of sight. What has to stay
is `persisted`, of `system`. A field or a switch for a part of something, such as the title of a
book, gets a `binding`:

```rust
let title = binding(move || book.get().title, move |title| book.update(|book| book.title = title));
```

- `signal<T>(value: T) -> Signal<T>`
- `struct Signal`: An observable value; copying the handle does not copy the value. `Copy + Eq + Hash`
- `.toggle()`: Turns `true` into `false` and back, in a signal of a `bool`.
- `.push(item: T)`: Adds an item at the end, in a signal of a `Vec`.
- `.retain(stays: impl FnMut(&T) -> bool)`: Keeps only the items for which `stays` returns true, in a signal of a `Vec`.
- `.move_item(from: usize, to: usize)`: Puts an item at another index, in a signal of a `Vec`, as a `reorderable` list asks for.
- `.get() -> T where T: Clone`
- `.get_untracked() -> T where T: Clone`
- `.with<R>(f: impl FnOnce(&T) -> R) -> R`
- `.with_untracked<R>(f: impl FnOnce(&T) -> R) -> R`
- `.set(value: T) where T: PartialEq`: Notifies observers only if the value changed. Like the other changes, it does nothing after what made the signal is gone, such as a screen that was closed.
- `.update(f: impl FnOnce(&mut T))`: Changes the value in place and always notifies observers.
- `.maybe_update(f: impl FnOnce(&mut T) -> bool)`: Changes the value in place, and notifies observers if `f` returns true.
- `.is_alive() -> bool`: Returns whether what made the signal is still there. If not, it cannot be read.
- `.set_untracked(value: T)`: Changes the value without notifying observers.
- `binding<T: Clone + PartialEq>(read: impl Fn() -> T, write: impl Fn(T)) -> Signal<T>`: A signal that follows what `read` returns, and hands what it is set to over to `write`: for a field or a switch that changes a part of something, as the title of one book of a list.
- `memo<T: PartialEq>(f: impl FnMut() -> T) -> Memo<T>`
- `struct Memo`: A derived value, recomputed only when one of its dependencies changes. `Copy`
- `.get() -> T where T: Clone`
- `.get_untracked() -> T where T: Clone`
- `.with<R>(f: impl FnOnce(&T) -> R) -> R`
- `.with_untracked<R>(f: impl FnOnce(&T) -> R) -> R`
- `effect(f: impl FnMut()) -> Effect`: Runs `f` now, and again when a signal that it read changes, until what it was made in ends: an element, a scope or another effect. One that is made in a handler, as of a tap, never ends.
- `saved<T: Serialize + DeserializeOwned>(key: &str, initial: T) -> Signal<T>`: A signal whose value is restored if the system ends the app while it is in the background, and when the app is reloaded in development. If its type changed, it starts as `initial` again.
- `batch<R>(f: impl FnOnce() -> R) -> R`: Groups several writes; effects run once, at the end.
- `untrack<R>(f: impl FnOnce() -> R) -> R`: Reads signals without creating a dependency.
- `unowned<R>(f: impl FnOnce() -> R) -> R`: Runs `f` outside the current scope; what it creates lives until it is disposed.
- `provide<T>(value: T)`: Makes `value` available through `context` to this scope and the ones inside it.
- `context<T>() -> Option<Rc<T>>`: Returns the value of this type provided by the nearest enclosing scope. A handler, as of a tap, has none around it: ask for the value before, as the element is described.
- `on_cleanup(f: impl FnOnce())`: Runs `f` when the current effect or scope runs again or is disposed. A phone may end an app and call nothing, so save what has to stay when it changes.
- `scope<R>(f: impl FnOnce() -> R) -> (Scope, R)`: Runs `f` in a scope of its own, inside the current one, and returns it with what `f` returned.
- `struct Scope`: Owns everything created inside it; disposing it disposes signals, memos and effects. `Copy`
- `.run<R>(f: impl FnOnce() -> R) -> R`
- `.dispose()`

## screens: Going from screen to screen, and back

The screens are the values of an enum, and a function returns the element of each: a `page`, of
`components`, has the bar with a button to go back. What two screens share, such as what one chooses
for the other, is a signal made above the `stack`, which both get. `Stack::saved` needs `Serialize`
and `Deserialize` on the enum: the open screens come back after the system ended the app.
`aratu docs trip` has a screen that asks another one for something. `screens.current()` is the one on
top: a message that comes in for the chat that is open is read already.

- `stack<T: Clone>(stack: Stack<T>, screen: impl Fn(T) -> Element) -> Element`: Shows the screens of a `Stack`. Each stays mounted while it is open, and one without a `background` has the color behind the app, which `Config` has.
- `struct Stack`: The open screens of a navigation stack. `T` identifies a screen, usually an enum. `Copy`
- `Stack::new(root: T)`
- `Stack::with_screens(root: T, others: impl IntoIterator<Item = T>)`: Creates a stack that starts with other screens over the first one.
- `Stack::saved(key: &str, root: T) where T: Serialize + DeserializeOwned`: Creates a stack whose open screens are restored like the value of a `saved` signal.
- `.swipe_back(enabled: bool)`: Enables going back by dragging the screen to the right. It is on by default on iOS.
- `.back_preview(enabled: bool)`: Moves the screen along with the system's back gesture, before it ends. It is on by default.
- `.back_look(look: impl Fn(BackGesture) -> Option<BackLook>)`: Sets how screens that are not mounted yet look along the system's back gesture, in place of the transition. With `None` they stay still until it ends.
- `.transition(transition: StackTransition)`: Sets how screens change, for those that are not mounted yet. They slide by default.
- `.depth() -> usize`: Returns the number of open screens. Reactive.
- `.current() -> T where T: Clone`: Returns the current screen, the one on top. Reactive.
- `.push(screen: T)`: Opens a screen on top of the current one, with an animation.
- `.pop() -> bool`: Closes the current screen, with an animation. Returns `false` when it is the first one.
- `.pop_to_root() -> bool`: Goes back to the first screen, with a single animation.
- `.set(screens: impl IntoIterator<Item = T>) where T: PartialEq`: Opens these screens in place of those that are open, of which it keeps the ones that it finds again. Another one at the end comes in, or back if it was open, with one animation.
- `struct StackTransition`: How a screen of a `Stack` takes the place of another. `Copy + Default + PartialEq`
- `StackTransition::new(ahead: Transition, covered: Transition)`: `ahead` is the look of a screen before it opens and after it closes, and `covered` its look under another. Only what they do to opacity, scale and place counts.
- `StackTransition::slide()`: Slides a screen over the one below, which moves aside and darkens. This is the default.
- `StackTransition::fade()`: Fades a screen in over the one below.
- `.shade(opacity: f32)`: Darkens the screen below by up to `opacity`, from 0 to 1.
- `.spring(model: Spring)`: Sets the spring that moves the screens.
- `.enter(seconds: f32, curve: Curve)`: Sets the time and the curve of the screen that comes, in place of the spring. The one that goes has the same unless `exit` sets its own.
- `.exit(seconds: f32, curve: Curve)`: Sets the time and the curve of the screen that goes, in place of the spring. The one that comes has the same unless `enter` sets its own.
- `.enters_in_front()`: Draws the screen that comes over the one that goes also on the way back, where it can be touched at once.
- `on_back(open: ~bool, go: impl Fn())`: Calls `go` on back while this scope is mounted and visible and `open` is true. The last handler registered has priority.
- `go_back() -> bool`: Goes back as the gesture and the button of the system do: by the last `on_back` that is open, or to the screen below in a `stack`. Returns `false` if there is nowhere to go.
- `has_way_back() -> Memo<bool>`: Returns whether what is being described is on a screen that a `stack` has over another one, for a bar that has a button to go back then.
- `tabs(selected: Signal<usize>, count: usize, screen: impl Fn(usize) -> Element) -> Element`: Shows one of `count` screens. Each is mounted when it is first selected, and stays mounted to keep its state. Going back from another screen selects the first one.
- `struct BackLook { leaving: ScreenLook, below: ScreenLook, shade: f32, backdrop: f32 }`: The looks of the screen that a back gesture leaves and of the one below. `shade` is the opacity of black over that one, and `backdrop` of black behind it. `Copy + Default + PartialEq`
- `struct BackGesture { progress: f32, completion: f32, edge: BackEdge, by: f32, size: [f32; 2] }`: The system's back gesture over a `Stack`. `progress` goes from 0 to 1 with the finger, `by` is how far down that went, and `completion` goes from 0 to 1 once it lets go. In points. `Copy + PartialEq`
- `struct ScreenLook { scale: f32, offset: [f32; 2], opacity: f32, radius: f32 }`: How a screen is scaled about its center, moved, faded and cut along round corners. By default it is as at rest. `Copy + Default + PartialEq`
- `enum BackEdge { Left, Right }`: The side of the screen from which the system's back gesture came. `Copy + Eq`
- `enum BackPreview { Began(Option<BackEdge>), Moved { progress: f32, by: f32 }, Cancelled }`: The system's back gesture before it ends: its progress, from 0 to 1, and how far down the finger went, in points. One that a button began has no edge. `Copy + PartialEq`

## animation: Movement, and how things enter and leave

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

- `.offset(by: ~[f32; 2])`: Moves the element by points, without affecting layout.
- `.opacity(opacity: ~f32)`: Sets the opacity of the element and its children, from 0 to 1.
- `.scale(by: ~f32)`: Scales the element and its children about its center, without affecting layout.
- `.scale_axes(by: ~[f32; 2])`: Like `scale`, by one factor across and another down. A factor below zero mirrors the element.
- `.rotation(radians: ~f32)`: Rotates the element and its children clockwise about its center, without affecting layout.
- `.slide(by: ~[f32; 2])`: Moves the element by multiples of its own size, without affecting layout.
- `.animate_layout(model: Spring)`: Animates the element to its new position and size whenever layout changes them.
- `.shared_element<K: Hash>(key: impl Fn() -> K, model: Spring)`: Shows only the element in front of those with a key. It comes from the place of the one behind it, and goes back, with its transition or its screen, or else with a spring.
- `.transition(transition: Transition)`: Animates the element as it enters and leaves a `show`, an `each` or a list with keys.
- `.folding(model: Spring)`: Opens the element as it enters a list with keys, an `each` or a `show`, and closes it as it leaves. All rows of a list have it, for the others to make room and to close the gap.
- `struct Transition`: How the content of `show` or `each` enters and leaves: the state it animates from and to. `Copy + PartialEq`
- `Transition::fade()`: Fades the content in and out.
- `Transition::still()`: No visible change; for content that a box reveals as it opens.
- `.opacity(opacity: f32)`
- `.scale(by: f32)`
- `.offset(by: [f32; 2])`
- `.slide(by: [f32; 2])`: Moves the content by multiples of its own size.
- `.height_fraction(part: f32)`: Opens the content from a part of its height, from 0 to 1, and closes it to that. The ones below keep to its edge if they `animate_layout` with the same spring.
- `.spring(model: Spring)`: Sets the spring of the animation.
- `.essential()`: Has it move also for a user who asked for less motion. Without this the content fades in and out in its place, and what folds is gone at once.
- `spring(signal: Signal<f32>, to: f32, model: Spring)`: Animates a signal with a spring, starting at the speed it already has. One that is there and rests stays as it is, and one of a row that is given another item is there at once.
- `sprung(target: ~f32, model: Spring) -> Signal<f32>`: Returns a signal that is where `target` is at first, and follows it with a spring from then on. A state turns into movement this way: `.rotation(sprung(move || angle_of(state.get()), MOTION))`.
- `spring_from(signal: Signal<f32>, to: f32, speed: f32, model: Spring)`: Like `spring`, starting at `speed`, in units per second.
- `animate(signal: Signal<f32>, to: f32, pace: f32 | Duration | (f32, Curve) | Spring) -> Animation`: Takes a signal to a value in seconds, `0.3`, along a curve, `(0.3, Curve::EASE_OUT)`, or with a spring, which goes on at the speed it has. A `set` ends it there, and another one replaces it.
- `repeat(signal: Signal<f32>, to: f32, seconds: f32) -> Animation`: Animates a signal from its current value to another at a constant speed, over and over. It ends with the signal or with `stop_animation`.
- `stop_animation(signal: Signal<f32>) -> bool`: Stops the animation of a signal, which keeps its current value. Returns whether there was one.
- `struct Animation`: An animation that `animate` began. It goes on when nobody holds this, which does nothing once it is over. `Copy + Eq`
- `.from_speed(speed: f32)`: Has a spring begin at this speed, in units a second, as that of a finger that threw it. Set it right after `animate`.
- `.essential()`: Has it play also for a user who asked for less motion. Without this, what moves in under a second is there at once and a loop that moves rests; what fades, loads or tells the time still plays.
- `.then(done: impl FnOnce())`: Calls `done` once the signal is where it was going, and not if something interrupts it. Set it right after `animate`.
- `.on_end(done: impl FnOnce(End))`: Calls `done` once, after the last value is in place. Set it right after `animate`.
- `.pause()`: Holds the signal where it is until `resume`.
- `.resume()`
- `.stop()`: Ends it with the signal where it is.
- `.finish()`: Ends it with the signal where it was going.
- `.is_running() -> bool`: Returns whether it is not over yet, also while it is paused.
- `enum End { Finished, Interrupted }`: How an animation ended: where it was going, or before that. Another one of the same signal interrupts it, and so do `stop` and a `set` of the app. `Copy + Eq`
- `enum Pace { Spring(Spring), Eased { seconds: f32 }, Timed { seconds: f32, curve: Curve } }`: A spring, a time in which it slows down to the end, or a time and the curve along which it passes. `Copy + PartialEq`
- `struct Spring`: A spring, given by its frequency and its damping ratio, which are 3 Hz and 0.8 by default. Below a ratio of 1 it overshoots. `Copy + Default + PartialEq`
- `Spring::new(frequency_hz: f32, damping_ratio: f32)`: Creates a spring from its frequency in hertz and its damping ratio, both positive and finite.
- `struct Curve`: How much of a change is done as its time goes by: a cubic Bézier curve, as in CSS and in `CAMediaTimingFunction`. `Copy + PartialEq`
- `Curve::{LINEAR, EASE_IN, EASE_OUT, EASE_IN_OUT}`
- `Curve::new(x1: f32, y1: f32, x2: f32, y2: f32)`: Creates a curve from its two control points. `x1` and `x2` are between 0 and 1.
- `.at(part: f32) -> f32`: Returns how much is done after a part of the time. Both go from 0 to 1.

## async: Futures, other threads and time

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

- `spawn(future: impl Future<Output = ()>) -> Task`: Runs a future on the UI thread. One that is spawned while an element is described, or in an `effect`, ends with that. One that a tap or another handler spawns goes on until it is done.
- `struct Task`: A handle to a spawned future. Dropping it does not cancel the future. `Copy + Eq`
- `.cancel() -> bool`: Cancels the future. Returns `false` when it had already finished.
- `resumable<F: Future<Output = ()>>(name: &str, task: impl Fn() -> F) -> Resumable`: Describes a task that outlives the process of the app: Android may end it while the user takes a photo for it. The task begins again as it is described, and has what the user chose. `name` is its own.
- `struct Resumable`: A task that `start` begins, and that begins again if the system ended the app before it was done. `Copy`
- `.start()`: Begins the task, unless it runs. It ends with the element that it was described in.
- `.is_running() -> bool`: Returns whether the task runs. Reactive.
- `async step<T: Serialize + DeserializeOwned, F: Future<Output = T>>(work: impl FnOnce() -> F) -> T`: Does a part of a `resumable` task, and keeps what comes of it until the task is done, so that a task that begins again has it at once. A task has the same steps in the same order each time.
- `sleep(delay: Duration) -> Sleep`: Completes after a delay.
- `struct Sleep`: The future of a `sleep` call.
- `async settled()`: Waits until the app has been active for 2 seconds, nothing moves or is on its way, and nobody writes. It is for what can wait, as numbers of use. After 10 seconds it only waits for who writes to pause for 2.
- `background<T: Send>(work: impl FnOnce() -> T + Send) -> Background<T>`: Runs `work` on a thread pool. The returned future resolves to its result.
- `struct Background`: The future of a `background` call. Dropping it cancels the work if it has not started.
- `work_guard() -> WorkGuard`: Creates a guard for work that does not go through `background`, which has its own.
- `struct WorkGuard`: Work in progress on a thread of its own. `Headless::settle` waits until the guard is dropped. `Clone`
- `listen<T>(handler: impl FnMut(T)) -> Sender<T>`: Calls `handler` on the UI thread with every value sent from any thread, in order, until its scope ends.
- `struct Sender`: Sends values to the function given to `listen`, from any thread. Once that has ended with its scope, what is sent is dropped. `Clone`
- `.send(value: T)`
- `.is_heard() -> bool`: Returns whether the function given to `listen` is still there.
- `reply<T>() -> (ReplySender<T>, Reply<T>)`: Creates a future and the handle that completes it.
- `struct Reply`: A future completed by its `ReplySender`. It resolves to `None` if the `ReplySender` is dropped first.
- `struct ReplySender`: Completes a `Reply`, from any thread.
- `.send(value: T)`
- `.is_awaited() -> bool`: Returns whether the `Reply` still exists.
- `struct FirstAnswer`: The first answer of a thread of its own, as that of a database, for which the UI thread waits a moment. So it is there in the first frame, and no page says that there is nothing before that is known.
- `FirstAnswer::new() -> Arc<Self>`: Makes one for the UI thread, which waits, and for the thread that answers, which gets a clone of the `Arc`.
- `.offer(answer: T) -> Result<(), T>`: Gives the answer. It comes back if nobody waits for it any more, to be sent by the `Sender` of a `listen`.
- `.wait(later: impl FnOnce(T)) -> Option<T>`: Returns the answer if it comes within a frame, or within 100 ms while the app opens. `later` sends it as if `offer` had given it back: a session that is played again needs that for an answer which was late.
- `after(delay: Duration, run: impl FnOnce()) -> Timer`: Calls `run` after a delay, unless its scope ends first.
- `struct Timer`: A handle to a scheduled call. Dropping it does not cancel the call. `Copy + Eq`
- `.cancel() -> bool`: Cancels the call. Returns `false` when it had already run.
- `now() -> Instant`: Returns the time of the app, to measure how long something takes. In a test it goes on with `Headless::advance`. Other threads have the time of the system.

## languages: The words of an app in several languages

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

- `words!`: Makes a function of each word that the app says, which returns it in the language of its user. A word that is missing in one of the languages in `Cargo.toml` does not compile, nor one without its values.
- `languages!`: The languages in the `Cargo.toml` of the app, for its `Config`: `languages: aratu::languages!()`.
- `.left_to_right()`: Keeps the element and all that is in it as they are written, in an app that is mirrored: a player, a map with pins on it, or code. A `canvas` and an `image` are so by themselves.
- `.right_to_left()`: Mirrors the element and all that is in it, as an app in Arabic or Hebrew is by itself.
- `is_right_to_left() -> bool`: Returns whether the app runs from right to left, because its language does. Reactive.

## dates: Days, times, numbers and money as the user writes them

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

- `struct Date`: A day of the Gregorian calendar. Later days are greater. It is kept, written and read as `2026-03-09`. `Copy + Ord + Hash + Display + FromStr + Serialize`
- `Date::new(year: i32, month: u8, day: u8) -> Option<Self>`: Returns `None` if there is no such day. Months and days start at 1.
- `Date::today()`: Returns the day on the clock of the user. Reactive: what reads it follows when another day begins, at midnight, while nobody used the app, or as the clock or the time zone of the phone is set.
- `.year() -> i32`
- `.month() -> u8`: Returns the month, from 1 to 12.
- `.day() -> u8`: Returns the day of the month, from 1.
- `.days_since_epoch() -> i32`: Returns the days since 1970-01-01.
- `Date::from_days_since_epoch(days: i32)`
- `.weekday() -> u8`: Returns the day of the week, from 0 for Monday.
- `.add_days(days: i32)`
- `.add_months(months: i32)`: Returns the same day of another month, or the last one of a month that is shorter.
- `.start_of_month()`: Returns the first day of its month, as for a sum of each month.
- `.start_of_week()`: Returns the first day of its week, which is the one with which the calendar of the user begins.
- `.written(parts: &str) -> String`: Writes some parts of the day as the language of the user does: `EEEE d MMMM` is "Thursday, January 15" or "quinta-feira, 15 de janeiro". `MMM` is a short month, `M` a number, and `y` the year.
- `.written_from_today(parts: &str) -> String`: Returns "Today", "Yesterday" or "Tomorrow" in the language of the user, and else what `written` does. Reactive: what reads it follows at midnight.
- `struct Time`: A time of the day, from 00:00 to 23:59. It is kept, written and read as `07:30`. `Copy + Default + Ord + Hash + Display + FromStr + Serialize`
- `Time::new(hour: u8, minute: u8) -> Option<Self>`: Returns `None` past 23:59.
- `Time::now()`: Returns the time on the clock of the user.
- `.hour() -> u8`
- `.minute() -> u8`
- `.written() -> String`: Writes the time as the clock of the user shows it: "07:30" or "7:30 AM".
- `struct Moment`: A moment, as servers tell it: it is read from `2026-03-09T18:04:00Z`, and kept and sent as such a text. Later ones are greater, and `later - earlier` is a `Duration`, as of an `Instant`. `Copy + Ord + Hash + Display + FromStr + Serialize`
- `Moment::now()`: Returns the moment that it is now. In a test it goes on with `advance`, and `background` has the one in which it was begun.
- `Moment::at(day: Date, time: Time)`: Returns when the clock of the user shows this time on this day, to send it to a server.
- `.date() -> Date`: Returns the day on the calendar of the user. Reactive, as `time` is: a phone may go on a journey.
- `.time() -> Time`: Returns the time on the clock of the user.
- `.elapsed() -> Duration`: Returns how long ago it was, which is nothing for one that is to come.
- `Moment::from_unix_seconds(seconds: i64)`: For a server that counts the seconds since 1970.
- `Moment::from_unix_millis(millis: i64)`: For a server that counts milliseconds, as JavaScript does.
- `.unix_seconds() -> i64`
- `.unix_millis() -> i64`
- `.written(parts: &str) -> String`: Writes the day and the time where the user is, in the order of the language, as `d MMM H:mm`. The hours are those of the clock of the user, "7:30 PM" or "19:30". Reactive, as `date`.
- `.written_briefly() -> String`: Writes when something came, as a list of messages does: the time today, "Yesterday", the weekday within a week, and else the day. Reactive: what reads it follows at midnight.
- `.written_from_now() -> String`: Writes how far it is from now: "3 minutes ago", "Yesterday", "2 weeks ago" or "In 1 hour". Reactive: what reads it goes on as time passes.
- `number(value: impl Into<Amount>, decimals: u8) -> String`: Writes a number with so many decimals as the user does: "1,234.5", "1.234,5" or "١٬٢٣٤٫٥".
- `percent(part: impl Into<Amount>) -> String`: Writes a part of one as a percentage, with no decimals: 0.25 is "25%" or "25 %".
- `money(amount: impl Into<Amount>, currency: &str) -> String`: Writes an amount of money by the three letters of its currency, with as many decimals as that has: "€9.90" or "9,90 €", and "¥1,200". It changes nothing into another currency.
- `local_time() -> LocalTime`: Returns the date and the time on the clock of the user. A headless app opens on 2026-01-15 at 10:00, and `Headless::set_local_time` changes that.
- `struct LocalTime { year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8 }`: The date and the time on the clock of the user. `Copy + Eq`
- `time_zone() -> String`: Returns the name of the time zone of the user, as `America/Sao_Paulo`, for a server or for a crate that has all zones. What reads it follows the phone to another one.
- `locale() -> Locale`: Returns how dates and times are written for the user, in the language of the app if it told which it has. In a test it is English, until `Headless::set_locale` says another.
- `struct Locale { tag: String, months: [String; 12], weekdays: [String; 7], first_weekday: u8, uses_24_hours: bool }`: How dates and times are written in the language and region of the user, or in those of a tag, as `Locale::from("pt-BR")`. On Linux and Windows they are in English. `Clone + Default + Eq`

## net: Servers and sockets: `fetch`, and the rest in `aratu::net`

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

- `fetch(request: impl Into<Request>) -> Fetch`: Sends an HTTP request when awaited; dropping the future cancels it. On Android the app needs the `INTERNET` permission.
- `is_online() -> bool`: Returns whether there is a network. Reactive. The system is wrong at times, so this is for what a screen says: send a request all the same, or have it wait with `Fetch::wait_for_network`.
- `struct Fetch`: The future of a `fetch` call.
- `.wait_for_network()`: Waits while there is no network, instead of failing with `Error::Unreachable`, and sends the request once it is back. One that is a `POST` or a `PATCH` does not reach a server twice.
- `.upload_progress(sent: Signal<f32>)`: Tells `sent` how much of a photo or another file was sent, from 0 to 1, as a `progress_bar` takes it. It is 1 some time before the server has answered.
- `async .save_to(file: impl Into<PathBuf>) -> Result<Response>`: Writes the body of a successful response to a file, which appears once it is complete. The response comes without it.
- `async .stream() -> Result<ResponseStream>`: Returns the response as soon as it begins, to read its body as it arrives.
- `enum Message { Text(String), Binary(Vec<u8>) }`: A message of a WebSocket. `Clone + Eq`
- `Message::json(value: &impl Serialize) -> Result<Self>`: Creates a text message with a value as JSON.
- `.parse<T: DeserializeOwned>() -> Result<T>`: Reads the message as JSON.
- `encoded(text: impl AsRef<str>) -> String`: Returns a text as it may be in one part of an address, as in `format!("https://tide.example/harbors/{}", encoded(name))`.
- `enum Content { Bytes(Arc<Vec<u8>>), File(PathBuf) }`: What a request takes for a file: its bytes, or its path. A file is read as it is sent, so one of any length takes no memory. `Clone + Eq`
- `enum Error { InvalidUrl(String), Unreachable, TimedOut, Untrusted, Status(u16), Json(String), Other(String), Unsupported }`: Why no response arrived. An HTTP error status is a response, and an error where `Response::ok` is asked for. `Clone + Eq + Serialize`
- `enum Method { Get, Head, Post, Put, Patch, Delete, Options }`: `Copy + Default + Eq + Serialize`
- `.name() -> &'static str`
- `struct Request { method: Method, url: String, headers: Vec<(String, String)>, body: Vec<u8>, timeout: Duration }`: An HTTP request. Cookies are neither stored nor sent unless set as a header. `Clone + Eq`
- `Request::new(method: Method, url: impl Into<String>)`
- `Request::get(url: impl Into<String>)`
- `Request::post(url: impl Into<String>, body: impl Into<Content>)`: A request that sends a text, bytes or, by its path, a file.
- `.header(name: impl Into<String>, value: impl Into<String>)`
- `.body(body: impl Into<Content>)`: Sends a text, bytes or, by its path, a file, in place of what there was to send.
- `.sent_headers() -> impl Iterator<Item = (&str, &str)>`: Returns the headers to send. As in browsers, a range is requested without compression.
- `.json(value: &impl Serialize) -> Result<Self>`: Sends a value as JSON, with its `Content-Type`.
- `.query(parameters: [(name, value)])`: Adds parameters to the address: `query([("q", typed)])` asks for what was typed, whatever is in it.
- `.form(fields: [(name, value)])`: Sends names and values as a form of the web without files does, with its `Content-Type`.
- `.part(name: &str, text: impl AsRef<str>)`: Adds a text to a form with files, `multipart/form-data`.
- `.file(name: &str, file_name: &str, content: impl Into<Content>)`: Adds a file to a form, by its path as `pick_photos` gives it or as bytes: `file("photo", "boat.jpg", path)`. It is read as it is sent, and `file_name` says what kind it is.
- `.timeout(timeout: Duration)`: Fails the request when no data arrives for this long.
- `struct Response { status: u16, url: String, headers: Headers, body: Vec<u8> }`: An HTTP response, after redirects, with the body decompressed. `Clone + Default + Eq + Serialize`
- `.is_ok() -> bool`: Returns whether the status is in the 200 range.
- `.ok() -> Result<Self>`: Returns the response if its status is in the 200 range, and `Error::Status` if it is not, as in `fetch(address).await?.ok()?.json()`.
- `.header(name: &str) -> Option<&str>`: Returns the value of a header; the name is case-insensitive.
- `.text() -> Result<String, FromUtf8Error>`: Decodes the body as UTF-8.
- `.json<T: DeserializeOwned>() -> Result<T>`: Reads the body as JSON.
- `delay_answers(delay: Duration)`: Brings each answer of the server of a test `delay` later, whichever function gives it, for tests of what an app shows while it waits. It counts for what is asked from then on.
- `reach_servers()`: Lets the headless apps of this thread reach real servers, for tests. `Headless::settle` waits for what they answer.
- `respond_after(delay: Duration, responder: impl Fn(&Request) -> Result<Response>)`: Answers each request as `respond_with` does, but `delay` after it was sent, for tests of what an app shows while it waits. One whose `timeout` is over by then fails with `Error::TimedOut`.
- `respond_once(responder: impl FnOnce(&Request) -> Result<Response>)`: Answers only the next request with `responder`, for tests, such as one that fails before the others work. Each call adds one more, and after them `respond_with` or `respond_after` answers again.
- `respond_with(responder: impl Fn(&Request) -> Result<Response>)`: Answers the requests of this thread with `responder`, for tests, once time passes: `advance` or `settle` bring the answer. Without it, every server is unreachable for a headless app.
- `struct ResponseStream { status: u16, url: String, headers: Headers }`: A response whose body is read as it arrives. Dropping it cancels the request.
- `.is_ok() -> bool`: Returns whether the status is in the 200 range.
- `async .chunk() -> Result<Option<Vec<u8>>>`: Returns the bytes that arrived since the last call, waiting for some, or `None` at the end of the body. The request pauses while 1 MB of them is unread.
- `async .line() -> Result<Option<String>>`: Returns the next line of the body without its line break, or `None` at the end.
- `accept_sockets_with(accept: impl Fn(&Request, WebSocket) -> Result<()>)`: Gives the server's end of every WebSocket of this thread to `accept`, for tests. What it spawns outlives the element that connects. Without it, every server is unreachable for a headless app.
- `struct WebSocket`: An open WebSocket. Its clones are the same socket, which closes when the last one is dropped. `Clone`
- `async WebSocket::connect(request: impl Into<Request>) -> Result<Self>`: Connects to a `ws` or `wss` URL, with the headers and the timeout of the request. On Android the app needs the `INTERNET` permission.
- `.send(message: impl Into<Message>)`: Sends a message, after the ones before it. One sent after the end is lost.
- `async .receive() -> Result<Option<Message>>`: Returns the next message, waiting for it, or `None` once either side closed the socket.
- `.close()`: Closes the socket. What was already received can still be read.

## device: Its settings, its edges and the life of the app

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

- `app_state() -> AppState`: Returns whether the app is active, inactive or hidden. It opens as inactive, until the system makes it active. Reactive.
- `enum AppState { Active, Inactive, Hidden }`: Whether the app is active, visible without the focus, or hidden. `Copy + Default + Eq`
- `on_resume(go: impl FnMut())`: Calls `go` each time the app comes back after it was out of sight, as to ask a server again. Not as it opens, and not if something of the system was only over it.
- `appearance() -> Appearance`: Returns whether the system is in light or dark mode. Reactive.
- `enum Appearance { Light, Dark }`: `Copy + Default + Eq`
- `set_appearance(choice: Option<Appearance>)`: Makes the app light or dark, whatever the system is, along with what the system shows in it: its bars, menus and dialogs. `None` follows the system, as an app does at first.
- `safe_area() -> Insets`: Returns the space covered by the system's bars, the notch and the keyboard on each side. Reactive.
- `system_bars() -> Insets`: Returns the space covered on each side of the window without the keyboard, for a bar that stays under it. Reactive.
- `hide_system_bars(when: ~bool)`: Hides the status bar and the bar of gestures while `when` is true, for a photo or a drawing, until the screen that calls it closes. `safe_area` stays as it is with them, so nothing moves.
- `window_safe_area() -> Insets`: Returns the space covered on each side of the window, whatever containers cover. Reactive.
- `provide_safe_area(insets: impl Fn() -> Insets)`: Changes what `safe_area` returns in this scope, for a container that covers some of it itself.
- `window_size() -> [f32; 2]`: Returns the width and the height of the window, in points. Reactive.
- `display_scale() -> f32`: Returns how many pixels a point has in the display that the window is in. Reactive.
- `text_scale() -> f32`: Returns the text scale the user chose in the system. Texts already follow it. Reactive.
- `prefers_reduced_motion() -> bool`: Returns whether the user asked for less motion. What Aratu moves follows it already: it is for what a `canvas` draws over and over. Reactive.
- `prefers_bold_text() -> bool`: Returns whether the user asked for bold letters. Texts already are heavier. Reactive.
- `prefers_more_contrast() -> bool`: Returns whether the user asked for more contrast, for the colors that are not from the theme of the components. Reactive.
- `prefers_reduced_transparency() -> bool`: Returns whether the user asked for nothing to shine through. A `material` is a color already. Reactive.
- `struct Preferences { reduced_motion: bool, added_weight: i16, more_contrast: bool, reduced_transparency: bool }`: What the user asked of all apps, in the settings of the system. `added_weight` is how much heavier letters are than an app wrote them, in the units of a font's weight. `Copy + Default + Eq`
- `Preferences::{NONE, BOLD_TEXT}`

## links: Addresses that open the app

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

- `on_link(handler: impl FnMut(&str))`: Called with each link the app is opened with, including the one that started it. The last handler mounted has priority.

## accessibility: What a screen reader says, which is also how tests find things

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

- `.accessibility_label(label: ~text)`: Sets the name read by assistive technologies, instead of what is inside the element.
- `.accessibility_role(role: Role)`: Sets the role reported to assistive technologies.
- `.accessibility_checked(checked: ~bool)`: Reports the element as a switch that is on while `checked` is true.
- `.accessibility_disabled(off: ~bool)`: Reports the element and all that is inside as disabled while `off` is true, so that none of it can be activated. `disabled` does this, and also takes no fingers and fades the element.
- `.accessibility_selected(picked: ~bool)`: Reports the element as selected while `picked` is true, as a tab.
- `.accessibility_value(value: ~text)`: Sets the value read by assistive technologies, such as that of a slider.
- `.on_accessibility_step(step: impl FnMut(bool))`: Called when an assistive technology increases (`true`) or decreases the value of the element.
- `.accessibility_action(name: ~text, action: impl FnMut())`: Adds an action that assistive technologies offer by its name, such as one that takes a swipe. What is inside of the element offers it, unless it has actions of its own.
- `.accessibility_modal()`: Hides everything but this element from assistive technologies, for the content of an `overlay` that has to be closed first.
- `.accessibility_hidden()`: Hides the element and its children from assistive technologies.
- `enum Role { Text, Header, Button, Link, Tab, Image, TextField, Scroll, NativeView(u32) }`: The role of an accessibility element. A native view exposes its own elements. `Copy + Eq`
- `.takes_taps() -> bool`: Returns whether it is there to be tapped, as a button, a link and a tab are.
- `announce(text: impl Into<String>)`: Has a screen reader say what a person who looks at the screen would notice, such as that a message was sent. A `toast` does it by itself. Nothing is said while no screen reader is on.
- `is_screen_reader_on() -> bool`: Returns whether a screen reader is on, such as VoiceOver or TalkBack. Who uses one needs longer to get to what goes away by itself. A `toast` with a button stays longer then.

## tests: The app without a window, driven as by a person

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

- `struct Headless`: An app without a window, for tests: one per thread, with a clock that its methods move. What answers for servers, other apps and the user is in `net`, `system`, `camera`, `notifications` and `auth`.
- `Headless::give(value: impl Serialize)`: Gives the app what an app around it would, as it opens or while it runs: a value that `given` reads. `Headless::launch(|| { Headless::give(7); run() })` opens it with one.
- `Headless::answers<T: DeserializeOwned>() -> Vec<T>`: Returns what the app told the app around it with `answer`, since it was opened.
- `Headless::set_slow_disk(is_slow: bool)`: Has what a `FirstAnswer` waits for come after the first frame, as on a phone with a slow disk, in the apps that this thread opens from then on.
- `Headless::directory() -> PathBuf`: Returns the folder that stands for the disk of the phone, empty at first. The directories of `system` are in it, and it is deleted with the app.
- `.autofill(known: &[(Autofill, &str)])`: Has the phone fill in what it knows, in the field that has the focus and in those around it, as when its user takes what it offers: `app.autofill(&[(Autofill::Username, "ana"), (Autofill::Password, "tide-29")])`.
- `.offered_password() -> Option<(String, String)>`: Returns the user name and the password that the phone last offered to save. It does as fields for both leave the screen with a text in them.
- `Headless::launch(run: impl FnOnce() -> Result<(), Error>)`: Opens the app by its `run` function on a phone of 390 by 844 points, whose bars cover 59 at the top and 34 at the bottom, and its keyboard 336. Nothing of the app is on its disk.
- `.relaunch(run: impl FnOnce() -> Result<(), Error>)`: Closes the app as its user does, and opens it again. What is `persisted`, in a database or in a file is still there. All the rest begins anew.
- `.restart(run: impl FnOnce() -> Result<(), Error>)`: Ends the app in the background, as the system does to free memory, and opens it again. `saved` signals and stacks have their values, and what `relaunch` keeps is there too.
- `.scroll_to(label: &str)`: Scrolls with a finger until the element with this label is in sight, as `tap` does by itself. It goes through a list to its end and back to find a row that is not made yet.
- `.set_keyboard(height: f32)`: Gives the phone a soft keyboard of this height, in points. It covers the bottom of the app while a field is written in. An app that was opened by `launch` has one.
- `.are_system_bars_hidden() -> bool`: Returns whether the app hides the bars of the phone. A picture has no home indicator then.
- `.status_bar_icons() -> BarIcons`: Returns how the phone draws the clock and the signs in its status bar, by what the app shows under them.
- `.picture() -> Image`: Returns what is on the screen, drawn by the processor. Native views are not in it, of a material there is only its tint, and for the keyboard of a phone there are plain keys.
- `.save_picture(path: impl AsRef<Path>) -> io::Result<()>`: Writes what is on the screen to a PNG file, and makes its folder.
- `.assert_looks_like(path: impl AsRef<Path>)`: Panics unless the screen looks as in a PNG file. With `ARATU_WRITE_PICTURES=1` in the environment, it writes the file instead.
- `.elements() -> Vec<Access>`: Returns the visible elements in reading order, as an assistive technology gets them: also those that scroll, which have no label.
- `.read() -> Vec<String>`: Returns the visible texts and labels, in reading order. What is tapped as a whole, such as a row, is one label with all of its texts.
- `.find(label: &str) -> Option<Access>`: Returns the first visible element whose label is `label`, or else contains it. An empty field is also found by its placeholder.
- `.announced() -> Vec<String>`: Returns what `announce` or a toast had a screen reader say since this was last called.
- `.act(label: &str, action: &str)`: Does what the element with this label offers by a name to assistive technologies.
- `.increase(label: &str)`: Increases the value of the element with this label by one step, as a screen reader does with a slider: it calls `on_accessibility_step`.
- `.decrease(label: &str)`: Decreases the value of the element with this label by one step, as a screen reader does.
- `Headless::set_locale(locale: impl Into<Locale>)`: Sets the language and the region of the user, as `Headless::set_locale("pt-BR")`, for the apps that this thread opens from then on.
- `Headless::set_right_to_left(is_mirrored: bool)`: Mirrors the apps that this thread opens from then on, or not, whatever their language is: to see one that has no words in Arabic yet as it will be.
- `Headless::set_preferences(preferences: Preferences)`: Sets what the user asked of all apps, as `Preferences { reduced_motion: true, ..Preferences::NONE }`, for the apps that this thread opens from then on.
- `.set_local_time(day: Date, time: Time)`: Changes the clock of the user, which goes on from there with `advance`: to tomorrow, to see what the app shows then.
- `.set_time_zone(name: &str, hours: f32)`: Takes the phone to another time zone, whose clocks are so many hours ahead of UTC, as `("America/Sao_Paulo", -3.0)`. It is in `UTC` at first.
- `.set_background(color: Rgba)`: Changes the color behind the app, which is white, as `Config::background` does.
- `.set_size(width: f32, height: f32)`: Changes the size of the window, as when a phone is turned.
- `.set_display_scale(scale: f32)`: Changes how many pixels a point has, which is 3 on the phone of `launch`. With 1 a test that takes many pictures, or draws much on a `canvas`, is faster.
- `.set_app_state(state: AppState)`: Takes the app out of sight, or brings it back.
- `.set_online(is_online: bool)`: Takes the network away, or gives it back, also for a `relaunch`. Without one every request, socket and image fails, and what is on its way is lost.
- `.set_screen_reader(is_on: bool)`: Turns a screen reader on or off, for `is_screen_reader_on`. `read` and `find` need none.
- `.set_appearance(appearance: Appearance)`: Changes the system to light or dark mode.
- `.set_text_scale(scale: f32)`: Changes the text scale the user chose in the system.
- `.set_reduced_motion(is_reduced: bool)`: Changes whether the user asked for less motion, as in the settings of the phone.
- `.set_bold_text(is_bold: bool)`: Changes whether the user asked for bold letters. A label may be cut only with them.
- `.set_more_contrast(is_more: bool)`: Changes whether the user asked for more contrast.
- `.set_reduced_transparency(is_reduced: bool)`: Changes whether the user asked for nothing to shine through.
- `.set_safe_area(bars: Insets)`: Changes how much of each side the bars of the system cover, which is nothing at first.
- `.set_drawn_ahead(distance: [f32; 2])`: Changes how far past the window, across and down, a backend draws what may come in sight.
- `.tap(label: &str)`: Taps the element with this label. A finger scrolls to one that is out of sight before, and waits for one that still moves, as on a screen that comes in.
- `.tap_at(x: f32, y: f32)`
- `.hold(label: &str)`: Long presses the element with this label.
- `.drag(from: [f32; 2], to: [f32; 2], seconds: f32)`: Drags a finger from one point to another in `seconds`, and lifts it.
- `.drag_held(from: [f32; 2], to: [f32; 2], seconds: f32)`: Like `drag`, with the finger held where it goes down for as long as a long press takes.
- `.press(at: [f32; 2])`: Puts a finger down, which stays there until `lift`.
- `.move_finger(to: [f32; 2], seconds: f32)`: Moves the finger that is down to another point, in `seconds`.
- `.lift()`: Lifts the finger that is down.
- `.pinch(about: [f32; 2], apart: [f32; 2], turn: f32, seconds: f32)`: Pinches with two fingers around a point: `apart` is their distance before and after, `turn` the rotation in radians.
- `.selected() -> Option<String>`: Returns the selected text, if any.
- `.is_keyboard_shown() -> bool`: Returns whether a phone would show its soft keyboard now.
- `.compose(text: &str)`: Writes `text` in the focused field as the input method of a phone, which may still change it with the next `compose`. It is there for good once something else happens.
- `.type_text(text: &str)`: Types into the focused field: `tap` a field first, or the app gives one the focus.
- `.press_key(key: Key, modifiers: Modifiers)`: Presses a key in the focused field, such as `Key::Enter` to submit it. `Key::Tab` also goes to the first field when none has the focus.
- `Headless::new(width: f32, height: f32, scale: f32, root: impl FnOnce() -> Element)`: Mounts `root` in a view of this size, replacing what the thread had mounted.
- `Headless::is_running() -> bool`: Returns whether this thread has an app without a window.
- `Headless::open_link(link: &str)`: Opens the app of this thread with a link, as the system does. Before `new`, the app starts with it.
- `.scene() -> &Scene`
- `.go_back() -> bool`: Goes back. Returns `false` when the app would be left.
- `.preview_back(step: BackPreview)`: Does a step of the system's back gesture, which `go_back` completes.
- `.needs_frames() -> bool`: Returns whether the app has to draw each frame of what moves now. What only moves, fades or turns is played by the compositor, and the app sleeps until its end.
- `.advance(seconds: f64)`: Advances the clock: animations, scrolling, long presses and timers follow it.
- `.settle()`: Advances the clock until only repeated animations move, servers have answered and no work is pending on other threads. It does not wait for timers.
- `.heaviest_frame() -> FrameWork`: Returns what the frame with the most to do since the last call had to make, for a test that a screen gets no dearer. A build with `--release` counts nothing.
- `enum BarIcons { AsTheSystem, Light, Dark }`: The icons that a phone draws over an app: the clock and the signs at the top, and the buttons at the bottom. `Copy + Default + Eq + Hash`
- `struct FrameWork { elements: u32, texts: u32, closures: u32 }`: What a frame had to make for the screen: the same in each run and on each computer, which its time is not. `Clone + Default + Eq + Display`
- `struct Access { id: u64, row: u64, frame: [f32; 4], role: Role, role_name: &'static str, label: String, value: String, hint: String, field: Option<AccessField>, scroll: Option<AccessScroll>, scroller: Option<usize>, state: AccessState, actions: Vec<String>, index: Option<u32>, column: Option<u32> }`: An accessibility element. `frame` is left, top, width and height, `row` identifies the item it shows, and `scroller` is what scrolls it, in the same list. `role_name` is for a phone with no word for the role. `Clone + PartialEq`
- `struct AccessState { checked: Option<bool>, disabled: bool, selected: bool, adjustable: bool }`: The state of an accessibility element. `Copy + Default + Eq`
- `struct AccessScroll { horizontal: bool, is_mirrored: bool, scrolled: f64, extent: f64, can_be_pulled: bool, rows: Option<u32>, columns: u32 }`: The scroll position and range of an accessibility element, in points. One that is mirrored begins at the right. A list has `rows` and a grid `columns`, which the `index` and `column` of an element are of. `Copy + PartialEq`
- `.goes_forward(across: Option<bool>, on: bool) -> bool`: Returns whether a step goes forward, which is to the left across one that is mirrored.
- `.can_scroll(on: bool) -> bool`: Returns whether it can scroll forward, or backward. Going back at the start is a pull.
- `enum Key { Backspace, Delete, Left, Right, Up, Down, Home, End, Enter, Escape, Tab, Character(char) }`: A key press other than typed text. `Character` is for shortcuts. `Copy + Eq`
- `struct Modifiers { shift: bool, alt: bool, command: bool }`: The modifier keys held. `command` is Command on Apple systems and Ctrl elsewhere. `Copy + Default + Eq`
- `struct Replay`: What somebody did in an app, played again without a window, with the clock and the answers of then. It can be asked what a `Headless` app can. In another version, a touch finds its element by what it says.
- `Replay::open(file: impl AsRef<Path>, run: impl Fn() -> Result<(), Error>)`: Opens the file of a session with the app that it is of: `Replay::open("lost.aratu", notes::run)`.
- `.length() -> Duration`: Returns how long the session is.
- `.time() -> Duration`: Returns how far it is played.
- `.play()`: Plays to the end. It fails if a finger does not find what it touched.
- `.go_to(time: Duration)`: Plays to a time of the session. To one before it is played from the start, which takes some milliseconds, as nothing that an app did can be undone.
- `.difference() -> Option<&Difference>`: Returns where the app first did something else than in the session, as another version does, or the same on a phone with other letters.
- `.picture() -> Image`: Returns what the app shows.
- `.save_picture(path: impl AsRef<Path>) -> io::Result<()>`: Writes what the app shows to a PNG file, and makes its folder.
- `.tell(on_event: impl FnMut(&SessionEvent, &mut Self))`: Plays the rest of the session, and tells what somebody did, what servers answered and what could be read after it. `on_event` gets each event and the app as it was before the next one.
- `.story() -> Vec<SessionEvent>`: Returns all that `tell` tells.
- `struct Difference { at: Duration, why: String }`: Where an app that is played again does something else than it did. `Clone + Eq`
- `struct SessionEvent { at: Duration, what: String, came: Vec<String>, went: Vec<String> }`: Something that happened in a session, and what it changed on the screen. `Clone + Eq + Display`
- `record_session(file: impl Into<PathBuf>) -> io::Result<()>`: Writes what is done in the app to a file, for `aratu replay` and `Replay::open`. Call it before `run`, and only for a user who agrees: `aratu docs tests` says what is in the file, and what is not.
- `end_session()`: Ends the file of `record_session` here, as before a screen with what nobody else may see. The app goes on.
- `from_outside<T: Serialize + DeserializeOwned>(ask: impl FnOnce() -> T) -> T`: Returns what the app finds out by itself, such as a random number, the time of `SystemTime::now()` or a file outside of its folder. A session that is played again has the same then.
- `is_taped() -> bool`: Returns whether the app is recorded, or played again from a session. Do then one by one what is otherwise done together because it came at the same time, or it is not the same the next time.

## canvas: Drawing by hand, in `aratu::canvas`

What it draws with is not in the prelude: `use aratu::canvas::{Canvas, Path, Stroke};`. Points are counted from the
top left corner, and a place is a `Rect::new(x, y, width, height)`. The function runs again when a signal that it
reads changes, and only what differs is painted. `clip` shows a part of a drawing, as of a line that draws itself.
Letters grow as the user asks the system for, so `measure_text` tells the room for the words of an axis.
`aratu docs chart` has a chart that a finger reads, and `aratu docs ink` a place to sign.

- `enum Paint { Color(Rgba), Gradient(Gradient) }`: What a path or a text is painted with. A gradient goes over the box around it. `Clone + PartialEq`
- `struct Canvas`: What the function of a `canvas` draws on, in points from the top left corner. What goes past the edges is cut, and what comes later is above.
- `.size() -> [f32; 2]`: The width and the height of the element.
- `.fill(path: &Path, paint: impl Into<Paint>)`: Fills the inside of a path.
- `.stroke(path: &Path, stroke: Stroke, paint: impl Into<Paint>)`: Draws a line along a path.
- `.text(text: impl Words, at: [f32; 2], style: impl Into<TextStyle>, paint: impl Into<Paint>)`: Writes a text or a number at a point, in a size such as `12.0` or in a `TextStyle`. It grows with the text size of the user, so take the room for it from `measure_text`, not a number.
- `.measure_text(text: impl Words, style: impl Into<TextStyle>) -> [f32; 2]`: Returns the width and the height that a text takes in the text size of the user, before it is drawn: the room for it beside a chart, or whether it would touch the label before it.
- `.image(image: &Image, to: Rect)`: Draws an image into a rectangle, stretched to fill it. It is resized once for each size, which takes a while for a large photo: decode one to about the size that it shows at.
- `.image_part(image: &Image, part: [u32; 4], to: Rect)`: Draws a part of an image, `[x, y, width, height]` in its pixels, into a rectangle.
- `.clip(path: &Path, draw: impl FnOnce(&mut Self))`: Shows only inside of a path what `draw` draws.
- `.fade(opacity: f32, draw: impl FnOnce(&mut Self))`: Fades what `draw` draws as one picture, so that nothing shows through its parts.
- `struct Sketch`: What was drawn on a canvas. `Clone + Eq`
- `measure_text(text: impl Words, style: impl Into<TextStyle>) -> [f32; 2]`: Returns the width and the height that a text takes on a canvas, where it is laid out before it is drawn, as in a `memo` that several read. Reactive: it follows the text size of the user.
- `enum Cap { Butt, Round, Square }`: `Copy + Default + Eq`
- `enum Join { Miter, Round, Bevel }`: `Copy + Default + Eq`
- `struct Stroke { width: f32, cap: Cap, join: Join, miter: f32, dashes: Vec<f32>, dash_offset: f32 }`: The style of a stroke. Joins sharper than `miter` are beveled. `dashes` has lengths drawn and skipped in turns; none for a solid line. `Clone + Default + PartialEq`
- `.dash_count(steps: &[PathCommand]) -> usize`: Returns how many dashes and gaps go on a path, or none if they are too many to cut.
- `.scale_dashes(steps: &[PathCommand], path_length_given: f32)`: Makes the lengths of its dashes parts of a path that is said to be so long.
- `Stroke::new(width: f32)`
- `.rounded()`: Rounds the ends and the corners.
- `.dashed(lengths: impl Into<Vec<f32>>)`: Draws and skips these lengths in turns.
- `.reach() -> f32`: Returns how far from its line it may be drawn, with its corners and its ends.
- `struct Path`: A line, or the outline of a shape, in points from the top left corner of a canvas. A point that is not a number is left out. `Clone + Default + PartialEq`
- `Path::new()`
- `Path::line(points: impl IntoIterator<Item = [f32; 2]>)`: A line through points.
- `Path::curve(points: impl IntoIterator<Item = [f32; 2]>)`: A smooth line through points, which goes no higher and no lower than them on its way. Through one point it is a dot, if its ends are round.
- `Path::rect(rect: Rect)`
- `Path::rounded_rect(rect: Rect, radius: f32)`
- `Path::circle(center: [f32; 2], radius: f32)`
- `Path::arc(center: [f32; 2], radius: f32, from: f32, sweep: f32)`: A part of a circle, from an angle and as far as `sweep`. Angles are in radians, clockwise from the right.
- `Path::svg(data: &str)`: The path of an SVG, as in the `d` of its `path`, up to the first mistake in it.
- `.move_to(to: [f32; 2]) -> &mut Self`: Starts another line at a point.
- `.line_to(to: [f32; 2]) -> &mut Self`: Draws a line to a point. The first one of a path only starts it.
- `.quad_to(control: [f32; 2], to: [f32; 2]) -> &mut Self`
- `.cubic_to(first: [f32; 2], second: [f32; 2], to: [f32; 2]) -> &mut Self`
- `.curve_to(points: impl IntoIterator<Item = [f32; 2]>) -> &mut Self`: Draws a line to the first of these points, and goes on through the others as `Path::curve` does.
- `.arc_to(center: [f32; 2], radius: f32, from: f32, sweep: f32) -> &mut Self`: Draws a line to the start of an arc, and then the arc, with the angles of `Path::arc`.
- `.close() -> &mut Self`: Goes back to where the line started.
- `.bounds() -> Rect`: The box around the path, without the width of a stroke.
- `struct TextStyle`: How a text on a canvas looks and lies to its point, by the names that a `text` element has for it. A size alone is a style too, and one that is used again may be a `const`. `Copy + PartialEq`
- `TextStyle::new(size: f32)`: A size in points, before the text size that the user chose in the system. The text starts at its point, on its baseline.
- `.max_text_scale(scale: f32)`: Limits how much the text grows for a user who asks the system for large text, in a drawing that does not grow with it: 1.3 is a third more at most, and 1 as it is written.
- `.font(family: &'static FontFamily)`: Sets the font family. The system's fonts are used for the characters it lacks.
- `.weight(weight: Weight)`
- `.bold()`
- `.italic()`
- `.letter_spacing(points: f32)`: Adds space between characters, in points; it can be negative.
- `.tabular_figures()`: Gives all digits the same width, so that a changing number does not move.
- `.line_height(points: f32)`: Sets the distance between baselines, in points. Without it lines are as tall as their font.
- `.text_align(align: TextAlign)`: Places the left side, the middle or the right side of the text at its point: `Start`, `Center` or `End`, also of a text that is written from right to left.
- `.text_align_vertical(align: TextAlign)`: Places the top, the middle or the bottom of the text at its point, not the baseline of its first line: with `Start` it is under the point, and with `End` over it.
- `.max_width(points: f32)`: Wraps the lines that would be wider than this, in points.
- `.max_lines(lines: u32)`: Limits the number of lines. A text that goes on ends with an ellipsis.
- `.without_ellipsis()`: Ends a text that has more than `max_lines` after the last word that fits, with no ellipsis.

## images: Images in memory and their files, and pictures of elements, in `aratu::images`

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

- `struct Image`: RGBA pixels with premultiplied alpha, in rows without padding. `Clone + Eq`
- `Image::new(width: u32, height: u32, pixels: impl Into<Vec<u8>>) -> Option<Self>`: Returns `None` when a side is zero or the length does not match the size.
- `.for_renderer()`: Returns a copy for a renderer, which `is_held_elsewhere` does not count.
- `.width() -> u32`
- `.height() -> u32`
- `.pixels() -> Cow<'_, [u8]>`: Returns the pixels, copied if they are shared with the system.
- `.rows(region: TexelRegion) -> Option<impl Iterator<Item = &[u8]>>`: Iterates over the rows of a region, unless the pixels are shared with the system.
- `.write<'a>(region: TexelRegion, rows: impl IntoIterator<Item = &'a [u8]>) -> bool`: Replaces the rows of a region, but not in the copies of this image. Returns whether it could: not if the region goes past the image, or the system that shares it cannot.
- `.lend() -> bool`: Lets the system have the memory of the pixels, as `SharedPixels::lend` says.
- `.take_back() -> bool`: Takes the memory back after `lend`, and returns whether the pixels are still in it.
- `enum Format { Png, Jpeg(u8), Heic(u8) }`: How an image is written. The quality of a format that loses some of it goes from 0 to 100. `Copy + Eq`
- `decode(file: &[u8], size: Size) -> Result<Image, Error>`: Decodes a file, upright and in sRGB, in as many pixels as it has or fewer.
- `encode(image: &Image, format: Format) -> Result<Vec<u8>, Error>`: Encodes an image. `Error::Unwritable` if the system does not write that format.
- `blank(size: [u32; 2], color: Rgba) -> Image`: Makes an image of one color. No side is shorter than a pixel.
- `draw(size: [f32; 2], scale: f32, draw: impl FnOnce(&mut Canvas)) -> Image`: Draws an image as a `canvas` does an element of this size, with `scale` pixels in each point. Its texts have the size that is written, whatever text size the user chose.
- `crop(image: &Image, [x, y, width, height]: [u32; 4]) -> Option<Image>`: Returns the part of an image in an area of its pixels, `[x, y, width, height]`; `None` if the area has none of them.
- `draw_over(image: &Image, other: &Image, at: [i32; 2], size: [u32; 2]) -> Image`: Returns an image with another over it, as large as asked, at a place that may be past its sides.
- `mirror(image: &Image) -> Image`: Returns an image with its left side on the right.
- `resize(image: &Image, size: [u32; 2]) -> Image`: Returns an image as a whole in another size, which need not have its shape. No side is made shorter than a pixel.
- `size_of(bytes: &[u8]) -> Option<[f32; 2]>`: Returns the size that an image is seen in, in pixels, or in points if it is an SVG. The first bytes of a file are enough: `None` until they are here, or if they are of no format that is known.
- `turn(image: &Image, degrees: f32) -> Image`: Returns an image turned to the right. By other than quarters it takes the box around it, whose corners are clear.
- `enum Error { Unknown, Png(png::DecodingError), Jpeg(String), Empty, Io(std::io::Error), Unwritable }`
- `enum Size { Whole, Covering(u32, u32), Within(u32, u32) }`: The size to decode to, in pixels: the original, one that covers a box, or one that fits in it. `Copy + Eq + Hash`
- `.of(width: u32, height: u32) -> (u32, u32)`: Returns the decoded size of a `width` by `height` image; it keeps the aspect ratio and never upscales.
- `picture(width: f32, element: impl FnOnce() -> Element + Send) -> Picture`: Makes a picture of an element that is not on the screen, this many points wide and as high as it gets. It is described on another thread, so give it values and no signals, and looks as it would in the app.
- `struct Picture`: A picture that is being described. It is made once it is awaited.
- `.pixels_per_point(pixels: f32)`: Sets how sharp the picture is: 3 as a phone, 1 for a small file.
- `.appearance(appearance: Appearance)`: Has light or dark colors, whichever the app has now.
- `.text_scale(scale: f32)`: Sets how large the letters are beside what is written. It is what the user chose otherwise.
- `.background(color: Rgba)`: Sets the color behind the element, which is that of the app otherwise. It may be `Rgba::TRANSPARENT`.
- `async .save_to(file: impl Into<PathBuf>) -> io::Result<()>`: Writes the picture to a file, for another app or the photos of the user, and makes its folder. Its name ends in `.png`, or in `.jpg` for a picture that has a photo in it.

## nodes: Elements that are changed by hand

An app seldom needs this. `element_ref` tells where an element is, as a `menu` has to know, and with
`in_sight` whether it is on the screen, as to count who saw it or to stop what moves:

```rust
let card = element_ref();
let is_seen = card.in_sight(0.5);
effect(move || if is_seen.get() { seen.update(|seen| *seen += 1) });
```

`.reference(card)` makes it that of an element. The rest is for who keeps a tree of elements by hand, such
as an editor or another framework.

- `.node(node: Node)`: Adds a node as a child. If it is elsewhere, it moves. When this goes, as the row of a list does, the node leaves it and waits as it is, to be put again or removed.
- `struct Node`: An element that is put, changed and taken out by hand, and is but a number after `remove`. How it looks and moves takes a value, or a signal or a closure that is followed until the next one. `Copy + Eq + Hash`
- `Node::new(element: impl Into<Element>)`: Makes an element, which waits until it is put in another. Its children may be described in it or put later.
- `Node::build(describe: impl FnOnce() -> Element)`: Makes an element whose description creates signals or effects. They end with it.
- `.append(child: Self)`: Puts an element as the last one in this. If it is elsewhere, it moves.
- `.insert_before(child: Self, next: Self)`: Puts an element in this, right before another that is in it.
- `.remove()`: Takes the element out for good, with all that is in it.
- `.describe(element: impl Into<Element>)`: Describes the element again. It keeps its place, its children, its focus and how far it scrolled, and all the rest becomes what `element` says. The rows that a list has stay.
- `.is_alive() -> bool`
- `.set_text(text: impl Into<String>)`
- `.set_color(color: ~Rgba)`
- `.set_tint(color: impl Into<Option<Rgba>>)`: Paints an image in one color, or in its own again. In a field, it is the color of the caret.
- `.set_background(color: ~Rgba)`: Sets the background, also of an element that had none, or a gradient. A transparent one is as good as none.
- `.set_border(width: ~f32, color: ~Rgba)`
- `.set_radius(radius: ~f32)`
- `.set_corner_radius(corners: Corners, radius: f32)`: Gives some corners another radius than the others have.
- `.set_layout(change: impl FnOnce(Element) -> Element)`: Changes the layout: `change` gets an element with the current one, and may return it with other properties, or another element whose layout takes its place.
- `.set_mask(mask: impl Into<Option<Self>>)`: Shows the element only as much as another is opaque over it, as `mask` does. The one that did so before waits as it is, to be put again or removed.
- `.set_offset(by: ~[f32; 2])`: Moves the element by points, without affecting layout. One that first moves, fades or turns once it is there is painted over the elements after it from then on.
- `.set_opacity(opacity: ~f32)`: Sets the opacity of the element and of what is in it, from 0 to 1.
- `.set_scale(by: ~f32)`: Scales the element and what is in it about its center.
- `.set_scale_axes(by: ~[f32; 2])`: Like `set_scale`, by one factor across and another down.
- `.set_rotation(radians: ~f32)`: Rotates the element and what is in it clockwise about its center.
- `.frame() -> Option<Rect>`: Returns where the element is in the window, in points. What changed is laid out first, so it is right before anything is drawn.
- `.scrolls() -> [bool; 2]`: Returns whether the content has somewhere to go now, across and down. One that was asked to scroll and fits has not.
- `.nth(place: usize)`: Returns an element inside of a copy of a template, by its place in the order they are described: the copy is at 0, its first child at 1. Their numbers follow each other too.
- `struct Template`: An element with all that is in it, described once and made many times. A copy costs a part of what describing it again does.
- `Template::new(element: impl Into<Element>)`: Takes the element as it is described. It panics when something in it cannot be copied: what reads signals, hears gestures or makes its own content. Describe that in the copies.
- `.copy() -> Node`: Makes a copy, which waits until it is put in another element, as a new node does.
- `.count() -> usize`: Returns how many elements are in a copy, itself included.
- `element_ref() -> ElementRef`: Creates a handle for `Element::reference`.
- `struct ElementRef`: A handle to an element, to ask where it is. `Copy`
- `.frame() -> Option<Rect>`: Returns where the element is in the window, in points, while it is mounted.
- `.node() -> Option<Node>`: Returns the element as a node, to put others in it by hand, while it is mounted.
- `.in_sight(part: f32) -> Signal<bool>`: Returns a signal that tells whether at least this part of the element is on the screen: 0.5 is half of it, and 0.0 is any of it. What only covers it, such as a dialog, does not count.
- `struct Rect { x: f32, y: f32, w: f32, h: f32 }`: A position and a size in logical pixels, relative to the layer. `Copy + Default + PartialEq`
- `Rect::new(x: f32, y: f32, w: f32, h: f32)`
- `.contains(x: f32, y: f32) -> bool`
- `.at(x: f32, y: f32)`
- `.union(other: Self)`: Returns the smallest rectangle with both.
- `.intersection(other: Self) -> Option<Self>`: Returns the part in both; `None` when they share no area.

## arrange: Layouts by rules of your own, in `aratu::arrange`

Look first whether `wrap`, `flex` and `width_fraction`, of `layout`, are enough. Rules of your own
are a type that implements `Arrange`: `size` returns how large the element is in some room, and
`place` gives each child its place. The other functions of the trait have defaults.
`aratu docs wall` puts each card under the shorter one of two columns.

- `trait Arrange`: Rules that lay out the children of an element. They are asked as often as it takes, and only what they get may change what they say.
- `fn size(&self, room: Room, children: &mut Children<'_>) -> Size;`: Returns the size of the element in some room, from edge to edge. Where it is `AtMost` so much, it is not asked again for less, down to the size that it took: it has to be the same there.
- `fn wraps_content(&self) -> bool { … }`: Whether the element is as large as its content and no larger, so that what it took in a room without end is what it takes in any that is large enough.
- `fn is_same_if_given(&self, axis: Axis, own: StyleRef<'_>, inside: Inside) -> bool { … }`: Whether an element with a style is laid out the same once the size that it took by itself along an axis is given to it, so that it is not asked again.
- `fn is_as_wide_at_any_height(&self, own: StyleRef<'_>) -> bool { … }`: Whether an element with a style is as wide whatever its height, so that its width can be asked for alone. It is given a height without end then.
- `fn place(&self, room: Room, size: Size, children: &mut Children<'_>);`: Places the children of the element, which has the size that it took in that room, or leaves them out. The notes on them are the ones of `size` there.
- `fn lay_out(&self, room: Room, children: &mut Children<'_>) -> Size { … }`: Does both, `size` and `place` for what that returned, where it is less work at once.
- `fn baseline(&self, room: Room, size: Size, children: &mut Children<'_>) -> Option<f32> { … }`: Returns how far the first line of text is from the top of the element, if there is one.
- `enum Axis { Horizontal, Vertical }`: `Copy + Default + Eq`
- `Axis::dominant(x: f32, y: f32)`: Returns the axis a movement goes along the most; vertical on a tie.
- `.other()`
- `.component(x: f32, y: f32) -> f32`: Returns the component of `(x, y)` along the axis.
- `struct Child`: A child of an element, for the rules that lay it out. `Copy + Eq`
- `struct Children`: The children of an element, without the hidden ones.
- `.first() -> Option<Child>`
- `.after(child: Child) -> Option<Child>`: Returns the child that comes after another.
- `.all() -> Vec<Child>`: Returns all of them, for rules that do not go from one to the next.
- `.is_empty() -> bool`
- `.scale() -> f32`: Returns how many pixels there are in a point.
- `.own_style() -> StyleRef<'a>`
- `.style(child: Child) -> StyleRef<'a>`
- `.resolve_padding(child: Child, width: f32)`: Makes points of the paddings that a child says as fractions of this width: nothing if it is NaN, for one that is not known. The child has them from then on, also to be measured and placed.
- `.resolve_gaps(inside: [f32; 2])`: Makes points of the gaps that the element says as fractions of the width and the height in it.
- `.has_content(child: Child) -> bool`: Whether a child has content of its own, as a text, and no children.
- `.styles_inside(child: Child) -> impl Iterator<Item = StyleRef<'a>>`: Returns the styles of what is in a child.
- `.size(child: Child, room: Room) -> Size`: Returns the size of a child in some room, from edge to edge. What the room leaves open is as the child says: its own size, its limits and its ratio. Its margins are no part of it.
- `.size_in(child: Child, room: Room, whole: [f32; 2]) -> Size`: Returns the size of a child as `size` does, with its fractions of a size, which is NaN where it is not known.
- `.content_size(child: Child, room: Room) -> Size`: Returns the size of a child for what is in it, whatever it says of its own. For rules that read that from its style.
- `.measure(child: Child, room: Room) -> Size`: Returns the size of what a child with content of its own has in it, padding excluded, in the room that is left for that.
- `.content_width(child: Child, room: Room) -> f32`: Returns how wide a child is, as `content_size` does, for rules that do not need its height.
- `.lay_out(child: Child, room: Room) -> Size`: Returns the size of a child as `content_size` does, for a child that is likely to be placed in that room: what is in it is laid out at once.
- `.baseline(child: Child, room: Room, size: Size) -> Option<f32>`: Returns how far the first line of text of a child is from its top, if it has one.
- `.note(child: Child) -> [f32; 4]`: Returns what the rules noted on a child.
- `.set_note(child: Child, note: [f32; 4])`: Keeps something for each child from `size` to `place`.
- `.place(child: Child, frame: [f32; 4])`: Gives a child its place in the element and its size: left, top, width and height.
- `.place_in(child: Child, room: Room, [x, y, width, height]: [f32; 4])`: Gives a child its place, laid out in a room where not all of its size is given. Fractions of a side are of nothing then, and what grows along it does not.
- `.leave_out(child: Child)`: Has a child take no room, and show nothing, for one that does not fit.
- `enum Extent { Exact(f32), AtMost(f32), Least, Free }`: How much room there is along an axis, in points. `Copy + PartialEq`
- `struct Inside { has_fractions: bool, has_flexible: [bool; 2], has_width_by_height: bool }`: What there is in an element, however deep. It may go on saying so after that is gone. `Copy + Default + PartialEq`
- `struct Room`: The room for an element, from edge to edge. `Copy + PartialEq`
- `Room::{FREE}`
- `Room::new(width: Extent, height: Extent)`
- `Room::of_width(width: f32)`: Returns the room for an element with a width, which is as tall as its content.
- `.width() -> Extent`
- `.height() -> Extent`
- `.signed() -> [f32; 2]`: Returns the width and the height, below zero where that is the most and not what is given.
- `Room::of_signed([width, height]: [f32; 2])`: Makes a room of what `signed` returns.
- `struct Size { width: f32, height: f32 }`: A width and a height, in points. `Copy + Default + PartialEq`
- `Size::new(width: f32, height: f32)`
- `.along(axis: Axis) -> f32`

## start: Starting the app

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

- `main!`: Defines the entry points of an app from its `run` function, in the root of its library.
- `run(config: Config, root: impl FnOnce() -> Element) -> Result<(), Error>`: Mounts the element returned by `root` in a window and runs until it closes.
- `run_with(config: Config, root: impl FnOnce() -> Element, on_frame: impl FnMut(Tick) -> bool) -> Result<Report, Error>`: Like `run`, calling `on_frame` before each frame. When it returns `true`, another frame follows.
- `struct Config { title: String, size: (f32, f32), resizable: bool, min_size: Option<(f32, f32)>, background: Rgba, dark_background: Option<Rgba>, text_color: Option<Rgba>, dark_text_color: Option<Rgba>, largest_text: f32, languages: &'static [&'static str], font: Option<&'static FontFamily>, max_frames: Option<u64>, on_first_frame: Option<fn()>, backend: Backend }`: `Copy + Default + Eq`
- `.background_in(appearance: Appearance) -> Rgba`: Returns the background color for an appearance.
- `.text_color_in(appearance: Appearance) -> Option<Rgba>`: Returns the color that texts were given for an appearance, if any.
- `enum Error { EventLoop(winit::error::EventLoopError), Window(winit::error::OsError), Wgpu(aratu_wgpu::Error), WgpuUnavailable, Vulkan(aratu_vulkan::Error), Surfaces(std::io::Error), VulkanUnavailable, Metal(aratu_metal::Error), MetalUnavailable, NoActivity, Painter }`
- `enum Backend { Auto, Wgpu, Metal, Surface, Vulkan, Layers, Adaptive }`: The backend that draws the window. `Auto` is `Adaptive` on Apple systems and Android, and `Wgpu` elsewhere. `Copy + Default + Eq`
- `struct Report { frames: usize, wall: Duration, first_work: Duration, first_bytes: u64, work: Percentiles, interval: Percentiles, late_frames: usize, update: Percentiles, upload: Percentiles, mean_update: Duration, mean_upload: Duration, mean_encode: Duration, mean_present: Duration, mean_bytes: f64, max_bytes: u64, draw_calls: u32 }`: A summary of a run: the first frame, and the frames after it. `Clone + Default + Display`
- `Report::new(samples: &[FrameSample])`
- `.fps() -> f64`
- `.to_json() -> String`: Returns the report as a line of JSON.
- `struct FrameSample { at: Instant, acquire: Duration, update: Duration, upload: Duration, encode: Duration, present: Duration, bytes_uploaded: u64, buffer_writes: u32, draw_calls: u32 }`: The timings of a frame and what it sent to the GPU. `Copy`
- `.work() -> Duration`: Returns the CPU time of the frame, without the wait for vsync.
- `struct Tick { frame: u64, time: Duration, delta: Duration, previous: Option<FrameSample> }`: `Copy`
- `last_frame_time() -> Option<Duration>`: Returns the CPU time of the last frame, without the wait for vsync. There is none in the first frame, nor in a test.

## around: An app in Swift, Java or Kotlin that shows this one as a screen of its own

An app that exists, in Swift, Kotlin or React Native, can show this one as a screen. It gives a value as
it opens it, which `given::<T>()` reads, and hears what `answer(value)` tells. `aratu docs existing-app`
says how it is built for each phone, and what the code around it is. In a test `Headless::give(value)` is
the app around, and `Headless::answers::<T>()` what it heard.

- `given<T: DeserializeOwned>() -> Option<T>`: Returns what the app around gives this one as it shows it, such as the `id` of what to open, or `None` if there is no app around or it gives nothing. Reactive, as it may give something else later.
- `answer(value: impl Serialize)`: Tells the app around something, such as what was chosen. `onAnswer` hears it in Swift, and `setOnAnswer` in Java and Kotlin, which may close the screen then.

## components: Ready-made controls, with one theme, in `aratu::components`, with the feature `components`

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

- `page(title: ~text) -> Page`: A whole screen, as for a `stack`: a `nav_bar` with a title, and its children one below the other in what scrolls. It keeps clear of the edges of the phone and of the keyboard.
- `struct Page`
- `.on_back(handler: impl FnMut())`: Has the button to go back do this. Without it, it goes to the screen that is under this one.
- `.without_back()`: Leaves out the button to go back.
- `.action(icon: ~Icon, label: impl IntoText, on_tap: impl FnMut())`: Adds an icon to tap at the end of the bar, as an `icon_button`.
- `.trailing(element: impl Into<Element>)`: Adds an element at the end of the bar, such as a small `button`.
- `.gap(points: f32)`: Sets the room between the children, 16 points by default.
- `.child(child: impl Into<Element>)`
- `.children<E: Into<Element>>(children: impl IntoIterator<Item = E>)`
- `.each<T: PartialEq, K: Hash>(items: ~Vec<T>, key: impl Fn(&T) -> K, child: impl Fn(Signal<T>) -> Element)`: Adds one child for each item, as `Element::each` does.
- `.filled_by(content: impl Into<Element>)`: Fills the page from edge to edge, in place of children: with a list, which goes on under what covers its end, or with one of several states, of which some scroll by themselves.
- `.footer(footer: impl Into<Element>)`: Keeps an element at the bottom, under what scrolls and over the keyboard, as a button to save. It has as much room around it as the children.
- `nav_bar(title: ~text) -> NavBar`: The bar at the top of a screen, under the status bar. On a screen that a `stack` has over another one, it has a button to go back.
- `struct NavBar`
- `.on_back(handler: impl FnMut())`: Shows a button to go back, which does this and not what the system does to go back.
- `.without_back()`: Leaves out the button to go back.
- `.action(icon: ~Icon, label: impl IntoText, on_tap: impl FnMut())`: Adds an icon to tap at the end of the bar, as an `icon_button`.
- `.trailing(element: impl Into<Element>)`: Adds an element at the end of the bar, such as an `icon_button` with a `badge` on it.
- `tab_view(selected: Signal<usize>) -> TabView`: Screens with a bar at the bottom to go from one to another. Each keeps its state, and `saved("tab", 0)` which one is open. A second tap on a tab goes back to the first screen of its `stack`, or to the top of that.
- `struct TabView`
- `.tab(icon: Icon, label: impl Into<String>, screen: impl Fn() -> Element)`
- `button(label: ~text) -> Button`
- `icon_button(image: ~Icon, label: impl IntoText, on_tap: impl FnMut()) -> Element`: An icon to tap. The label is for assistive technologies. Both can follow a signal, as in a button that plays and pauses.
- `round_button(image: Icon, label: ~text) -> Button`: A button with an icon in a circle in place of words, over the end of a list to add to it or beside a field to send that. The label is for screen readers. An `icon_button` has no color behind it.
- `paste_button(on_paste: impl FnMut(String)) -> PasteButton`: A button that hands over the text that was copied last, if there is one. An iPhone draws it by itself, in the colors of its `kind`, and asks nobody then whether the app may paste.
- `struct Button`
- `.on_tap(handler: impl FnMut())`
- `.kind(kind: ButtonKind)`
- `.small()`
- `.icon(icon: Icon)`: Shows an icon before the label.
- `.disabled(disabled: ~bool)`: Ignores taps while `disabled` is true.
- `.busy(busy: ~bool)`: Shows a spinner instead of the label while `busy` is true, and ignores taps.
- `enum ButtonKind { Primary, Secondary, Plain, Danger, PlainDanger }`: What a button is for, which gives it its colors. `Copy + Default + Eq`
- `struct PasteButton`
- `.kind(kind: ButtonKind)`: Sets its colors. It is `Secondary` if not set, and one that has nothing behind its words gets that.
- `.small()`
- `.icon_only()`: Shows an icon in a circle in place of the word, as beside a field. A screen reader says the word.
- `.disabled(disabled: ~bool)`: Ignores taps while `disabled` is true.
- `title(content: ~text) -> Element`: The name of a screen.
- `heading(content: ~text) -> Element`: The name of a part of a screen.
- `body(content: ~text) -> Element`
- `caption(content: ~text) -> Element`: A small text that explains another element.
- `card() -> Element`: A box for things that belong together. Rows go to its edges, with a line between them that begins at their words, and what else is in it has its padding.
- `separator() -> Element`: A thin line between two elements.
- `list_row(title: ~text) -> ListRow`: A row with a title, for a list, a menu or a page of settings. It goes to the edges of the `card` or the page around it.
- `struct ListRow`
- `.subtitle(subtitle: ~text)`
- `.below(element: impl Into<Element>)`: Puts an element under the texts, such as a `progress_bar`.
- `.icon(image: Icon)`
- `.leading(element: impl Into<Element>)`: Puts an element before the title.
- `.value(value: ~text)`: Says a second thing at the end of the row, such as what a setting is set to.
- `.badge<Kind>(count: ~text)`: Says how many there are of something new at the end of the row, as `badge` does.
- `.trailing(element: impl Into<Element>)`: Puts an element at the end of the row, or under the title where a line has no room for both.
- `.switch(is_on: Signal<bool>)`: Ends the row with a switch, which changes with a tap anywhere on the row.
- `.stepper<T: Number>(stepper: Stepper<T>)`: Puts a `stepper` at the end of the row, or under the title where a line has no room for both.
- `.chevron()`: Shows that a tap opens another screen.
- `.danger()`: Has the title in the color for what cannot be taken back, such as deleting an account.
- `.disabled(disabled: ~bool)`: Takes no taps while `disabled` is true, and neither does what is in the row.
- `.on_tap(handler: impl FnMut())`
- `avatar<Kind>(name: ~text) -> Avatar`: A round picture of somebody, with the first letters of the name while no `image` is there. A screen reader passes over it, for the name is beside it.
- `struct Avatar`
- `.image<Kind>(image: ~Option<ImageSource>)`: Shows an image in place of the letters, if there is one and once it is there, as in `photo.map(ImageSource::url)`.
- `.size(size: f32)`: Sets how wide and tall it is, which is 40 points if not set.
- `.color(color: ~Rgba)`: Puts the letters on a color, such as one of this person's own.
- `badge<Kind>(count: ~text) -> Badge`: A count on a spot of color, for what is new. It is not there for 0, and says "99+" for more than that. A word, such as "New", is shown as it is.
- `badge_dot<Kind>(is_there: ~bool) -> Badge`: A dot while `is_there` is true, for what is new and has no count.
- `struct Badge`
- `.color(color: ~Rgba)`: Fills it with another color than the one for danger.
- `.label(label: ~text)`: Says what it means for assistive technologies, as in "3 unread messages" or "Online". Without it they read the count, and "New" for a dot.
- `.on(element: impl Into<Element>) -> Element`: Puts it on the upper corner of an element, such as an `icon_button`, an `icon` or an `avatar`. A screen reader says it with the name of that.
- `swipeable(content: impl Into<Element>) -> Swipeable`: Content that a drag to a side moves away from the actions there. A drag over most of its width does the first action of the side.
- `swipe_action(name: ~text, run: impl Fn()) -> SwipeAction`: Something that a swipe on a row offers. Screen readers offer it by its name.
- `struct Swipeable`
- `.leading(action: SwipeAction)`: Adds an action at the start of the row, for a swipe to the right. The first is at the edge.
- `.trailing(action: SwipeAction)`: Adds an action at the end of the row, for a swipe to the left. The first is at the edge.
- `.only_taps()`: Leaves every action to a tap, also after a long drag.
- `.item<K: PartialEq>(item: impl Fn() -> K)`: Tells which item the row shows. It closes at once when a list uses it for another one.
- `struct SwipeAction`: An action that is being described, for a side of a `swipeable`.
- `.icon(icon: Icon)`: Shows an icon above the name.
- `.color(color: ~Rgba)`: Fills the action with a color instead of the accent of the theme.
- `.destructive()`: For an action that takes the row away. A long swipe slides the row out with it.
- `refreshable(content: Element, is_loading: Signal<bool>, on_refresh: impl Fn()) -> Refreshable`: A scroll element or a list to pull down, which sets `is_loading` and calls `on_refresh`. An arc turns until `is_loading` is cleared, also if the app sets it.
- `struct Refreshable`
- `.color(color: ~Rgba)`: Gives what turns another color than the accent of the theme.
- `.top(top: ~f32)`: Shows it this far below the top, for content that goes under a header.
- `empty_state(title: ~text) -> EmptyState`: What a page shows where there is nothing yet: a title in the middle of the room that is left, with what the methods add. `one_of` goes from it to a list, or to the other states here.
- `error_state(title: ~text) -> EmptyState`: Like `empty_state`, for what could not be loaded, with the icon of a warning.
- `loading_state() -> EmptyState`: Like `empty_state`, for what is on its way: a spinner, and a `message` if it needs one.
- `struct EmptyState`
- `.icon(image: Icon)`: Shows an icon over the title.
- `.picture(picture: impl Into<Element>)`: Shows an element over the title, such as an image with a size.
- `.message(message: ~text)`: Says a little more under the title.
- `.action(label: ~text, on_tap: impl FnMut())`: Adds a button. The first one is the one that is expected to be tapped.
- `text_field(value: Signal<String>) -> TextField`: A field for one line of text. The return key goes on to the next field, and ends the last one.
- `multiline_text_field(value: Signal<String>) -> TextField`: A field for a longer text, three lines tall at first, which grows with it.
- `search_field(value: Signal<String>) -> TextField`: A field for what to look for, with a button that clears it. The return key says that it searches, calls `on_submit` and puts the keyboard away.
- `struct TextField`
- `.label(label: impl Into<String>)`: Shows a label over the field.
- `.placeholder(placeholder: impl Into<String>)`
- `.autofill(autofill: Autofill)`: Says what the field is for, such as `Autofill::OneTimeCode`, so that the phone offers what it knows, and saves a password. A `secure` field needs no word, nor the field for the user name before it.
- `.keyboard(keyboard: Keyboard)`
- `.capitalize(capitalize: Capitalize)`: Sets which letters the soft keyboard starts in capitals: those of sentences, if not set, or what suits what the field is for.
- `.autocorrect(autocorrect: bool)`: Sets whether the system corrects what is typed. It does, unless the keyboard is a special one or the phone fills in the field.
- `.return_key(key: ReturnKey)`: Sets what the return key says, such as `ReturnKey::Search`.
- `.min_lines(lines: u32)`: Sets how many lines a `multiline_text_field` is tall at first, as 1 for a message.
- `.max_lines(lines: u32)`: Limits how many lines a `multiline_text_field` grows to. It scrolls then, or before that if it would have more than three fifths of what the keyboard leaves of the window.
- `.secure()`: Hides what is typed, for passwords. An eye at the end of the field shows it, until it is tapped again or the app is left.
- `.on_submit(handler: impl FnMut(&str))`: Called with the text on the return key, which then no longer goes on to the next field.
- `.on_blur(handler: impl FnMut(&str))`: Called with the text when the field is left: by a touch on what has no tap, for another field, or as its screen closes.
- `.focused(focused: Signal<bool>)`: Binds whether the field is written in to a signal, both ways. Setting it opens the keyboard.
- `.selection(selection: Signal<Selection>)`: Binds what is selected to a signal, both ways.
- `.disabled(disabled: ~bool)`: Shows its text and takes no other while `disabled` is true. The return key passes over it.
- `.error(error: ~text)`: Shows what is wrong with the value, while there is such a text: an empty one and `None` are not.
- `.check(form: Form, problem_in: impl Fn(&str) -> Option<text>)`: Shows what `problem_in` returns for the text, once the user left the field with a text in it or `form.check()` was called. A field that is disabled is right with any text.
- `number_field<V: FieldNumber>(value: Signal<V>, range: ~RangeInclusive<V::Number>) -> NumberField<V>`: A field for a number in a range, as `1..=9_999` or `0.0..`. Its signal has an integer, a float or an `Option` of one: what is typed once it is in the range, and until then the number from before. An empty field is `None`.
- `struct NumberField`
- `.label(label: impl Into<String>)`: Shows a label over the field.
- `.placeholder(placeholder: impl Into<String>)`
- `.decimals(decimals: u8)`: Writes the number with so many decimals, as 2 for a price, and rounds to them what is typed.
- `.return_key(key: ReturnKey)`: Sets what the return key says, such as `ReturnKey::Send`.
- `.on_submit(handler: impl FnMut(V))`: Called with the number on the return key, if nothing is wrong with it.
- `.on_blur(handler: impl FnMut(V))`: Called with the number when the field is left, as to send it once and not at each digit.
- `.focused(focused: Signal<bool>)`: Binds whether the field is written in to a signal, both ways. Setting it opens the keyboard.
- `.disabled(disabled: ~bool)`: Shows its number and takes no other while `disabled` is true. The return key passes over it.
- `.error(error: ~text)`: Shows what is wrong with the number, while there is such a text. That it is none, or not in the range, the field tells by itself.
- `.required(form: Form)`: Has `form.check()` find the field wrong while it has no number in the range, also if it is empty.
- `.check(form: Form, problem_in: impl Fn(V) -> Option<text>)`: Shows what `problem_in` returns for the number, once the user left the field or `form.check()` was called, which also finds wrong what is not in the range.
- `masked_field(value: Signal<String>, mask: &str) -> TextField`: A field that puts signs between what is typed, as `(##) #####-####`: `#` is a digit, `A` a letter, which becomes a capital, `*` one of both, and `|` leads on to a longer mask. Its signal has only what was typed.
- `masked(text: &str, mask: &str) -> String`: Puts the signs of a mask between the letters of a text, as `masked_field` shows them: `masked("01310100", "#####-###")` is "01310-100".
- `form() -> Form`: Makes a `Form`, to give to the `check` of its fields.
- `struct Form`: The fields that one button sends or saves. Each has a `check`. `Copy`
- `.check() -> bool`: Returns whether nothing is wrong. Otherwise each field tells what is, and the first one that is wrong is written in.
- `switch(is_on: Signal<bool>) -> Switch`: A switch for a setting that changes at once.
- `struct Switch`
- `.label(label: impl Into<String>)`: Names the setting for assistive technologies.
- `.disabled(disabled: ~bool)`: Stays as it is while `disabled` is true.
- `.on_change(handler: impl FnMut(bool))`: Called after the user changes the switch.
- `checkbox(label: impl Into<String>, is_checked: Signal<bool>) -> Checkbox`: A checkbox, with a label that can be tapped too.
- `struct Checkbox`
- `.disabled(disabled: ~bool)`: Stays as it is while `disabled` is true.
- `radio_group<L: Into<String>>(selected: Signal<usize>, labels: impl IntoIterator<Item = L>) -> RadioGroup`: One choice among several, one below the other. `selected` is the index of the label.
- `struct RadioGroup`
- `.disabled(disabled: ~bool)`: Keeps the choice as it is while `disabled` is true.
- `segmented<L: Into<String>>(selected: Signal<usize>, labels: impl IntoIterator<Item = L>) -> Segmented`: One choice among a few, side by side. `selected` is the index of the label.
- `struct Segmented`
- `.disabled(disabled: ~bool)`: Keeps the choice as it is while `disabled` is true.
- `slider(value: Signal<f32>) -> Slider`: A slider for a value from 0 to 1, or in another `range`.
- `struct Slider`
- `.range(range: RangeInclusive<f32>)`
- `.step(step: f32)`: Rounds the value to multiples of `step` from the start of the range.
- `.label(label: impl Into<String>)`: Names the value for assistive technologies.
- `.disabled(disabled: ~bool)`: Stays where it is while `disabled` is true.
- `.on_release(handler: impl FnMut(f32))`: Called with the value when the user lets it go.
- `stepper<T: Number>(value: Signal<T>) -> Stepper<T>`: A number between two buttons, which take one from it and add one. It goes from 0 up, or in another `range`. A button that is held goes on.
- `struct Stepper`
- `.range(range: RangeInclusive<T>)`
- `.step(step: T)`: Sets how much a tap adds or takes.
- `.text(text_of: impl Fn(T) -> String)`: Shows the number in other words, as in `|weight| format!("{weight} kg")`.
- `.label(label: impl Into<String>)`: Names the number for assistive technologies.
- `.disabled(disabled: ~bool)`: Keeps the number as it is while `disabled` is true.
- `.on_change(handler: impl FnMut(T))`: Called after the user changes the number.
- `wheel(selected: Signal<usize>, count: usize, text_of: impl Fn(usize) -> String) -> Wheel`: One value among `count`, in a wheel that turns with the finger. `selected` is its index.
- `struct Wheel`
- `.label(label: impl Into<String>)`: Names the value for assistive technologies.
- `calendar(selected: Signal<Option<Date>>) -> Calendar`: A month with its days, to choose one. A swipe or the arrows change the month, and a tap on its name chooses another one or another year.
- `calendar_view(looks: impl Fn(Date) -> DayLook) -> Calendar`: A month that only shows something for each day, such as how much was done on it: what `looks` returns, which is called again when a signal changes that it read. No day is chosen in it.
- `struct Calendar`
- `.range(range: ~RangeInclusive<Date>)`: Allows only the days of a range. One that begins or ends today is given as a closure, which goes on with the clock: `calendar_view(looks).range(move || first..=Date::today())`.
- `.looks(looks: impl Fn(Date) -> DayLook)`: Shows more on each day of the range than its number, as `calendar_view` does: what is booked, what a day costs.
- `.month(month: Signal<Date>)`: Binds the month that is shown to a signal of a day in it, both ways, as to load what it shows.
- `struct DayLook`: What a day of a calendar shows beside its number. Its color is the accent of the theme, if it is given no other. `Clone + Default + PartialEq`
- `DayLook::plain()`: A day with its number alone.
- `DayLook::filled()`: A day on a disc. Its number is in a color that can be read on it.
- `DayLook::ring(part: f32)`: A day in a ring of which a part is drawn, from 0 to 1, as for how much was done on it.
- `.color(color: Rgba)`: Sets the color of the disc or the ring, and of the text on a day with neither.
- `.band(color: Rgba)`: Puts a band behind the day. It is one with that of the day before and the day after if they have the same color, as for a stay.
- `.dot(color: Rgba)`: Adds a dot under the number, as for an event. Three are shown at most.
- `.text(words: impl Words)`: Writes something short under the number, such as a price, in place of the dots.
- `.disabled()`: Shows the day as one that is not to be had, such as one that is booked. It cannot be chosen.
- `.label(label: impl Into<String>)`: Sets what a screen reader says after the date, which a test finds as the `value` of the day: "2 of 3 done". Without it that is the part of the ring and the text.
- `time_picker(selected: Signal<Time>) -> Element`: Wheels with the hours and minutes, and AM and PM where the user has them.
- `dialog(is_open: Signal<bool>, title: impl Into<String>) -> Dialog`: A dialog over the app while `is_open` is true. Any of its actions closes it, and a keyboard that it covered comes back. It can be anywhere in the tree, where it takes no space.
- `struct Dialog`
- `.message(message: impl Into<String>)`
- `.action(label: impl Into<String>, kind: ButtonKind, on_tap: impl FnMut())`: Adds a button. The last one is the one that is expected to be tapped.
- `sheet(is_open: Signal<bool>, content: impl Fn() -> Element) -> Sheet`: Content in a sheet over the app, while `is_open` is true. A drag, a tap outside and going back close it. It can be anywhere in the tree, where it takes no space.
- `struct Sheet`
- `.not_dismissible()`: Leaves closing the sheet to its content.
- `.edge_to_edge()`: Leaves the edges of the sheet to its content, for a list that goes on under them. What covers them is in `safe_area`.
- `.stops(parts: impl Into<Rc<[f32]>>)`: Sets the heights where the sheet rests, as parts of the window, from the lowest up. A drag takes it from one to another, also on a list inside. Without them it is as tall as its content.
- `.at_stop(stop: Signal<usize>)`: Ties the stop where the sheet rests, counted from 0, to a signal.
- `.look(look: SheetLook)`
- `.background(color: ~Rgba)`: Sets its color, which is that of the surfaces of the theme if this is not called.
- `.material(material: ~Material)`: Shows a material of the system behind it. Its color comes over that at its whole height, and is what shows where the system has no material.
- `struct SheetLook { scrim: Rgba, shadow: Option<Shadow>, radius: f32, bottom_radius: f32, margin: f32, top_margin: f32, has_handle: bool, recedes: bool }`: How a sheet looks, apart from what it is made of. `Copy + Default + PartialEq`
- `SheetLook::{FLOATING}`
- `menu(is_open: Signal<bool>, anchor: ElementRef) -> Menu`: A menu over the app while `is_open` is true, next to the element that `anchor` refers to. Any of its items closes it.
- `struct Menu`
- `.item(label: impl Into<String>, on_tap: impl FnMut())`
- `.item_with_icon(icon: Icon, label: impl Into<String>, on_tap: impl FnMut())`
- `.danger_item(label: impl Into<String>, on_tap: impl FnMut())`: Adds an item that deletes something, in the color for that.
- `.items(items: impl IntoIterator<Item = MenuItem>)`: Adds items made by `menu_item`, which can have an icon, a check, and be disabled.
- `.separator()`: Draws a line between the items before it and those after it.
- `menu_item(label: ~text, on_tap: impl FnMut()) -> MenuItem`: Something that a `menu` offers, with more to say of it than `Menu::item` takes.
- `struct MenuItem`: An item that is being described, for the `items` of a `menu`. `Clone`
- `.icon(icon: Icon)`: Shows an icon at the end of the item.
- `.danger()`: For an item that deletes something, in the color for that.
- `.checked(checked: ~bool)`: Shows a check before the item while `checked` is true, for the one that is chosen.
- `.disabled(disabled: ~bool)`: Takes no taps while `disabled` is true.
- `context_menu(content: impl Into<Element>) -> Menu`: Content with a menu that a long press opens, where the finger is. A screen reader offers the items by their names.
- `toast<T: Into<Toast> + Clone + PartialEq>(message: Signal<Option<T>>) -> Element`: Shows a message for a while each time `message` is set, and then clears it: a text, or a `Toast` with a button. A new one takes the place of the last. One `toast` in the app is enough, anywhere.
- `struct Toast`: What a toast says, and what it offers to do about it. `Clone + PartialEq`
- `Toast::new(text: impl Into<String>)`
- `.action(label: impl Into<String>, on_tap: impl FnOnce())`: Adds a button, such as one that takes back what was done. A tap on it closes the toast.
- `.duration(duration: Duration)`: Sets how long it stays, which is three seconds if not set, and six with an action. With an action it stays a minute at least while a screen reader is on, whose user has to get to the button first.
- `progress_bar(fraction: ~f32) -> Element`: A bar filled up to a fraction, from 0 to 1.
- `spinner() -> Element`: An arc that turns while something of unknown length goes on.
- `struct Theme { light: Colors, dark: Colors, radius: f32 }`: `Copy + Default + PartialEq`
- `.config() -> Config`: Returns a `Config` with the colors of the theme behind the app, and in the texts and icons that have none of their own.
- `struct Colors { background: Rgba, surface: Rgba, field: Rgba, border: Rgba, text: Rgba, muted_text: Rgba, accent: Rgba, on_accent: Rgba, danger: Rgba }`: The colors for one appearance. `Copy + Eq`
- `set_theme(theme: Theme)`: Changes the theme of every component. The mounted ones take its colors, and not its `radius`.
- `theme() -> Theme`: Returns the current theme. Reactive.
- `icons::{ADD, ARCHIVE, BACK, BELL, BOOK, BOOKMARK, CALENDAR, CAMERA, CARD, CART, CHART, CHAT, CHECK, CIRCLE, CIRCLE_CHECK, CLOCK, CLOSE, CLOUD, COPY, DELETE, DOWN, DOWNLOAD, EDIT, EYE, EYE_OFF, FILTER, FLAG, FOLDER, GLOBE, GRIP, HEART, HELP, HOME, INFO, LEFT, LINK, LIST, LOCK, MAIL, MAP, MENU, MICROPHONE, MINUS, MOON, MORE, MUSIC, NEXT, NOTE, PASTE, PAUSE, PEOPLE, PERSON, PHONE, PHOTO, PIN, PLAY, PREVIOUS, RAIN, REDO, REFRESH, REPLY, RIGHT, SEARCH, SEND, SETTINGS, SHARE, SIGN_OUT, SMILE, SORT, SOUND, SOUND_OFF, STAR, STOP, SUN, TAG, UNDO, UP, UPLOAD, WARNING}`: Icons that most apps need, in one style: lines of two points in a square of 24. Those that follow a
- `theme::colors() -> Colors`: Returns the colors of the theme for the current appearance. For a user who asked for more contrast, texts have at least 7:1 on the colors they are on, and borders 3:1, as WCAG has it. Reactive.
- `theme::background() -> Rgba`
- `theme::surface() -> Rgba`
- `theme::field() -> Rgba`
- `theme::border() -> Rgba`
- `theme::text() -> Rgba`
- `theme::muted_text() -> Rgba`
- `theme::accent() -> Rgba`
- `theme::on_accent() -> Rgba`
- `theme::danger() -> Rgba`

## system: Values on the disk, secrets, links, sharing, photos, files and the clipboard, in `aratu::system`, with the feature `system`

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

- `open_url(url: &str)`: Opens an address in the browser, or in the app that has its scheme.
- `async try_open_url(url: &str) -> bool`: Opens an address as `open_url` does, and returns whether an app took it.
- `can_open_url(url: &str) -> bool`: Returns whether an app opens an address. Phones only tell it of the web, and of the schemes that `opens` in `[package.metadata.aratu]` has.
- `async open_file(path: impl AsRef<Path>) -> bool`: Shows a file of the app as the phone does, such as a letter, a table or a film: in Quick Look on an iPhone, and in another app on Android and on a computer. Returns whether something shows it. A PDF can be in the app, by `pdf`.
- `share(text: &str)`: Lets the user send a text or a link to another app.
- `share_file(path: impl AsRef<Path>)`: Lets the user send a file to another app. Android only shares those in the directories of the app.
- `request_review()`: Asks the user to rate the app, at a moment when they are glad of it. Apple's systems show a dialog a few times a year at most, and do not tell. Android opens the page of the app in its store.
- `copy(text: &str)`: Puts a text on the clipboard.
- `copy_image(path: impl AsRef<Path>)`: Puts an image on the clipboard, from a file of the app.
- `async paste() -> Option<String>`: Returns the text on the clipboard, if there is one and the user allows it.
- `async save_to_photos(path: impl AsRef<Path>) -> bool`: Adds a photo or a video to those of the user, from its file. Returns whether it is there: an iPhone asks the user before the first one.
- `async pick_photos(limit: usize) -> Vec<PathBuf>`: Lets the user choose up to `limit` photos. They are copied to the cache directory.
- `appointments() -> Vec<Appointment>`: Returns the appointments that the user of a headless app kept, in order, for tests.
- `keep_appointments(are_kept: bool)`: Sets whether the user of a headless app keeps an appointment, for tests. At first they do.
- `struct Appointment`: An appointment for the calendar of the user. Nothing happens until `add`. `Clone + Eq`
- `Appointment::new(title: impl Into<String>, begins: Moment, ends: Moment)`
- `Appointment::on_days(title: impl Into<String>, first: Date, last: Date)`: For all of a day, or of the days until the last one.
- `.place(place: impl Into<String>)`
- `.notes(notes: impl Into<String>)`
- `async .add() -> bool`: Shows it in the calendar of the user, who may change it before they keep it. Returns `false` if they did not, which Android does not tell, or if nothing could show it, as on an iPhone before iOS 17.
- `is_kept_awake() -> bool`: Returns whether a headless app keeps the screen on, for tests.
- `keep_awake(when: ~bool)`: Keeps the screen on while `when` is true: `keep_awake(true)` for a recipe or a map, and `keep_awake(is_playing)` for a player. It ends with the screen or the element that calls it.
- `async pick_contact() -> Option<Contact>`: Lets the user choose one of their contacts, as `pick_contacts` does.
- `async pick_contacts() -> Vec<Contact>`: Lets the user choose contacts, which are all that the app gets of them, and asks for no permission. Android before version 17 gives one, with the phone number that is tapped.
- `pick_contacts_with(pick: impl Fn() -> Vec<Contact>)`: Chooses the contacts for the user of a headless app, for tests. Without it they choose nobody.
- `struct Contact { name: String, phones: Vec<String>, emails: Vec<String> }`: Somebody that the user chose, as their contacts have them. `Clone + Default + Eq + Serialize`
- `leave_crash(place: Option<&str>)`: Has the phone of a headless app say at the next start that the app broke, for tests: at a place in the code such as `src/boats.rs:12:5`, or by something else than a panic. `app.relaunch(run)` is that start.
- `on_crash<F: Future<Output = bool>>(tell: impl FnOnce(Crash) -> F)`: Gives `tell` what broke the app the last time, at each start until it returns `true`, as when a server has it. It belongs in `run`, before `aratu::run`: an app that broke as it opened waits there for `tell`, for 3 s at most.
- `struct Crash { at: Moment, after: Option<Duration>, version: String, system: String, place: Option<String>, said: Option<String>, calls: String }`: What broke the app. Nothing of its user is in it, so `crash.to_string()` can go to a server, and `aratu symbolicate` puts the names of the functions into that text. `Clone + Eq + Display + Serialize`
- `cache_directory() -> PathBuf`: Returns the directory for files that the system may delete when it needs space.
- `data_directory() -> PathBuf`: Returns the directory for the files of the app, which backups include.
- `local_directory() -> PathBuf`: Returns the directory for files of this device alone: no backup has them, and the system does not delete them. For what can be fetched again, such as a film to watch without a network.
- `async pick_file(kinds: &[&str]) -> Option<PathBuf>`: Lets the user pick a file, as `pick_files` does.
- `async pick_files(kinds: &[&str]) -> Vec<PathBuf>`: Lets the user pick files, from the phone or a cloud, of any kind or of some: `"pdf"`, `"image/*"`. They are copied to the cache directory, each under its own name.
- `async save_file(path: impl AsRef<Path>) -> bool`: Lets the user keep a copy of a file of the app where they choose, by its name or another one. Returns whether they did.
- `async load_framework(name: &str) -> Result<()>`: Loads one of the `frameworks` of `[package.metadata.aratu.ios]` beside the app, once that is `settled`: one at a time, in the order in which they are asked for. In a test and on other systems there is none to load.
- `async load_framework_now(name: &str) -> Result<()>`: Loads a framework at once, for what the user asks for before the app is at rest, such as a chat. Who waits for it with `load_framework` has it too, and goes on first. It may take a second: show that it is coming.
- `open_settings()`: Shows the page of the app in the settings, where the user can change its permissions.
- `enum Permission { Undecided, Granted, Denied }`: Whether the user lets the app use a service. `Copy + Default + Eq + Serialize`
- `.is_granted() -> bool`
- `persisted<T: Serialize + DeserializeOwned>(key: &str, initial: T) -> Signal<T>`: A signal kept on the disk, 0.2 s after a change and as the app is left. One key is one signal. If what is there is no `T`, it is `initial`: a field that is new in `T` needs `#[serde(default)]`.
- `secret(key: &str) -> Signal<Option<String>>`: A signal whose value is kept in the keychain or key store of this phone, for tokens and passwords, and gets to no other one. The same key gives the same signal everywhere. Setting `None` deletes the value.
- `on_storage_error(handler: impl FnMut(&StorageError))`: Calls `handler` when the phone does not keep a `secret` or a `persisted` value, or does not give it back, until its scope ends. It is told once, until it works again. In `run`, it hears of the work of `on_refresh` too.
- `struct StorageError { kind: StorageErrorKind, key: String, reason: String }`: Why the phone does not keep a value, or does not give it back. No part of the value is in it, so `error.to_string()` can go to a server. `Clone + Eq + Display + Serialize`
- `enum StorageErrorKind { SecretNotKept, SecretNotRead, ValueNotKept, ValueNotRead }`: What went wrong with a value that an app keeps on the phone. `Copy + Ord + Serialize`
- `open_files_with(is_shown: impl Fn(&str) -> bool)`: Decides by its name whether the phone of a headless app shows a file of `open_file`, for tests. Without it, it shows all.
- `opened_files() -> Vec<PathBuf>`: Returns the files that a headless app opened by `open_file`, in order, for tests.
- `pick_files_with(pick: impl Fn(&[&str]) -> Vec<PathBuf>)`: Picks the files for the user of a headless app, for tests: gets the kinds that the app asks for, and returns files, of which the app gets copies. Without it the user picks none.
- `save_files_with(is_saved: impl Fn(&str) -> bool)`: Decides by its name whether the user of a headless app keeps a file of `save_file`, for tests. Without it they keep all.
- `saved_files() -> Vec<PathBuf>`: Returns the files that the user of a headless app kept, in order, for tests.
- `saved_photos() -> Vec<PathBuf>`: Returns the photos and the videos that a headless app added to those of the user, in order, for tests. `answer_requests_with` says whether the user lets it.
- `answer_requests_with(answer: Permission)`: Sets how the user answers when a headless app requests a permission, for tests: `Denied` at first. An answer stays, as on a phone, until the app comes back from `open_settings`.
- `copied() -> Option<String>`: Returns the text on the clipboard of a headless app, for tests. A test puts one there with `copy`, as another app would.
- `copied_image() -> Option<PathBuf>`: Returns the file whose image is on the clipboard of a headless app, for tests.
- `open_urls_with(is_taken: impl Fn(&str) -> bool)`: Decides which addresses another app opens for a headless app, for tests. Without it only those of the web are opened.
- `opened() -> Vec<String>`: Returns the addresses that a headless app opened in another app, in order, for tests. The page of `open_settings` is `app-settings:`.
- `pick_photos_with(pick: impl Fn(usize) -> Vec<PathBuf>)`: Picks the photos for the user of a headless app, for tests: gets the limit and returns files, of which the app gets copies. Without it the user picks none.
- `refuse_storage(is_refused: bool)`: Has the phone of a headless app refuse to keep a `secret` and a `persisted` value, and to give them back, for tests, until it is called with `false`: as one with a full disk, or that was not unlocked since it started.
- `reviews_requested() -> usize`: Returns how many times a headless app asked for a rating, for tests.
- `shared() -> Vec<Shared>`: Returns the texts and the files that a headless app shared, in order, for tests.
- `enum Shared { Text(String), File(PathBuf) }`: A text or a file that a headless app shared. `Clone + Eq`
- `sound_session::set_played(is_played: bool) -> bool`: Lets the app be heard in place of other apps, or gives that back. Returns whether it is heard.
- `sound_session::is_played() -> bool`
- `sound_session::be_heard_beside_others()`: Lets short sounds be heard with the music of other apps, if nothing else was chosen yet.
- `sound_session::forget()`: Begins anew after the system's server of sound did, which has forgotten all.

## notifications: Notifications that the app shows, in `aratu::notifications`, with the feature `notifications`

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

- `struct Notification`: A notification that is being described. Nothing happens until one of the `show` methods. `Clone + Eq`
- `Notification::new(title: impl Into<String>)`
- `.body(body: impl Into<String>)`
- `.link(link: impl Into<String>)`: Opens the app with this link when the notification is tapped. `on_link` gets it.
- `.id(id: impl Into<String>)`: Identifies the notification for `cancel`. It replaces another one with the same `id`.
- `.show()`: Shows the notification now, also when the app is open.
- `.show_after(delay: Duration)`: Shows the notification after a delay, even if the app is closed by then. Android can take some minutes more.
- `.show_at(day: Date, time: Time)`: Shows the notification on a day, when the clock of the user has this time, also after a journey. One that has passed is not shown.
- `.show_every(weekdays: impl IntoIterator<Item = u8>, time: Time)`: Shows the notification at a time of these days of each week, where Monday is 0, until it is cancelled: `0..7` is each day. An iPhone keeps 64 at most, and each of the days counts.
- `permission() -> Permission`: Returns whether the user lets the app show notifications. Reactive: it follows the settings.
- `async request_permission() -> Permission`: Asks the user to allow notifications, if that is undecided.
- `cancel(id: &str)`: Removes a notification, shown or waiting for its time.
- `dismiss_all()`: Removes all notifications of the app that are shown, also those from its server. Those that wait for their time still come.
- `set_badge(count: u32)`: Sets the number on the icon of the app, on an iPhone and a Mac, where 0 is none. Android has a dot there while a notification is shown.
- `enum Permission { Undecided, Granted, Denied }`: Whether the user lets the app use a service. `Copy + Default + Eq + Serialize`
- `.is_granted() -> bool`
- `badge() -> u32`: Returns the number on the icon of a headless app, for tests.
- `notified() -> Vec<Notified>`: Returns the notifications of a headless app, shown or waiting for their time, for tests. As on a phone there are none without the permission: the app requests it, and `answer_requests_with` answers.
- `struct Notified { id: String, title: String, body: String, link: Option<String>, waits: Duration, weekdays: Vec<u8> }`: A notification of a headless app. It still `waits` this long to be shown, which is zero once it is. One that comes back does so on its `weekdays`. `Clone + Eq`

## push: Notifications that a server sends, in `aratu::push`, with the feature `push`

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

- `struct Message { id: String, title: String, body: String, link: Option<String>, data: BTreeMap<String, String> }`: What a server sent while the app was open. One without a `title` is only for the app. `Clone + Default + Eq + Serialize`
- `on_message(handler: impl FnMut(&Message) -> bool)`: Calls `handler` with each message that comes while the app is open, until its scope ends. The user sees the notification if it returns `true`, and always if the app is out of sight.
- `token() -> Option<Token>`: Returns where the server of the app sends to reach it on this phone, once the system has told it. The first call asks for it. It is a signal: give it to the server in an effect, as it changes at times.
- `receive(message: Message)`: Sends a message to a headless app, as its server does, for tests. What the user sees of it is in `notified()`, of `notifications`, if they allowed that.
- `set_token(token: Option<Token>)`: Sets what `token` returns in a headless app, for tests. It is `None` at first.
- `enum Service { Apple, AppleSandbox, Firebase }`: Who brings what the server of an app sends to a phone. `Copy + Eq + Hash + Serialize`
- `struct Token { service: Service, value: String }`: The address of the app on this phone, for its server to send to. `Clone + Eq + Hash + Serialize`

## refresh: What the app does while nobody sees it, in `aratu::refresh`, with the feature `refresh`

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

- `struct Wake { data: BTreeMap<String, String> }`: Why the system woke the app. `data` is what a server put into a message without a title, and empty when the time had come. `Clone + Default + Eq + Serialize`
- `on_refresh<F: Future<Output = ()>>(work: impl Fn(Wake) -> F)`: Sets what the app does when the system wakes it, with no screen and in less than 25 seconds. It belongs in `run`, before `aratu::run`: nothing after that is done then.
- `refresh_every(interval: Duration)`: Has the system wake the app about this often, a quarter of an hour at least, until `stop_refreshing`. It decides when, by the battery and by how often the app is used.
- `stop_refreshing()`: Has the system no longer wake the app now and then. A server still can.
- `refreshes_every() -> Option<Duration>`: Returns how often a headless app asked to be woken, for tests.
- `wake<const N: usize>(app: &mut Headless, run: impl FnOnce() -> Result<(), Error>, data: [(&str, &str); N])`: Closes a headless app and wakes it by its `run`, for tests: `wake(&mut app, run, [("chat", "7")])`, or with `[]` as its time had come. It returns when the work is done, and `app.relaunch(run)` opens the app again.

## widgets: What the app shows on the home screen of a phone, in `aratu::widgets`, with the feature `widgets`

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

- `get<T: DeserializeOwned>(name: &str) -> Option<T>`: Returns what the app gave last under this name, or `None` before that. A field that is new in `T` needs `#[serde(default)]`.
- `put<T: Serialize + ?Sized>(name: &str, value: &T)`: Gives the widgets something to show, under a name that `get` finds it by, and has the phone draw them again if it is another one than before. A push message or a `refresh` can do that while the app is closed.
- `shown(look: fn() -> Config, widget: Describe, size: Size) -> Headless`: Shows a widget in a test in place of the app, as large as on an iPhone 16 and with what the app gave it: `shown(look, tide, Size::Medium).read()`.
- `link(link: impl Into<String>, element: impl Into<Element>) -> Element`: Opens the app by one of its links when this part of a widget is tapped. Android has that since version 12, and opens the link of the whole widget before.
- `struct Place`: The place of a widget on the home screen. The clocks of the app, as `local_time` and `Moment::now`, stand at the time at which the widget is seen, which may be later.
- `.size() -> Size`
- `.room() -> [f32; 2]`: Returns the width and the height, in points, which are others on each phone.
- `.background(color: Rgba)`: Sets the color behind all of it, which is that of the window of the app without this. An iPhone leaves it out where its user has the home screen tinted or clear.
- `.opens(link: impl Into<String>)`: Opens the app by one of its links when the widget is tapped, as `my-app://tides/today`. `link` is for a part.
- `.changes_at(moment: Moment)`: Has it described again for this moment, as for when the next tide comes. The phone may be some minutes late.
- `enum Size { Small, Medium, Large }`: How large a widget is, by the choice of its user: a square, one twice as wide, or a square of four. `Copy + Eq`

## updates: What changed in the code of the app, without a store, in `aratu::updates`, with the feature `updates`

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

- `enum Error { NotForThisApp, Network(aratu_ui::net::Error), NotSigned, Disk(String) }`: Why the app does not know whether there is something new. `Clone + Eq + Display + Serialize`
- `running() -> Option<u32>`: Returns the number of the update that the app runs with. It is `None` for the app as the store gave it out.
- `waiting() -> Option<u32>`: Returns the number of the update that the app has from its next start, once it is there. Reactive.
- `apply_now() -> bool`: Has the app begin again now with the update that waits, on the screen that it shows. Returns whether it does: one that changes more than the app itself, such as Aratu, waits for the next start.
- `async look() -> Result<Option<u32>, Error>`: Looks for an update now. An app does so by itself after it opened, and when somebody comes back to it.
- `take_early(is_early: bool)`: Has this phone take an update before others do, also one that is given to nobody yet, with `--share 0`. It is for who tries them first, and stays until it is `false`.
- `arrive(number: u32)`: Has an update wait for the next start of a headless app, for tests.
- `run_with(number: Option<u32>)`: Has a headless app run with an update, for tests.

## camera: Photos and a live preview, in `aratu::camera`, with the feature `camera`

`open_camera().await` is the camera of the system, for one photo. Android may end the app while that is open, so ask in
a `resumable`: `aratu docs async`. `Camera` is a live one in a screen of yours, and needs `request_permission` first.
With the feature `codes` it reads QR codes and bar codes, by `on_code`. A test has no camera: it takes photos by
`take_photos_with`, and holds a code before it by `show_code`.

- `enum Error { Closed, Failed }`: Why there is no photo. `Copy + Eq`
- `enum Facing { Back, Front }`: `Copy + Default + Eq`
- `permission() -> Permission`: Returns whether the user lets the app use the camera. Reactive: it follows the settings.
- `async request_permission() -> Permission`: Asks the user to allow the camera, if that is undecided.
- `async open_camera() -> Option<PathBuf>`: Opens the camera of the system, and returns the photo that the user takes, in the cache directory. Desktops have none.
- `struct Camera`: A camera with a live preview, which is open while its element is on the screen. It needs the permission, and lives as long as the scope that created it. `Copy`
- `.on_code(kinds: impl IntoIterator<Item = CodeKind>, heard: impl FnMut(Code))`: Calls `heard` with each code of these kinds that comes into view, and once more only after it was gone for a while. For a screen that scans, ask for the kinds that it takes and no others.
- `Camera::new(facing: Facing)`
- `.element() -> Element`: Returns the element with the preview, which covers it. Mount only one at a time.
- `async .take_photo() -> Result<PathBuf, Error>`: Takes a photo of what the preview shows, and writes it in the cache directory.
- `.facing() -> Facing`
- `.set_facing(facing: Facing)`
- `.is_torch_on() -> bool`
- `.set_torch(is_on: bool)`: Lights the flash all the time, on cameras that have one.
- `enum Permission { Undecided, Granted, Denied }`: Whether the user lets the app use a service. `Copy + Default + Eq + Serialize`
- `.is_granted() -> bool`
- `show_code(code: Code)`: Holds a code before the camera that is on the screen of a headless app, for tests. One that does not look for its kind says nothing.
- `take_photos_with(take: impl Fn() -> Option<PathBuf>)`: Takes the photos of a headless app, for tests: returns a file, of which the app gets a copy, or `None` for a user who leaves the camera. Without it there is no photo.

## codes: QR codes and bar codes, shown and read, in `aratu::codes`, with the feature `codes`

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

- `enum CodeKind { Qr, Ean13, Ean8, Code128, Itf }`: `Copy + Eq + Hash`
- `struct Code { kind: CodeKind, text: String }`: `Clone + Eq + Hash`
- `Code::new(kind: CodeKind, text: impl Into<String>)`
- `read_codes(image: &Image, kinds: &[CodeKind]) -> Vec<Code>`: Returns the codes of these kinds in an image, each once. They may be turned, seen from the side and in a shadow. A photo takes a while to decode, so do both in `background`.
- `bars(kind: CodeKind, text: &str) -> Option<Vec<bool>>`: Returns the bars of a text from left to right: `true` for each module that is dark. A margin of ten modules belongs on both sides. `None` for what the kind cannot say, and for a wrong check digit.
- `bar_code(kind: CodeKind, text: ~text) -> Element`: A text as bars, black on white also in the dark. They fill the height that they are given. It is white if the text is none that its kind can say, as an `Ean13` with a wrong last digit.
- `qr_code(text: ~text) -> Element`: A square with the QR code of a text or an address, black on white also in the dark, as it has to be read. It has the width that it is given, with the margin that belongs around it, and is white if the text is too long for a code.
- `struct QrGrid`: A QR code as its modules, for what draws one by itself. An app shows it with `qr_code`. `Clone + Eq`
- `QrGrid::new(text: &str) -> Option<Self>`: Returns the code of a text or an address. It is read with 15% of it covered, and with up to 30% where that takes no larger code. `None` for more than 2,331 bytes.
- `.size() -> usize`: Returns how many modules are across and down, without the margin of four that belongs around them.
- `.is_dark([x, y]: [usize; 2]) -> bool`: Returns whether a module is dark, counted from the left and from the top.

## location: Where the phone is, and how far one place is from another, in `aratu::location`, with the feature `location`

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

- `enum Error { NotFound, NotAllowed, TurnedOff }`: Why it is not known where the phone is. `Copy + Eq + Serialize`
- `permission() -> Permission`: Returns whether the user lets the app know where the phone is. Reactive: it follows the settings.
- `async request_permission() -> Permission`: Asks the user to let the app know where the phone is, if that is undecided. They may choose to only tell the part of the town.
- `async find(accuracy: Accuracy) -> Result<Position, Error>`: Finds out where the phone is. It needs the permission. The longer it takes, the less exact it may be, and after half a minute it is `NotFound`.
- `follow(accuracy: Accuracy) -> Memo<Result<Position, Error>>`: Follows where the phone is until the scope that called it ends, and pauses while the app is out of sight. It begins once there is the permission, and is `NotFound` at first.
- `struct Place { latitude: f64, longitude: f64 }`: A place on the earth, in degrees: less than zero is south or west. `Copy + PartialEq + Serialize`
- `Place::new(latitude: f64, longitude: f64)`
- `.distance_to(other: Self) -> f64`: Returns how many meters it is to another place, in a straight line over the ground.
- `enum Permission { Undecided, Granted, Denied }`: Whether the user lets the app use a service. `Copy + Default + Eq + Serialize`
- `.is_granted() -> bool`
- `enum Accuracy { Rough, Exact }`: How exact a place has to be. What is more exact takes longer to find, and more of the battery. `Copy + Eq`
- `struct Position { place: Place, accuracy: f64, altitude: Option<f64>, speed: Option<f64>, course: Option<f64>, time: Moment }`: Where the phone was at a moment. `Copy + PartialEq + Serialize`
- `Position::at(place: Place)`: A position of now that is 5 meters off, for tests.
- `set_position(position: Result<Position, Error>)`: Moves the phone of a headless app, for tests, as in `set_position(Ok(Position::at(harbor)))`. At first it is `NotFound`.

## maps: A map of tiles, with pins, ways and zones, in `aratu::maps`, with the feature `maps`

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

- `struct Map`
- `.pin(place: ~Place, pin: Element)`: Puts an element at a place, or at one that a signal changes. It has the place in its middle, and `.slide([0.0, -0.5])` has it stand there. It is as large at any zoom, and over what came before.
- `.pins<T: Clone + PartialEq, K: Hash>(items: ~Vec<T>, key: impl Fn(&T) -> K, place: impl Fn(&T) -> Place, pin: impl Fn(Signal<T>) -> Element)`: Puts an element at the place of each item, those in the south over those in the north. Only the ones near what is seen are made, so there may be thousands. The key is as in `each`.
- `.in_clusters(cluster: impl Fn(usize) -> Element)`: Has one element stand for the last `pins` where they would lie on each other: it is made of how many there are, and a tap on it goes to where they are apart.
- `.line(places: ~Vec<Place>, stroke: Stroke, color: ~Rgba)`: Draws a line from place to place, as a way or a border. It is as wide at any zoom, and under the pins.
- `.area(places: ~Vec<Place>, color: ~Rgba)`: Fills what is inside of a line from place to place and back to the first, as a zone. A `line` around the same places is its border.
- `.on_tap(tap: impl FnMut(Place))`: Called with the place that is tapped. A pin with an `on_tap` keeps its taps, and of two quick ones, which zoom, only the first is told.
- `.on_long_press(press: impl FnMut(Place))`: Called with a place on which a finger was held, as to put a pin there.
- `.here(here: impl Fn() -> Option<(Place, f64)>)`: Shows where the user is, once that is known: the place, and how many meters it may be off, as `follow` of `location` tells both.
- `map(tiles: Tiles, camera: MapCamera) -> Map`: A map, which a finger drags and throws, two zoom and turn, and two quick taps bring nearer. It fills the element that it is in.
- `struct Bounds { south_west: Place, north_east: Place }`: A box on the earth, by two of its corners. Its west is east of its east if it goes over the date line. `Copy + PartialEq + Serialize`
- `Bounds::new(south_west: Place, north_east: Place)`
- `Bounds::around(places: impl IntoIterator<Item = Place>) -> Option<Self>`: Returns the smallest box with all of some places in it, or `None` if there are none.
- `.contains(place: Place) -> bool`: Returns whether a place is in it or on its edge.
- `.center() -> Place`: Returns the place in the middle of it.
- `struct Place { latitude: f64, longitude: f64 }`: A place on the earth, in degrees: less than zero is south or west. `Copy + PartialEq + Serialize`
- `Place::new(latitude: f64, longitude: f64)`
- `.distance_to(other: Self) -> f64`: Returns how many meters it is to another place, in a straight line over the ground.
- `struct MapCamera`: Where a map looks: the place in its middle, how near that is, and which way is up. It is the same for all who have a copy. `Copy`
- `MapCamera::new(place: Place, zoom: f64)`: Looks at a place from a zoom: from 4 a country is seen, from 11 a city, and from 16 a street. Make it while the screen is described, as a signal.
- `.place() -> Place`: Returns the place in the middle of the map. Reactive, as are the zoom, the bearing and the bounds.
- `.zoom() -> f64`: Returns how near it is: each one more is twice as near.
- `.bearing() -> f64`: Returns which way is up, in degrees clockwise from the north.
- `.bounds() -> Bounds`: Returns the box around all that is seen.
- `.set(place: Place, zoom: f64)`: Looks at another place at once.
- `.go_to(place: Place, zoom: f64)`: Goes to another place. If that is far away, the way there shows both.
- `.turn_to(bearing: f64)`: Turns the map until a direction is up, in degrees clockwise from the north: 0 for a compass that is tapped.
- `.show(places: impl IntoIterator<Item = Place>, room: Insets)`: Goes to where all of some places are seen, with room at the sides, as for what lies over the map. It is there at once while the map is not on the screen yet.
- `.place_at(point: [f32; 2]) -> Place`: Returns the place that is at a point of the map, from its top left corner.
- `.point_of(place: Place) -> [f32; 2]`: Returns where a place is on the map, from its top left corner. Reactive.
- `open_in_maps(place: Place, name: &str)`: Shows a place in the app for maps of the phone, with a name.
- `open_way_to(place: Place)`: Shows the way to a place, from where the user is, in the app for maps of the phone.
- `struct Tile { z: u8, x: u32, y: u32 }`: One of the images of a map: at the zoom `z` there are 2 to the `z` of them from west to east, by `x`, and as many from north to south, by `y`. `Copy + Eq + Hash`
- `struct Tiles`: The images that a map is made of, from a server, the disk or the app itself. `Clone`
- `Tiles::new(image: impl Fn(Tile) -> ImageSource)`: Tiles whose image is what a function returns, which may read signals, such as whether it is dark.
- `Tiles::url(address: &str)`: Tiles of a server, by an address with `{z}`, `{x}` and `{y}` in it. Whoever makes the map says what has to be in it more, such as a key, and what `credit` they ask for.
- `.side(points: f32)`: Sets how many points wide a tile is shown: 256 by default, also for one that has 512 pixels, which is sharp on a phone then.
- `.zooms(zooms: RangeInclusive<u8>)`: Sets for which zooms there are tiles, 0 to 19 by default. A map goes two farther with the last ones.
- `.credit(words: impl Into<String>)`: Writes who made the map in its corner, which most of them ask for.

## charts: Charts of lines, areas, bars and parts, in `aratu::charts`, with the feature `charts`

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

- `chart<T, A: Along>(items: ~Vec<T>, along: impl Fn(&T) -> A) -> Chart<T>`: A chart of items, by where each is from one side to the other: its day, its moment, a number or its name. What it shows of them is `line`, `area` or `bars`.
- `struct Chart`
- `.line<V: Measured>(name: impl Into<String>, value: impl Fn(&T) -> V)`: A line through a value of each item, with its name. It ends where a value is missing, and begins again after it.
- `.area<V: Measured>(name: impl Into<String>, value: impl Fn(&T) -> V)`: A line that is filled down to zero.
- `.bars<V: Measured>(name: impl Into<String>, value: impl Fn(&T) -> V)`: A bar for each item. Those of one day or one name are one bar, which is as high as all of them, so that `|item| item.date.start_of_month()` in `chart` has a bar for each month.
- `.color(color: ~Rgba)`: Paints the last line, area or bars in another color than the next of the eight.
- `.stacked()`: Puts the bars, and the areas, on each other instead of side by side.
- `.smooth()`: Draws a smooth line from value to value, which goes no higher and no lower than they are.
- `.level(name: impl Into<String>, value: ~f32)`: A line across the chart at a value that has a name, such as a goal or a mean.
- `.written_as(write: impl Fn(f64) -> String)`: Writes the values in another way than as numbers: `.written_as(|value| money(value, "BRL"))`.
- `.visible(items: usize)`: Shows so many items at a time, the last ones first. A finger drags the others in and two of them zoom, and it reads where it is held or taps.
- `.selected(item: Signal<Option<usize>>)`: Tells a signal which of the items a finger reads, for the page to show it. The chart marks it, also if the app sets it, and shows no bubble.
- `.label(label: ~text)`: Names the chart for assistive technologies. Without it the names of what it shows are its name.
- `.height(points: f32)`: Sets the height in points. Without this it is 220, and more for a user who has large letters.
- `bar_list<T, N: Into<String>, V: Measured>(items: ~Vec<T>, part: impl Fn(&T) -> (N, V)) -> Parts<T>`: A bar that lies for each of the names, with its amount. It is for names that are long, or more than have room under `bars`.
- `donut_chart<T, N: Into<String>, V: Measured>(items: ~Vec<T>, part: impl Fn(&T) -> (N, V)) -> Parts<T>`: A ring of parts, with their names, amounts and percentages under it, or beside it where there is room. Those with one name are one part, and more than eight are seven and the rest.
- `share_bar<T, N: Into<String>, V: Measured>(items: ~Vec<T>, part: impl Fn(&T) -> (N, V)) -> Parts<T>`: One bar of parts, with their names, amounts and percentages under it: what a phone's storage is full of.
- `struct Parts`
- `.color(color: impl Fn(&T) -> Rgba)`: Gives each part a color of its own, instead of the next of the eight.
- `.written_as(write: impl Fn(f64) -> String)`: Writes the amounts in another way than as numbers: `.written_as(|value| money(value, "BRL"))`.
- `.selected(item: Signal<Option<usize>>)`: Tells a signal which of the items a finger tapped, for the page to show it. A second tap ends it.
- `.middle(element: impl Into<Element>)`: Puts an element in the middle of a `donut_chart`, instead of the sum or the part that is tapped.
- `sparkline<V: Measured + Clone>(values: ~Vec<V>) -> Sparkline`: A small line of values with a dot at the last, for a row of a list or beside a number. It goes from their lowest to their highest, and is hidden from assistive technologies without a `label`.
- `struct Sparkline`
- `.color(color: ~Rgba)`: Draws it in another color than the accent of the theme, as in red where it falls.
- `.label(label: ~text)`: Names it for assistive technologies, which then say its highest, its lowest and its last value.

## lottie: Animations of Lottie files, in `aratu::lottie`, with the feature `lottie`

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

- `lottie(source: ~LottieSource) -> Lottie`: Plays a Lottie file once, when it comes into view. It has the size that the file says, but is never wider than the space that it is given.
- `struct Lottie`: An animation of a Lottie file. It becomes an element when it is added to a parent.
- `.looping()`: Plays it in a loop.
- `.speed(times: f32)`: Sets the speed: 2.0 is twice as fast, and -1.0 plays it backwards.
- `.between(from: impl Into<String>, to: impl Into<String>)`: Plays only from the start of one marker of the file to the end of another, by their names. Both may be the same marker.
- `.playing(playing: ~bool)`: Pauses it while this is `false`. Then it goes on, or starts again if it had ended.
- `.progress(part: ~f32)`: Follows a value instead of the time: 0.0 is the start and 1.0 the end, as for a scroll or a drag.
- `.color(name: impl Into<String>, color: ~Rgba)`: Replaces the color of a layer, a group, a fill or a stroke, by its name in the file. Names around it tell it apart from others, as `Boat/Hull/Fill 1`. `theme::accent` makes it follow the theme.
- `.fit(fit: Fit)`: Sets how it fills a box with another aspect ratio. By default all of it is visible.
- `.size(width: f32, height: f32)`
- `.width(points: f32)`: Sets the width in points. Without a `height`, the aspect ratio of the file sets that.
- `.height(points: f32)`: Sets the height in points. Without a `width`, the aspect ratio of the file sets that.
- `.label(label: ~text)`: Describes it for screen readers, which skip it without a label.
- `.on_end(over: impl FnMut())`: Calls `over` whenever it has played to its end. With `looping` or `progress` that never happens.
- `enum Error { NoJson, Archive, Missing(&'static str), TooLarge, Unreachable(String) }`: Why a file cannot be shown. `Clone + Eq`
- `struct LottieFile`: A Lottie file that has been read, to look into it before it is shown, or in a test. `Clone + Eq`
- `LottieFile::read(file: impl AsRef<[u8]>) -> Result<Self, Error>`: Reads a file, which is JSON. A large one takes a millisecond or more, so read it in `background`.
- `.size() -> [f32; 2]`: Its width and height, in points.
- `.seconds() -> f32`: How long it plays at normal speed.
- `.markers() -> Vec<&str>`: The names of its markers, for `between`.
- `.names() -> Vec<&str>`: The names of its layers, groups, fills and strokes, for `color`.
- `.paths() -> Vec<String>`: The names with those around them, from the outside in, for a `color` of one shape among others of its name: `Boat/Hull/Fill 1`.
- `.not_drawn() -> &[String]`: What it contains that is not drawn, such as an expression or an effect, and in which layer. For a test: `assert!(file.not_drawn().is_empty())`.
- `struct LottieSource`: Where a Lottie file comes from: its JSON, by `include_bytes!` or in an `Arc<[u8]>`, a `LottieFile`, or a server. `Clone + Eq`
- `LottieSource::url(address: impl Into<Arc<str>>)`: A file on a server, downloaded over HTTP and kept in the cache of the system.

## writing: Texts with styles, and the field in which they are written, in `aratu::writing`, with the feature `writing`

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

- `rich_area(editor: Editor) -> Element`: A field of several lines for a text with styles. It takes the style properties of `text`, and those of a `text_area`, such as `placeholder`, `focused` and `max_lines`.
- `format_bar(editor: Editor) -> Element`: A bar of buttons for what is written in a `rich_area`: headings, bold and other letters, lists, and steps back. As the `footer` of a `page` it stands over the keyboard. Its children come after them.
- `struct Editor`: A text that is being written, with what is selected in it. The same one is for the `rich_area` that shows it and for its `format_bar`, or the buttons of the app that change it. `Copy`
- `Editor::new(text: impl Into<RichText>)`: Begins with a text, or with Markdown in a `RichText::from_markdown`.
- `Editor::of(text: Signal<RichText>)`: Edits the text of a signal, such as a `persisted` one.
- `.text() -> RichText`: Returns the text. Reactive.
- `.set_text(text: impl Into<RichText>)`: Puts another text there, with the caret at its end and nothing to undo.
- `.selection() -> Range<usize>`: Returns what is selected, in bytes of `text().plain()`. Reactive.
- `.has(mark: &Mark) -> bool`: Returns whether what is selected has a style, or what is typed next. Reactive.
- `.toggle(mark: &Mark)`: Gives a style to what is selected, or takes it if all of it has it. With nothing selected, what is typed next has it.
- `.link() -> Option<String>`: Returns the address of the link that what is selected begins in, or that the caret is in. Reactive.
- `.line() -> LineKind`: Returns what the first line of what is selected is. Reactive.
- `.toggle_line(kind: LineKind)`: Makes the lines of what is selected headings, items or quotes, or plain ones if they are that.
- `.set_line(kind: LineKind)`: Makes the lines of what is selected this.
- `.indent()`: Puts the items that are selected a level deeper, in the one before them.
- `.outdent()`: Takes the items that are selected a level out.
- `.insert(text: impl Into<RichText>)`: Puts a text in the place of what is selected, and the caret after it.
- `.typed_after(sign: char) -> Option<String>`: Returns what was typed after a sign, up to the caret, as `an` after `@an`. Reactive.
- `.mention(sign: char, name: &str, id: &str)`: Puts what stands for something in the place of the sign and of what was typed after it, as the name of a person for `@an`. It is one letter to the caret, and goes with one press.
- `.can_undo() -> bool`: Returns whether there is something to undo. Reactive.
- `.can_redo() -> bool`: Returns whether there is something that was undone. Reactive.
- `.undo()`
- `.redo()`
- `enum LineKind { Plain, Heading(u8), Bullet, Number, Check(bool), Quote, Code }`: What a line is. `Copy + Default + Eq`
- `.is_item() -> bool`: Whether the line is an item of a list.
- `enum Mark { Bold, Italic, Underline, Strike, Code, Highlight, Link(Rc<str>) }`: A style of letters. `Clone + Eq`
- `Mark::link(address: &str)`: A link to this address.
- `struct RichText`: A text with words in bold, headings, lists and links. A place in it is a byte of `plain()`, where each line but the last ends with `\n`. A clone shares the lines. `Clone + Default + PartialEq + Serialize`
- `RichText::from_html(page: &str)`: Reads HTML, as of a mail or of what somebody copies: its paragraphs, headings, lists, quotes, links and what is bold, italic or struck. What else a page has, as its colors, is left out.
- `.to_html() -> String`: Writes it as HTML, for a mail or a site. `from_html` reads it as it was. A link that would run a script is only its words.
- `.to_markdown() -> String`: Writes it as Markdown, with `<u>` for a line under letters, which Markdown has no sign for. `from_markdown` reads it as it was.
- `RichText::from_markdown(text: &str)`: Reads Markdown: headings, lists, boxes, quotes, code, links and what is bold, italic, struck or marked. A line is a line, and what else there is, as a table, stays as it is written.
- `RichText::new()`
- `.plain() -> String`: Returns the letters without their styles.
- `.len() -> usize`: Returns how many bytes `plain()` has.
- `.is_empty() -> bool`: Returns whether it has no letter, no heading and no item.
- `.slice(range: Range<usize>)`: Returns a part of it. A few words of a heading are only words, and the whole line is a heading.
- `.replace(range: Range<usize>, by: impl Into<Self>)`: Puts a text in the place of a part of this one. If it has several lines, the last of them goes on with what comes after the part.
- `.mark(range: Range<usize>, mark: &Mark)`: Gives a style to a part of the letters.
- `.unmark(range: Range<usize>, mark: &Mark)`: Takes a style from a part of the letters.
- `.is_marked(range: Range<usize>, mark: &Mark) -> bool`: Returns whether all letters of a part have a style, and there is one.
- `.kind_at(at: usize) -> LineKind`: Returns what the line of a place is.
- `.set_kind(range: Range<usize>, kind: LineKind)`: Makes the lines of a part headings, items or what else a line may be.
- `rich_text(text: ~RichText) -> RichView`: Shows a text with its headings, its lists and its links, as `rich_area` does while it is written.
- `struct RichView`
- `.on_link(handler: impl FnMut(&str))`: Called with the address of a link that is tapped, as for `open_url`.
- `.on_mention(handler: impl FnMut(&str))`: Called with what a name that is tapped stands for.
- `.on_check(handler: impl FnMut(RichText))`: Called when a box is tapped, with the text as it is then: `on_check(move |changed| list.set(changed))`.

## media: Sounds and films, in `aratu::media`, with the feature `media`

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

- `begin_call()`: Begins a call on the phone of a headless app, for tests: what is heard of the app stops for it, and what it records.
- `end_call()`: Ends the call of a headless app, for tests: what was heard goes on.
- `enum MediaButton { Play, Pause, Toggle, Next, Previous, Forward, Back, SeekTo(Duration) }`: A button outside of the app, on the lock screen, on headphones or in a car. `Copy + PartialEq + Serialize`
- `struct NowPlaying`: What the lock screen, headphones and a car show of what plays. `Clone + Default + PartialEq`
- `NowPlaying::new(title: impl Into<String>)`
- `.artist(artist: impl Into<String>)`
- `.album(album: impl Into<String>)`
- `.artwork(artwork: impl Into<MediaSource>)`: Shows an image beside it: an address, a file or the bytes of one, square and of some 600 pixels.
- `enum Error { Unreachable, NotFound, Unsupported, Failed(String) }`: Why something does not play. `Clone + Eq + Serialize`
- `enum PlayerState { Loading, Paused, Playing, Waiting, Ended, Failed(Error) }`: What a player does. `play` may be called in each of them. `Clone + Eq`
- `struct Player`: Plays an address, a file, or bytes that are in the app. It ends with the screen or the scope that made it, and what it returns is reactive. `Copy + PartialEq`
- `.set_now_playing(what: impl Into<NowPlaying>)`: Shows this of it on the lock screen, with buttons, and lets it go on out of sight. The app needs `background-audio = true` under `[package.metadata.aratu]` for that.
- `.on_next(handler: impl FnMut())`: Called for the button to the next one, on the lock screen, on headphones or in a car. There is none without this.
- `.on_previous(handler: impl FnMut())`: Called for the button to the one before.
- `Player::new(source: impl Into<MediaSource>)`: Creates a player of something, which it loads: it is ready to play then, and knows how long that is. Make it while the screen is described, and not in a handler.
- `Player::empty()`: Creates a player with nothing to play yet: for one that the whole app has, above its `stack`, and that gets one thing after the other with `load`.
- `.load(source: impl Into<MediaSource>)`: Loads something else in the place of what there is, and waits for `play`.
- `.play()`: Plays, once there is enough to begin with. What has ended begins again, and what failed is tried again.
- `.pause()`
- `.toggle()`: Pauses if it plays, and plays if not, as the one button for both does.
- `.seek(to: Duration)`: Goes to a place, and goes on there if it plays.
- `.seek_by(seconds: f32)`: Goes on by so many seconds, or back by a negative number.
- `.set_speed(speed: f32)`: Plays at another speed, from 0.25 to 4: a voice stays as high as it is.
- `.set_volume(volume: f32)`: Sets how loud it is beside what else is heard, from 0 to 1. The user has the volume of the phone.
- `.set_looping(is_looping: bool)`: Begins again at the end, without a pause, until this is false.
- `.is_playing() -> bool`: Returns whether it was told to play and nothing stopped it, also while it loads: for the button that pauses it then.
- `.state() -> PlayerState`: Returns what it does, and why it does not play if it failed.
- `.error() -> Option<Error>`: Returns why it does not play, if it failed.
- `.position() -> Duration`: Returns how far it is. What reads it runs again as it goes on, some times a second.
- `.duration() -> Option<Duration>`: Returns how long it is, once that is known. What is sent live has no end.
- `.film_size() -> Option<[f32; 2]>`: Returns the width and the height of its picture in pixels, if it is a film and that is known.
- `.speed() -> f32`
- `.volume() -> f32`
- `.is_looping() -> bool`
- `.progress() -> Signal<f32>`: Returns the part that was played, from 0 to 1, for a `slider(player.progress())`: what it is set to is where the player goes.
- `struct Sound`: A short sound, such as that of a key or a bell, which is loaded ahead and heard at once. It is silent if the phone is, and what other apps play goes on. `Copy + PartialEq`
- `Sound::new(source: impl Into<MediaSource>)`: Loads a sound of some seconds at most, from bytes that are in the app or from a file: make it with the screen that plays it. The same bytes are loaded once.
- `.volume(volume: f32)`: Returns the sound as loud as this beside what else is heard, from 0 to 1.
- `.play()`: Plays it, also while it is still heard from the last time.
- `enum MediaSource { Url(Arc<str>), File(PathBuf), Static(&'static [u8]), Bytes(Arc<[u8]>) }`: What a player or a sound plays: an address, a file, or bytes that are in the app. A text with `://` in it is an address, and another one the path of a file. `Clone + Eq`
- `load_with(answer: impl Fn(&MediaSource) -> Result<Duration, Error>)`: Answers for what the players of a headless app load, for tests: returns how long it is, or why it does not play. Without it everything is a minute long.
- `now_playing() -> Option<NowPlaying>`: Returns what the lock screen shows of a headless app, for tests.
- `played() -> Vec<MediaSource>`: Returns what a headless app has played so far, in the order in which each began, for tests.
- `playing() -> Vec<Playing>`: Returns what a headless app plays at the moment, for tests. What waits for the network is not there.
- `press(button: MediaButton)`: Presses a button on the lock screen or on the headphones of a headless app, for tests.
- `pull_headphones()`: Pulls out the headphones of a headless app, for tests, or begins the music of another app. Either stops what is heard of this one.
- `struct Playing { source: MediaSource, position: Duration, speed: f32, volume: f32 }`: Something that a headless app plays at the moment, and how. `Clone + PartialEq`
- `video(player: Player) -> Video`: Shows the film of a player, in a box of 16 by 9 as wide as there is room, unless its size is set. It stops as it leaves the screen, and takes no more than an image until it plays.
- `struct Video`
- `.poster(poster: impl Into<ImageSource>)`: Shows an image until the film begins.
- `.fit(fit: Fit)`: Sets how the film and its poster go in the box: all of them is in it by default, and `Fit::Cover` fills it and cuts what is too much.
- `.autoplay()`: Plays by itself with no sound, again and again, while half of it is on the screen: for a feed. A tap may set the volume. Who asked for less motion gets the poster, until something calls `play`.
- `.size(width: f32, height: f32)`
- `.width(width: ~f32)`
- `.height(height: ~f32)`
- `.flex(share: ~f32)`: Takes a share of the room that is left, as `flex` does of any element.
- `.aspect_ratio(ratio: f32)`: Sets the ratio of width to height, used when only one of them is set.
- `.radius(radius: f32)`

## microphone: What the user says, recorded into a file, in `aratu::microphone`, with the feature `microphone`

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

- `enum Error { NotAllowed, Unavailable }`: Why nothing is recorded. `Copy + Eq`
- `permission() -> Permission`: Returns whether the user lets the app use the microphone. Reactive: it follows the settings.
- `async request_permission() -> Permission`: Asks the user to allow the microphone, if that is undecided. `Recorder::start` does so by itself.
- `begin_call()`: Begins a call on the phone of a headless app, for tests: what is heard of the app stops for it, and what it records.
- `end_call()`: Ends the call of a headless app, for tests: what was heard goes on.
- `enum Permission { Undecided, Granted, Denied }`: Whether the user lets the app use a service. `Copy + Default + Eq + Serialize`
- `.is_granted() -> bool`
- `struct Recorder`: Records what is said near the phone into a file, for as long as the app is in sight. It ends with the screen that made it, and what was not kept by `stop` is deleted then. What it returns is reactive. `Copy + Default`
- `Recorder::new()`: Creates one while a screen is described. The microphone opens with `start`.
- `async .start() -> Result<(), Error>`: Begins to record, or goes on after a pause. It asks for the permission if that is undecided. The music of other apps stands still for as long.
- `.pause()`: Stands still until `start`.
- `async .stop() -> Option<PathBuf>`: Ends the recording and returns its file, which is in the cache directory: AAC in an `m4a`, which both systems and browsers play. `None` if nothing was recorded.
- `.discard()`: Ends the recording and deletes it.
- `.state() -> RecorderState`
- `.is_recording() -> bool`
- `.time() -> Duration`: Returns how long the recording is, without its pauses.
- `.level() -> f32`: Returns how loud it is now, from 0 to 1, twenty times in a second: for bars that move with a voice.
- `enum RecorderState { Idle, Recording, Paused }`: `Copy + Default + Eq`
- `record_with(speak: impl Fn() -> Option<PathBuf>)`: Records for a headless app, for tests: returns a file with sound, of which the app gets a copy, or `None` for a phone that heard nothing. Without it each recording is an empty file.
- `speak(level: f32)`: Speaks into the microphone of a headless app from now on, for tests, as loud as `level` says, from 0 to 1.

## pdf: PDF documents, shown and read, in `aratu::pdf`, with the feature `pdf`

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

- `enum Error { NotFound, Damaged, Locked, Unsupported }`: Why a document does not open. `Copy + Eq + Serialize`
- `struct Document`: A PDF that is open. Copies of it are the same document, which is closed with the last of them. `Clone + PartialEq`
- `async Document::open(source: impl Into<PdfSource>) -> Result<Self, Error>`: Opens the document in a file, or in the bytes that a server sent.
- `async Document::unlock(source: impl Into<PdfSource>, password: &str) -> Result<Self, Error>`: Opens a document with the password that the user gave, after `open` said `Error::Locked`.
- `Document::blank(sizes: impl IntoIterator<Item = [f32; 2]>)`: Makes a document of white pages with these sizes, for tests.
- `.pages() -> usize`
- `.size_of(page: usize) -> [f32; 2]`: Returns the width and the height of a page as it is seen, in points of 1/72 inch, or of the last one if there are fewer. The first is number 0.
- `async .picture(page: usize, width: u32) -> Option<Image>`: Draws a page as an image, so many pixels wide, as to share it or to keep a small one for a list.
- `async .text_of(page: usize) -> String`: Returns the words on a page, as for a search. A page that was scanned has none, and Android tells them since version 15.
- `enum PdfSource { File(PathBuf), Static(&'static [u8]), Bytes(Arc<[u8]>) }`: Where a PDF is: the path of a file, or bytes that are in the app, as those that a server sent. `Clone + Eq`
- `open_documents_with(open: impl Fn(&PdfSource, Option<&str>) -> Result<Document, Error>)`: Opens the documents of a headless app, for tests: gets where one is and the password, and returns it or why it does not open. Without it each has three white pages, unless its file is not there.
- `pdf(document: &Document) -> PdfView`: Shows the pages of a document one under the other. It fills the element that it is in. A finger scrolls them, two zoom, and so do two quick taps. What is near is drawn again, so it is sharp.
- `struct PdfView`
- `.page(page: Signal<usize>)`: Tells a signal which page is in sight, from 0 on. Setting it goes to that page.

## transfers: Files that come and go while the app is out of sight, and after it has ended, in `aratu::transfers`, with the feature `transfers`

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

- `enum State { Idle, Waiting, Going, Stopped, Done, Failed(Error) }`: How far a transfer is. `Clone + Eq`
- `struct Bytes { done: u64, whole: Option<u64> }`: How many bytes are there or were sent, and of how many, if the server said so. `Copy + Default + Eq + Serialize`
- `struct Transfer`: A file that is fetched, or a request with files that is sent. It goes on while the app is out of sight, and after the system has ended it. Copies are the same transfer. `Copy + Eq`
- `.name() -> String`: Returns the name of an upload, or the place of a download, as `data/harbor.mp4`.
- `.title(title: impl Into<String>)`: Tells what it is to the user, who started it. With a title, Android 14 and later goes on with it as long as it takes, and shows it in a notification. Without one it may pause there after some minutes.
- `.unmetered()`: Waits for a network that does not cost by the byte, such as Wi-Fi.
- `.start()`: Begins, or goes on after `stop` or an error. One that is under way or done stays as it is.
- `.stop()`: Stops, and keeps what is there for `start` to go on from.
- `.remove()`: Ends it and forgets it, with the file of a download, whether that is whole or not.
- `.state() -> State`: Returns how far it is. Reactive.
- `.progress() -> f32`: Returns how much of it is done, from 0 to 1, as a `progress_bar` takes it. Reactive. It is 0 as long as the server has not said how long the file is.
- `.bytes() -> Bytes`: Returns how many bytes are done, and of how many. Reactive.
- `.answer() -> Option<Response>`: Returns what the server answered, also if that was an error status. That of a download comes without the file. Reactive.
- `async .finished() -> Result<Response>`: Waits until it is done or has failed. The app may be opened again before that: `transfers` has it then.
- `download(request: impl Into<Request>, file: impl Into<PathBuf>) -> Transfer`: Returns the transfer that brings a file to a place of the app, whose folder is made. Nothing is asked for before `start`. If the file is there already, it is `State::Done`.
- `upload(name: impl Into<String>, request: impl Into<Request>) -> Transfer`: Returns the transfer that sends a request with its files, by a name that the app gives it. Nothing is sent before `start`. A file that is the whole body has to stay where it is until then.
- `transfers() -> Vec<Transfer>`: Returns the transfers that were started and not removed since, also before the app was opened, in the order in which they began. Reactive.

## auth: Signing in with the browser, in `aratu::auth`, with the feature `auth`

`sign_in(address, "my-app").await` opens the page and returns the link that it ends with, as in
`my-app://signed-in?code=…`. Keep what that gives in `secret`, of `system`. The user may take a while there, and
Android may end the app: sign in with a `resumable`, of `async`, with the secret of the request in a `step`.

- `sign_in_with(responder: impl Fn(&str) -> Option<String>)`: Signs in the user of a headless app, for tests: gets the page, and returns the link it ends with. Without it nobody signs in.
- `async sign_in(url: &str, scheme: &str) -> Option<String>`: Opens a page to sign in. Returns the link with `scheme` that it leads to, or `None` if the user leaves. For Android's older browsers, list `scheme` in the links of the app.

## biometrics: The face, the finger or the code of who holds the phone, in `aratu::biometrics`, with the feature `biometrics`

`authenticate("See your cards").await` asks for the face, the finger or the code of the phone, and is
`Ok(())` when its owner holds it. After `Canceled` stay closed, with a button that asks again, and after
`NotSetUp` say that the phone needs a code. It guards what the app shows: a token is still for `secret`,
of `system`. `method()` is what the phone asks for, for the words of a switch, and is `Method::Unknown`
for the first few frames.

`aratu docs diary` is a whole app that only its owner opens. In a test nobody answers at first:
`authenticate_with(|_| Ok(()))` is the owner, and `set_method(Method::Nothing)` a phone without a code.

- `enum Method { Unknown, Nothing, Code, Face, Finger, FaceOrFinger }`: What the phone asks for, to know that its owner holds it. `Copy + Eq + Serialize`
- `enum Error { Canceled, Failed, NotSetUp }`: Why it is not known that the owner is there. `Copy + Eq + Serialize`
- `method() -> Method`: Returns what `authenticate` asks for, for the words of a button or of a switch. Reactive: it follows the settings.
- `async authenticate(reason: &str) -> Result<(), Error>`: Asks for the face, the finger or the code of the phone, to know that its owner holds it. The user reads `reason`, as in "See your cards".
- `async authenticate_without_code(reason: &str) -> Result<(), Error>`: Like `authenticate`, but the code of the phone does not count. It is for an app that asks for a password of its own after an error.
- `authenticate_with(answer: impl Fn(&str) -> Result<(), Error>)`: Answers for the user of a headless app, for tests: gets the reason. Without it the user leaves.
- `set_method(method: Method)`: Sets what the phone of a headless app asks for, for tests: `Face` at first. The app sees it when it comes back to the front.

## web: Web pages as elements, in `aratu::web`, with the feature `web`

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

- `struct LoadError { url: String, message: String, code: i32 }`: Why a page did not load, as the system says it. Each system has numbers of its own. `Clone + Eq + Serialize`
- `struct Page`: A web page, which lives as long as the scope that made it. Its getters are reactive. A link to a file that it cannot show, or to another app, opens there. `Copy + Default + Eq`
- `Page::new()`: Creates an empty page.
- `Page::from_url(url: impl Into<String>)`: Creates a page and loads a URL. iOS and Android only allow `https` by default.
- `Page::private()`: Creates an empty page for a sign-in or a payment. It has no cookies, storage or cache of other pages, and its own are deleted when it ends. Make it while the screen is described.
- `.element() -> Element`: Returns the element that shows the page. Set its size, and mount only one at a time.
- `.load(request: impl Into<Request>)`: Loads an address, or a `Request`: one by `get` with headers, such as `Authorization`, which are for that site and not for one that it redirects to, or one by `post` with a `form`.
- `.load_html(html: impl Into<String>)`
- `.load_html_at(html: impl Into<String>, address: impl Into<String>)`: Loads a text as the page of an address, which is not asked: its links and pictures begin there, and it counts as one of that site.
- `.go_back()`
- `.go_forward()`
- `.reload()`
- `.stop()`
- `.evaluate(script: impl AsRef<str>) -> impl Future<Output = Result<String, Error>>`: Runs JavaScript in the page and returns the value of its last expression as JSON. It waits until the page is on the screen.
- `.stay_within(places: impl IntoIterator<Item = impl AsRef<str>>, handler: impl FnMut(&str))`: Keeps the page within these places, such as `https://pay.example` or `https://*.tides.example/help`. Any other that it is about to go to is not loaded: `handler` gets its address. What the app loads is free.
- `.stop_at(places: impl IntoIterator<Item = impl AsRef<str>>, handler: impl FnMut(&str))`: Stops the page before it goes to one of these places, such as `my-app://signed-in` or `https://shop.example/done`. That is not loaded: `handler` gets the whole address.
- `.on_message(name: &str, sites: impl IntoIterator<Item = impl AsRef<str>>, handler: impl FnMut(&str))`: Hears each text that a page says by `app.postMessage("…")`, if `name` is `app` and it is of one of these sites, such as `https://tides.example`. It counts for the pages that load from then on.
- `.url() -> String`
- `.title() -> String`
- `.progress() -> f32`: Returns the loaded part of the page, from 0 to 1.
- `.is_loading() -> bool`
- `.has_loaded() -> bool`: Returns whether the page is there with its pictures and scripts, also if it is one that tells of an `http_error`. It is `false` again from the next `load` on, but not for a place in the page, `…/help#low`.
- `.can_go_back() -> bool`
- `.can_go_forward() -> bool`
- `.scroll_offset() -> [f32; 2]`: Returns how far the page is scrolled, across and down. It is followed from the first call on.
- `.content_size() -> [f32; 2]`: Returns how wide and how high all of the page is, as it is shown. It is followed as `scroll_offset` is.
- `.has_reached_end() -> bool`: Returns whether the last line of the page has been in sight since it loaded, for a button that comes after the terms. It stays so if the page is scrolled back, or gets less room because of the button.
- `.http_error() -> Option<u16>`: Returns the number with which the server refused the page that is shown, such as 404 or 500.
- `.load_error() -> Option<LoadError>`: Returns why the page did not load, until it starts to load again or another one does.
- `enum Error { NotShown, Script(String) }`: Why a script returned no result. `Clone + Eq + Serialize`
- `answer_scripts_with(answer: impl Fn(&str) -> Result<String, Error>)`: Answers the scripts that a headless app runs in its pages, for tests: gets one, and returns its result as JSON. Without it a script has no answer.
- `follow_link(address: &str)`: Taps a link to an address in the page that a headless app shows, for tests: `https://pay.example/done`, or `/done` of the same site. The rules of the page hold, and `net::respond_with` answers for the server.
- `post_message(name: &str, text: &str)`: Has the page that a headless app shows say something, for tests, as its script does by `app.postMessage("…")`, where `app` is `name`. The app hears it if it named the site of the page.
- `scroll_to_end()`: Scrolls the page that a headless app shows to its end, for tests. Each page of a test is four times as high as its element.

## explorer: What is wrong with an app, found by using it, for a test, in `aratu::explorer`, with the feature `explorer`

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

- `struct Finding { rule: Rule, problem: String, help: String, frame: Rect, place: Option<Place> }`: Something that is wrong with a screen: what, where, and what to do about it. `Clone + PartialEq + Display`
- `struct Place { file: String, line: u32, column: u32 }`: A place in the code of the app. `Clone + Ord + Hash + Display`
- `enum Rule { Panic, NeverRests, LoadsForever, Warning, NoServer, SilentServer, ToldTooEarly, NothingToSee, OutOfReach, UnreadableText, CutText, Overflow, Overlap, UnderBars, NotRestored, DeadButton, UnnamedControl, SmallControl, UndescribedImage, NoMargin, NeverStill }`: What a finding is about, the worst first. `Copy + Ord + Hash`
- `check(app: &mut Headless)`: Ends the test with what is wrong with the screen that is shown.
- `is_drawn(app: &Headless, label: &str) -> bool`: Returns whether something is drawn in the canvas with this label, for a test of a chart.
- `look(app: &mut Headless) -> Vec<Finding>`: Returns what is wrong with the screen that is shown.
- `enum Phone { Usual, Dark, Small, OnItsSide, LargeText, SmallWithLargeText, SmallWithBoldText, MoreContrast }`: A phone, and what its user chose in the settings. `Copy + Ord + Hash`
- `.give_to(app: &mut Headless)`: Turns the phone of a test into this one.
- `struct Found { finding: Finding, phones: BTreeSet<Phone>, test: String, picture: Option<String>, after_steps: usize, after: Duration }`: A finding, with the way to it. `Clone + Display`
- `struct Report { findings: Vec<Found>, screens: usize, steps: usize, launches: usize, time: Duration, sheet: Option<String> }`: What an exploration saw and found. `Clone + Default + Display`
- `explore(run: impl Fn() -> Result<(), Error> + Send + Sync)`: Uses an app as somebody who has never seen it, for a few seconds, on small phones, with large text, in the dark and with a server that fails. Ends the test with what is wrong, each with its line.
- `struct Explorer`: An exploration that takes another time than usual, or leaves something out.
- `Explorer::new(run: impl Fn() -> Result<(), Error> + Send + Sync)`
- `.seconds(seconds: u64)`: Goes on for so long, in place of the usual 1,500 steps and those that still find something new.
- `.steps(steps: usize)`: Takes so many steps, if they are done in 10 seconds, or in those that were given before.
- `.seed(seed: u64)`: Chooses other things to try than the usual ones. The same seed and steps give the same report.
- `.allow(rule: Rule, file: impl Into<String>)`: Leaves out what a rule says of a file, as in `.allow(Rule::SmallControl, "src/item.rs")`, for what is meant to be so.
- `.explore()`: Uses the app, and ends the test if something is wrong.
- `.report() -> Report`: Uses the app, and returns what is wrong.

## android: On Android: Java of your own and of SDKs, called from Rust, in `aratu::android`

For an SDK that is only for Java, and for what a phone has and Aratu does not. `aratu docs sdks-android` shows how
the SDK and a class of your own get into the app, and how they are called.

- `run_on_main_thread` is for most calls, as SDKs want that thread. There `env.find_class` finds the classes of the
  app, and an exception ends it, as in an app of Java.
- `callback` makes a `Consumer` of Java from a closure, for one answer. A `NativeClass` has methods that Java calls
  again and again.
- `with_context` works also while the app has no screen.

- `callback<'local>(env: &mut Env<'local>, f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send) -> jni::errors::Result<JObject<'local>>`: Returns a `java.util.function.Consumer` that passes its first value to `f`, on the thread that calls it. Only for the main thread, where the classes of the app can be found.
- `run_on_main_thread(task: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()> + Send)`: Runs `task` with the activity on the main thread, at once if this is that thread. An exception in it ends the app.
- `with_activity<T>(f: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>) -> Option<T>`: Calls `f` with the activity on this thread: that of its app, or else the last one in front. Returns `None` if there is no activity or `f` fails.
- `with_context<T>(f: impl FnOnce(&mut Env, &JObject) -> Result<T>) -> Option<T>`: Calls `f` with the context of the app on this thread, also where there is no activity. Returns `None` if `f` fails.
- `struct NativeClass`: A class of the app that calls functions of Rust. It is looked up once, by its name with dots.
- `NativeClass::new(name: &'static JNIStr, natives: fn() -> &'static [NativeMethod<'static>])`
- `.with<T>(f: impl FnOnce(&mut Env, &JClass, &JObject) -> jni::errors::Result<T>) -> Option<T>`: Calls `f` with the class and the activity. Returns `None` if there is no activity or `f` fails.
- `.with_context<T>(f: impl FnOnce(&mut Env, &JClass, &JObject) -> jni::errors::Result<T>) -> Option<T>`: Calls `f` with the class and the context of the app, also where there is no activity. Returns `None` if `f` fails.
