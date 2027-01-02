# Roadmap

What is done, and what is missing. Every phase ends with a number measured against native. A phase
that does not win the benchmark it targets goes back to the drawing board before the next one starts.

The goals beyond the phases:

- **The engine:** numbers of physical phones are published, also where Aratu loses.
- **The code:** nothing goes in without passing the CI.
- **What an app can be made of:** a real app needs no Swift and no Java.
- **Learning it:** someone new makes an app of three screens in an afternoon, alone.
- **Production:** an app is in both stores, and stable.

## Phase 0 — Foundation

- [x] Columnar scene with stable slots and dirty pages (`aratu-scene`)
- [x] SDF quads, one draw call per layer, persistent buffers (`aratu-render`)
- [x] Shell with winit, on-demand drawing, frame report (`aratu-shell`)
- [x] `rects` example: 100,000 quads, drag, scroll, benchmark mode
- [x] Pixel tests on the GPU

## Phase 1 — Measure against native

- [x] Benchmark protocol and harness (`docs/benchmarks/`, `bench/run.py`)
- [x] macOS: AppKit + CALayer arm
- [x] macOS: element screen with text (`tiles`) against CALayer and CATextLayer
- [x] iOS simulator: an inbox against `UITableView` and SwiftUI
  (`docs/benchmarks/2026-12-21-ios-inbox.md`)
- [x] iOS: `rects` and `tiles` on the simulator, on the four Apple backends
- [ ] iOS: on an iPhone 16
- [x] Android: `rects`, `list` and `form` on the emulator (ADR-0014)
- [x] Android emulator: an inbox against a `ListView`
  (`docs/benchmarks/2026-12-21-android-inbox.md`)
- [ ] Android: on a cheap device; a Compose arm
- [x] Every suite again, after the refactoring of 2026-12-22
  (`docs/benchmarks/2026-12-23-phones-xplat.md`, `docs/benchmarks/2026-12-24-macos-suites.md`)
- [x] The screens of a frame counted against those of 2026-12-24, after 1,100 commits, and the suite on both
  phones once more (`docs/benchmarks/2026-12-29-five-days-later.md`)
- [ ] No case behind AppKit on macOS: 180 tiles that all turn, and 1 to 2 MB in lists and feeds
- [x] Fixed cost per frame: direct Metal backend in place of wgpu (ADR-0005)
- [x] Direct Vulkan backend in place of wgpu on Android (ADR-0039)
- [x] The suites xplat-benchmarks, on both phones and macOS, and nitro-ui-desktop-bench, with
  NitroUI, GPUI, SwiftUI and the native toolkits beside (`bench/rivals`)
- [x] Measure the floor of presenting a frame on macOS (`bench/floor.py`)
- [x] Present through `IOSurface` in place of `CAMetalLayer` (ADR-0009, step 1)
- [x] Frames paced by display link
- [x] Android: the highest rate of the display while something moves (ADR-0075)
- [ ] Every screen of xplat-benchmarks in a frame of 8.33 ms, also the largest, after a rest: done
  on Android; five of the largest go past it on the iOS simulator
- [ ] Android: tell the scheduler how long a frame may take (`APerformanceHint`), on a phone
- [x] Small, calm scenes shown as compositor layers, with no GPU work in the process (ADR-0009)
- [x] Per-scene choice between compositor layers and Metal (ADR-0009)
- [x] Long pages on compositor layers, with only what is near the screen in them (ADR-0009)
- [x] Panning through the system compositor on the layers path (ADR-0009)
- [ ] Panning through the system compositor on the Metal path: one surface per scene layer
- [x] Memory: the Metal path takes 80 to 100 MB more than the layers path. The GPU's driver holds 56
  of them and frees them 1.2 s after the last frame; three surfaces of the window hold the rest.
  What was ours is gone (`docs/benchmarks/2026-12-22-metal-memory.md`)

## Phase 2 — Text

- [x] Shaping and line breaking (`aratu-text`, on top of HarfRust; ADR-0059)
- [x] Glyph atlas in the scene, uploaded to the GPU only in the region that changed
- [x] Glyphs as instances, one draw call per layer (Metal backend)
- [x] `text` element, with fixed or reactive content (`aratu-ui`)
- [x] Glyphs in the wgpu backend, with the same conformance tests
- [x] Keep the already shaped text per label, instead of shaping twice per change
- [x] Read only the interface font at startup; the others, when a text asks for them
- [x] Text from a bounded cache of shaped words (ADR-0023)
- [x] Weights, italic, alignment and a line limit with an ellipsis (ADR-0023)
- [x] Letter spacing, digits of one width, and texts that stand on one baseline
- [x] The interface font of Apple systems at its optical size, as wide as Core Text sets it
  (ADR-0038)
- [x] Fetch from Core Text only the font that covers the glyph that was missing (ADR-0029)
- [x] Emoji and color glyphs on macOS, iOS and Android; fallback fonts as the platform picks
  them on Apple systems (ADR-0029)
- [x] Atlas that grows, and drops what no layer draws when it fills up (ADR-0031)
- [x] Android's fallback order from `fonts.xml`, by its matcher (ADR-0029)
- [x] Right to left in the word cache, and one engine for every script (ADR-0059)
- [x] Every script as wide as Core Text sets it, and drawn also where no library reads the font
  (ADR-0059)
- [x] Line breaks between Thai, Lao, Burmese and Khmer words, by the system's dictionaries
  (ADR-0059)
- [x] Fonts an app brings with it (ADR-0059)
- [x] Parts of a text in bold, in a color, as links, with icons among them (ADR-0063)
- [x] Such a text selected (ADR-0063)
- [x] Such a text written in, with headings, lists, boxes, links and names (`aratu-writing`, ADR-0139)
- [x] The system's monospaced, serif and rounded fonts, by what they are (ADR-0059)
- [x] Bold where a font has none, as Android makes it (ADR-0059)
- [x] Letters and lines where a `TextView` puts them, for who asks (ADR-0100)
- [x] Letters on Android as heavy as those of the system, by their color (ADR-0113)
- [x] Edits of long texts that lay out and show only what they changed (ADR-0023)
- [x] Only the text and the images near sight in the scene (ADR-0040)
- [x] Benchmark: a long text, read and written in, against `NSTextView` and labels
  (`docs/benchmarks/2026-12-21-macos-long-text.md`)
- [x] Benchmark: the same against `UITextView`, `TextView` and labels, on the simulator and the
  emulator (`docs/benchmarks/2026-12-21-phones-long-text.md`)
- [x] Texts of a megabyte: only the width of each word is kept, and its glyphs are shaped when it
  is drawn (ADR-0023)

## Phase 3 — UI core

- [x] Fine-grained signals, no tree diffing (`aratu-reactive`)
- [x] Columnar elements, with flexbox layout (`aratu-ui`, on top of taffy until ADR-0054)
- [x] A layout engine in columns, which goes up from a change only while the answers change
  (`aratu-layout`, ADR-0054)
- [x] Alignment, shares, and sizes with limits or as a part of the parent's (ADR-0054)
- [x] Paddings and gaps as a part of the room around them (ADR-0115)
- [x] Shadows, gradients, corners apart and borders on some sides (ADR-0053)
- [x] A radius for each corner (ADR-0101)
- [x] Gradients of any number of colors, that start and end inside of a box (ADR-0102)
- [x] Any number of shadows for an element, and shadows inside of it (ADR-0104)
- [x] Images at their own size (ADR-0025), and with a shadow of their shape (ADR-0106)
- [x] Futures on the UI's thread, for as long as the scope they are asked in, and work on other
  threads (ADR-0061)
- [x] Reactive property: background color bound to a signal
- [x] Reactive layout properties: width, height, `grow`, `padding` and `gap`
- [x] Reactive visibility (`hidden`): the element leaves the layout and its glyphs are removed
- [x] Content mounted and unmounted with a condition (`show`), in its own reactive scope (ADR-0013)
- [x] Keyed children: one child per item of a list, built once per key (`each`, ADR-0013)
- [x] Measure edits to mounted keyed rows against AppKit views and layers (ADR-0015)
- [x] Absolute elements above the flow, in one overlay per pane (ADR-0024)
- [x] What covers what follows the order of the tree, whenever it was mounted (ADR-0024)
- [ ] `view!` macro, which resolves at build time what is static
- [x] Clipping per layer (ADR-0012)
- [x] Opacity per layer (ADR-0012)
- [x] Images: decoded on worker threads at the size shown, a texture each (ADR-0025)
- [x] Images read by the system: HEIC, WebP, the camera's orientation and wide color (ADR-0046)
- [x] Images that are back at once after they left the screen, and that are loaded ahead (ADR-0025)
- [x] Icons from SVG, set as letters are, and SVG as images in their own colors (ADR-0062)
- [x] Masks, clips, dashes and groups that fade in SVG (ADR-0062)
- [x] Elements that the app draws, as charts and signatures, painted only where they change
  (ADR-0085)
- [x] Filters in SVG: the shadows and the blurs that Figma exports, and the modes of mixing
  (ADR-0062)
- [x] Images that move: GIF, WebP and animated PNG, which rest while nobody sees them (ADR-0136)
- [ ] An image that moves goes on where it was as it gets another size, and stands still for who
  asked the phone for that
- [ ] Images past 4,096 pixels a side, in tiles
- [x] A row that keeps its place as something else comes into its column, such as a bar that tells how far a
  file is (ADR-0137)

## Phase 4 — Lists and scrolling

- [x] Scroll element: a clip per layer, scrolling as one offset, touch with coasting (ADR-0012)
- [x] Virtualized list of rows of one height, recycled through their index signal (ADR-0012)
- [x] Reactive row counts with scroll clamping and row cleanup (ADR-0019)
- [x] Virtualized lists with supplied row heights and sections (ADR-0020)
- [x] Measure unknown heights and preserve the viewport anchor as estimates change (ADR-0022)
- [x] Lists that start at their end and follow it, as a conversation does (ADR-0082)
- [x] Lists held at any of their rows, as they are measured and as others come (ADR-0097)
- [x] Signals that tell that an end of a list is near, for a button that goes there or for what to
  load next, without a frame of the app along a fling (ADR-0083)
- [x] Pull to refresh, as each phone shows it (ADR-0012)
- [x] Actions beside a row that is swiped, also by name for screen readers, and rows that close as
  they leave (ADR-0027, ADR-0042)
- [x] Rows put in order by holding and dragging them, or by a handle (ADR-0086)
- [x] Rows that go from one list to another, as the cards of a board do, and zones that take them (ADR-0162)
- [x] Grids, of which only the cells near sight are there, and cells put in order by hand (ADR-0163)
- [x] Headers of any list, that stay at the top while the list changes and its rows are measured (ADR-0164)
- [x] Drags that a list shares with what is around it, as a sheet that rests at several heights
  (ADR-0087)
- [x] Horizontal scroll panes with nested axis selection (ADR-0012)
- [x] Lists from left to right (ADR-0098)
- [x] Tables, lists and maps that scroll both ways with one finger (ADR-0110)
- [x] Optional scroll indicators on both axes (ADR-0012)
- [x] Scroll elements that rest on pages, as a gallery does (ADR-0012)
- [x] Scroll indicators that fade when the list rests, as on both phones (ADR-0012)
- [x] Elastic touch scrolling at the edges on iOS (ADR-0012)
- [x] Android's in-bounds fling spline (ADR-0012)
- [x] Scrolling that knows the future: the way told to the scene when the finger lets go, and rows
  mounted a while before they show (ADR-0036)
- [x] Benchmark: feed of 100,000 posts with avatars against `NSTableView` on macOS
- [ ] Benchmark: feed of 100,000 items against UICollectionView, RecyclerView and LazyColumn

## Phase 5 — Threads and animation

- [x] Render thread separate from the UI thread, on Android (ADR-0037)
- [x] The scene told to it by messages, with no call to the driver from the app's thread (ADR-0057)
- [x] Whether the Metal path needs one too: no, as no screen of an app goes there (ADR-0009, version 2.4)
- [x] A subtree moved by its layer offset, and a signal animated per frame (ADR-0012)
- [x] Retargetable damped springs and cancellation (ADR-0021)
- [x] Scale and rotation of a subtree through its layers' transform, also by axis (ADR-0028)
- [x] Animations of layout, and content that comes and leaves (ADR-0042)
- [x] Animations of sizes, and of a page whose end comes nearer (ADR-0042)
- [x] Rows of a list that spring, come and leave, told apart by keys (ADR-0064)
- [x] An element shared by two parents, which goes from one to the other as far as the transition or
  the finger that swipes a screen back has come (ADR-0081)
- [ ] Corners and written content that change on the way of a shared element
- [x] Animations worked out ahead and played by Core Animation (ADR-0034)
- [x] The same tracks played by a render thread on Android (ADR-0037)
- [x] The same for elements changed by hand, and animations that can be held and that tell their end
  (ADR-0107)
- [x] And on the Metal path: not needed, for the same reason
- [ ] Layout and shaping on workers

## Phase 6 — Startup from a ready-made frame

- [x] Android: the first frame drawn while the system makes the window (ADR-0033)
- [x] Android: the functions that run side by side in the library, for less of it to be read and to
  stay in memory (ADR-0079)
- [ ] The same on Apple systems, and a profile for the compiler
- [ ] Snapshot of the scene and the atlas, memory-mapped at startup: the app opens on its last
  screen. It never shows old data as new, and takes no tap before the app can answer it. The
  atlas alone would spare each screen the letters that it draws as it opens the first time
- [ ] Shaders and static text prepared at build time
- [ ] Benchmark: cold start against UIKit and Compose

## Phase 7 — GPU-driven UI

- [x] Boxes drawn by the simplest shader that draws them, without what others hide (ADR-0056)
- [x] One renderer and one module of shaders for Metal, Vulkan and wgpu (ADR-0060)
- [x] A scene drawn by the processor, held to the same pixel tests (ADR-0077)
- [x] Android screens drawn by the processor into surfaces that the compositor moves, with Vulkan
  only for what is too much to draw in each frame (ADR-0078). A phone whose driver fails stays on
  them, since Android 12
- [ ] Culling and draw call assembly on the GPU
- [x] Tiles of a new screen drawn by several processors at once (ADR-0077)
- [ ] Native views over surfaces, without Vulkan to cut their holes

## Phase 8 — Platform

- [x] Custom iOS shell, with `UIScene`, touch and safe area (ADR-0011)
- [x] Pans, long presses and cancelled touches, shared with scrolling (ADR-0032)
- [x] Each finger by itself, two that pinch, a trackpad's pinch, and an element that enlarges as a
  photo (ADR-0045)
- [x] Text drawn again at the size an element grows to (ADR-0045)
- [x] Touches as they come, all the points of a finger that draws, and its frames as late as they
  can begin (ADR-0084)
- [ ] The same on Android 11 and 12, which tell the deadline of a frame in another way
- [x] Drags whose frames begin as late as they can, too, and still move in every refresh (ADR-0084)
- [x] Whether a list that is dragged needs another thread than that of the app: no, as nothing keeps it for as long
  as a frame of 120 Hz in seven small apps that are used, but what an app does there for longer by itself (#60)
- [x] Boxes that let touches through to what is under them (ADR-0108)
- [x] The way of a finger one refresh ahead, for apps that ask for it (ADR-0131)
- [x] Where the app stands, in front, behind or out of sight, on every platform (ADR-0047)
- [x] The system's light or dark appearance, on every platform, or the one that the app chooses,
  with the bars and the menus over it (ADR-0050)
- [x] Text as large as the user asks the system for (ADR-0051)
- [x] What else the user set for all apps: less motion, bold letters, more contrast, and nothing that
  shines through, on both phones and macOS (ADR-0135)
- [ ] The same on Linux and Windows
- [x] Links the system opens the app with, on both phones and macOS
- [x] An app that goes on as its phone is unfolded, shares the screen or gets a keyboard, on Android
- [x] An app that stays upright, or on its side, on both phones
- [x] A macOS window of our own on AppKit (ADR-0055)
- [x] Custom Android shell, paced by the display's vsync (ADR-0033)
- [x] Keyboard, input methods and a one-line text input on desktop (ADR-0026)
- [x] Keyboard and input method on iOS and Android (ADR-0026, ADR-0030)
- [x] Autocorrection and compositions on iOS (ADR-0026)
- [x] The screen and the keyboard in the same frames, on both phones (ADR-0044)
- [x] A keyboard that is dragged away with the content, and that the back gesture moves (ADR-0044)
- [x] A keyboard that the app hides, and a field that keeps the focus (ADR-0044)
- [x] A screen without the bars of the phone, on which nothing moves as they leave (ADR-0136); not
  tried on a phone yet
- [x] A password that is shown for a moment, and stays one for the keyboard (ADR-0136)
- [x] Passwords, codes and addresses that the phone fills in, and a password that it offers to save
  (ADR-0147); not tried with the account of a site yet
- [x] A return key over the keyboards of an iPhone that have none (ADR-0149)
- [x] A button that pastes, of which an iPhone does not ask its user (ADR-0149); nobody has tapped it
- [x] A field with the signs of a mask, as for a phone number, a card or a plate (ADR-0156)
  yet
- [x] A focus the app gives and follows (ADR-0026)
- [x] What is selected in a field, written by the app too (ADR-0103)
- [x] Multi-line text input, and scrolling that follows the caret (ADR-0026)
- [x] Selecting text by touch: handles, a loupe, and the platform's menu to copy and paste
  (ADR-0041)
- [x] Selecting in a `text` that is no field, and fields that take no writing (ADR-0041)
- [x] An accessibility tree from the elements, read and used by VoiceOver on iOS and by TalkBack on
  Android (ADR-0027)
- [x] Accessibility: elements that are checked, off, picked or adjusted (ADR-0027)
- [x] Any element off for a while with all that is in it, and news that a reader says at once
- [x] What the framework says by itself in 24 languages, such as "Back" (ADR-0122)
- [x] What an app says in several languages, checked as it is compiled, and told to the systems
  (ADR-0126)
- [x] Days, times, numbers and money as the user writes them (ADR-0126)
- [x] An app in Arabic, Hebrew, Persian or Urdu from right to left, with its gestures (ADR-0127)
- [ ] The calendars of Iran and of Islam, for a user who chose them
- [x] Accessibility: a reader goes to the start of a screen that comes in (ADR-0027)
- [x] Accessibility: how many a list has, and where a row is in it, on Android (ADR-0027)
- [x] The same on iOS, in a scroll view for each list, which a tool that tests the app can scroll
  (ADR-0027)
- [x] Accessibility on macOS (ADR-0027)
- [x] Native views inside a screen, on iOS, Android and macOS, and a web view
- [x] Drags that start on a native view and scroll what is around it (ADR-0066)
- [x] One field with the keyboard at a time, of the app or of a native view (ADR-0066)
- [x] The dialogs, new windows, files and links to other apps that a web page asks for
- [x] A video of a web page inside of it, and over the whole screen
- [x] A web page that is private, stops where the app says, tells what the server answered and speaks to the app,
  and an app that signs in by one tested without a phone (ADR-0146)
- [x] A stack of screens, with a finger or the system going back (ADR-0032)
- [x] Screens that fade or change in ways of the app, by a spring or by times and curves (ADR-0105)
- [x] Screens that follow the back gesture of Android as the app says (ADR-0109)
- [x] Several screens of a stack that open, close or are replaced at once (ADR-0032)
- [x] Texts the system keeps for an app it ends out of sight (ADR-0047)
- [x] Android's `onTrimMemory` (ADR-0047)
- [x] The backend's textures given back out of sight (ADR-0047)
- [x] Requests over HTTP by the system, and images from addresses (ADR-0065)
- [ ] The same on Linux and Windows
- [x] Aratu inside of any activity: an app chooses its superclass, and one that exists has a screen
  made in Aratu, on a thread of its own or on the main one (ADR-0117)
- [x] The same on iOS, in a framework with a view controller for apps in Swift and Objective-C: several
  screens at once, what they are given and what they answer (ADR-0138); not tried on a phone yet
- [x] One file for each phone, an `.xcframework` or an `.aar`, and a package that opens the screen from
  React Native
- [x] Several screens of Aratu at once on Android, on one thread with their signals and their data
- [ ] A view of Aratu that is a part of an activity, as `AratuViewController` can be of a screen on iOS

## Phase 9 — Updates without a store

- [x] An interpreter of the code for ARM64, for functions that came as data (ADR-0173)
- [x] A patch with only what changed, found in the object files of two builds (ADR-0174)
- [x] An app that has it from its next start on, signed, a part of the phones first, and that goes back by itself
  (ADR-0175)
- [x] The calls of a crash in what came as data, with their names (`crash.version`, ADR-0171)
- [x] An app that is open and begins again with what is urgent, on the screen that it shows (ADR-0176)
- [ ] The same tried on an iPhone, and by the review of Apple
- [ ] Later, a platform for updates, for who has no place for the files or wants to see more: which phones have which
  one, and how many went back. Until then they go to an address of whoever makes the app, which stays possible

## Phase 10 — Tooling and learning

- [x] CLI: create a project, build, run on several devices, reload on save (ADR-0067)
- [x] An icon for each system, from one SVG or PNG
- [x] A screen in the color of the app, with its logo, until it has drawn one, on both phones (ADR-0143)
- [ ] App state kept when the framework or the manifest changes, as in a reload
- [x] The errors of a build shown in the app (ADR-0073)
- [x] An inspector of elements, over the running app (ADR-0073)
- [x] An error of Aratu itself, reported from the terminal of whoever meets it (ADR-0170)
- [x] Ready-made components: pages, forms, buttons, fields, switches, sliders, steppers, tabs,
  sheets, dialogs, menus, badges, toasts, empty pages, and 74 icons
- [x] A gallery with every component beside its code (`examples/components`)
- [x] A short guide: install, a first screen, state, lists, navigation, publishing (`docs/GUIDE.md`)
- [x] A policy of versions, so that the API does not break without a notice (`docs/VERSIONS.md`)
- [x] Versions and betas that are made by merging, with the tool for each kind of computer (ADR-0150)
- [x] Checks and costs by what a change can reach, and a comment on what it made dearer (ADR-0166)
- [ ] The crates on crates.io
- [x] What each frame did in the systems' own traces, Perfetto and Instruments (ADR-0048)

## Phase 11 — Checks

- [x] One script with every check (`scripts/check.sh`), and one with the rules of the source
- [x] CI that runs it on each pull request (`.github/workflows/check.yml`)
- [x] Unit tests of the web view
- [ ] Unit tests where there are few beside `aratu-ui`: Android and reloading
- [x] Random and damaged input for what reads data from outside: SVG, PNG, JPEG, fonts, messages
- [x] A frame that became dearer fails the CI (ADR-0155). The tests count bytes and draw calls, and nothing
  counted the work of the processor:
  - [x] Instructions of a frame, and not its time, which changes with the machine. Callgrind counts them the
    same twice, to 0.2%, in a Linux on ARM
  - [x] The same on the machines of GitHub, which are x86
  - [x] The screens that matter, without a window: a list that scrolls, a letter that is typed, one
    element that changes among thousands, the first frame. Each at a small size and at one ten times larger
  - [x] Every pull request against the commit it began from, in the same run, with a table of both. Past
    a limit it fails, unless a commit says why the frame has to cost more
  - [x] The size of a small app for each phone in the same table
- [ ] Before each stable version, xplat-benchmarks again beside the native toolkits, as no CI tells how a
  phone draws

## Phase 12 — Services of the system

- [x] Links, sharing, haptics, the clipboard, photos and values on the disk (`aratu-system`)
- [x] Notifications that open a screen: now, later, and by the clock of the user on a day or on days
  of the week (`aratu-notifications`, ADR-0132)
- [x] What a database, or another library, needs of the framework, in public (ADR-0167, ADR-0169)
- [x] The camera: a photo, and a live preview (`aratu-camera`); on an iPhone, only the preview with the
  back camera is tried yet
- [x] Sound and film, with the lock screen, calls and headphones (`aratu-media`, ADR-0134); not tried
  on a phone yet
- [x] Permissions with one interface: ask, know, and open the settings (ADR-0069)
- [x] Sockets that stay open, and answers read as they come (ADR-0065, ADR-0068)
- [x] Requests with a query, a form or files, written without an escaped letter (`net::Request`)
- [x] Whether there is a network, and requests that wait for one (ADR-0136)
- [x] Photos and videos sent from the disk, with how much of them is gone (ADR-0136)
- [x] Downloads and uploads that go on while the app is away and after it has ended, and how much of each is
  there (`aratu-transfers`, ADR-0144); not tried on a phone yet
- [x] A screen that stays on, and the question for a rating (ADR-0136); not tried on a phone yet
- [x] A clock and signs of the phone that can be read over a photo or a header in a strong color (ADR-0145)
- [x] Images for the app itself: their size, parts of them, other sizes, and files (ADR-0112)
- [x] The picture of an element, such as a card or a receipt, for an app that shares it, puts it on the
  clipboard or adds it to the photos (ADR-0128)
- [x] A date and time picker (`calendar` and `time_picker` in `aratu-components`)
- [x] Signing in: with the browser of the system (`aratu-auth`), and secrets in the keychain
- [x] Files that the user picks, from the phone or a cloud, and those of the app that they keep
  (ADR-0129)
- [x] Tasks that begin again if Android ends the app while the user takes a photo, picks a file or signs in, with what
  they chose (`resumable`, ADR-0165)
- [x] PDF documents in the app: pages that a finger scrolls and zooms, pictures of them and their words
  (`aratu-pdf`), and other files in the viewer of the phone (`open_file`, ADR-0161); not tried on a phone yet
- [ ] Text in a PDF that is selected and searched, its links, and forms that are filled in
- [x] Somebody that the user chooses among their contacts, and an appointment for their calendar, both without a
  permission (ADR-0158); not tried on a phone yet
- [x] Codes that the camera and photos are read for: QR, and those of products, parcels and bills, and elements that
  show them (`aratu-codes`, ADR-0159); the camera of an iPhone is not tried yet
- [ ] Where a code is, to draw a frame around it, and other kinds: Data Matrix, PDF417, Aztec
- [x] Sound that the user records, as a note that is spoken (`aratu-microphone`, ADR-0160); not tried on a phone yet
- [ ] What is said while it is said, for a server that writes along, and a recording that goes on out of sight
- [x] Whether the owner of the phone holds it: by the face, the finger or the code
  (`aratu-biometrics`, ADR-0129)
- [x] Where the phone is, once or as it moves while the app is in sight, and how far it is to a place
  (`aratu-location`, ADR-0129)
- [ ] Where the phone goes while the app is out of sight, as for a run
- [x] Maps of images, drawn by Aratu: pins that are elements, clusters, ways and zones, where the user is,
  and the way there in the app for maps of the phone (`aratu-maps`, ADR-0140)
- [ ] Maps of vectors, in the colors of the app, with names that stay upright
- [x] Charts of lines, areas, bars and parts of a whole, which a finger reads, drags and zooms
  (`aratu-charts`, ADR-0141)
- [ ] Charts of bubbles, candles and heat, and the sound that VoiceOver makes of one
- [x] Animations of Lottie files, in which what only moves is moved by the compositor (`aratu-lottie`, ADR-0148); not
  tried on a phone yet
- [ ] The effects, the expressions and the animated letters of Lottie files, and `.lottie` archives
- [x] Links of the web that open the app, by App Links and Universal Links; the files that the site
  needs are written and checked by `aratu links` (ADR-0129). Not tried with an account of Apple yet
- [x] SDKs of others on iOS, loaded after the first screen, and extensions and widgets in Swift, all signed by
  the tool (ADR-0142); not tried on a phone yet
- [x] SDKs of others on Android: an `.aar` or a `.jar`, and what it needs from the repositories of Maven, without
  Gradle (ADR-0151)
- [x] Widgets of the home screen, described in Rust as the app is, with what it gives them (`aratu-widgets`,
  ADR-0157); not tried on a phone yet
- [ ] Buttons in a widget, widgets of the lock screen, and what is shown there while something goes on
- [ ] Purchases inside the app
- [x] Notifications that a server sends, through Apple and Firebase, also as they start the app, and a command
  that sends one without a server (`aratu-push`, ADR-0152); not tried with a server yet
- [x] What an app does while nobody sees it, now and then or as its server says, on both phones
  (`aratu-refresh`, ADR-0153); not tried on a phone yet

## Phase 13 — Production

- [ ] `aratu build` makes a signed `.ipa`, for devices and the App Store: made, but not signed with
  a certificate yet (ADR-0072)
- [x] `aratu build` makes a signed `.aab`, for Google Play (ADR-0072)
- [x] The answers that App Store Connect asks for: what is collected, and why some functions of the
  system are called (`PrivacyInfo.xcprivacy`)
- [x] Reports of crashes with the names of functions, although the app has no symbols
  (`aratu symbolicate`, ADR-0072)
- [x] What broke an app, told to its next start, also if it breaks as it opens (`on_crash`, ADR-0171)
- [ ] One app on TestFlight and on the internal testing of Google Play, used by 10 to 20 people for
  some weeks

## Phase 14 — The core for others

- [x] The signals as a library of their own with an interface in C, for other frameworks on top
  (`crates/aratu-reactive-c`, ADR-0074)

## Phase 15 — What only a framework that draws everything can do

Layout, text, gestures, animation and drawing are all Aratu's, and run without a window. These ideas
use that for more than speed. Each starts as a small prototype, and goes on only if it passes. The
last screen at startup, in phase 6, belongs to them too.

- [x] Sessions recorded and replayed: touches, the clock, answers of the network and the state at
  the start go to a file, which is played without a window, forward and back, with the line of code of
  each element. A bug of a user is a test, and what is private is not in the file (ADR-0133). A session of
  `examples/mail` gives the same pixels in 100 replays. Those of an iPhone and of an Android phone are the
  same on a Mac, with the letters and the scrolling of the phone, at each of some hundred calls
- [x] An explorer that uses an app by itself, without a window, in the tests of each new project: six
  phones, a server that is late, fails or has nothing, and an app that is ended. It tells the line,
  what to do, and a test that fails (ADR-0124). Of 81 mistakes that were planted, 40 can be seen by
  somebody who did not write the app. It finds 32 of them, in some seconds
- [x] The next screen built while the finger is still down: measured, and not needed. In the examples
  the frame in which a finger opens a screen takes 0.3 to 1.7 million instructions, one or two
  milliseconds of a cheap phone, so the screen shows in the frame after the finger went up. Only the
  first time it takes 2 to 5 million, most of them for letters in a size that is new
- [x] The cost of a frame as a test of the app: a change that makes a screen cost more fails its
  tests. It counts elements, texts and closures, not time (ADR-0123)

## Phase 16 — Apps written with a coding agent

Many apps are written with a coding agent today, and no model knows a new framework from its
training. So the tool, the documentation and the errors teach it (ADR-0118). Each change is measured
with agents that know nothing of Aratu, and the same requests (`bench/agents`).

- [x] A baseline: agents that know nothing of Aratu make the same app
  (`docs/benchmarks/2026-12-26-agents.md`)
- [x] `aratu new` writes what an agent has to know, and tests that use the app and take its picture
- [x] Documentation by topic, for the terminal: `aratu docs`
- [x] Errors that teach. What the compiler, the tool and the running app say has the way out in it.
  A small model repairs 49 of 51 common mistakes with its first change, by what the compiler says
  (`docs/benchmarks/2026-12-27-mistakes.md`)
- [ ] A test shows what a phone shows: the keyboard over the fields, the middle of a transition,
  what is cut or out of reach. It is there (ADR-0121), and the explorer of phase 15 builds on it.
  Passes if an agent finds 4 of 5 planted mistakes of layout by itself
- [x] What agents stumble over is made right in the framework: fields that tell when they are left
  and go on to the next, errors that stay over the keyboard, lists that tell loading from empty, a
  field for a part of a value, icons
- [x] Requests of other kinds: a server, lists that are dragged, something drawn by hand, animation. A small
  model finishes each of the four in less than ten minutes, by the median of its runs: a chat, which took 10.8 to
  12.7, takes 7.0 to 8.6, and reminders with a calendar, which took 13.1, take 7.5, 8.2 and once 16.3
- [x] The same app by the same models in React Native, Flutter and Compose, and what is wrong in it at the end
  (`docs/benchmarks/2026-12-31-other-frameworks.md`)
- [ ] And in SwiftUI, where nobody can go on to the next day: a simulator has the clock of the Mac
- [x] From the session of an error to the proof that it is gone, with nobody touching a phone: a small model does it for
  seven of seven (`docs/benchmarks/2026-12-31-recorded-errors.md`)
- [x] A field for a number, with its range, and a `calendar` that shows something for each day, which
  took 45 to 150 lines by hand. Rows go to the edges of a `card` by themselves (ADR-0137)
- [ ] The first build of a new project: 77 s on an M4 with a browser open, and it was 128
  (ADR-0125). `aratu-ui` waits 18 s for the crates that shape text alone. Passes if it takes 30
