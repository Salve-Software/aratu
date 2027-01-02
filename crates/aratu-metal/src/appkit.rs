//! The macOS host: one window with one view.

mod access;
mod menu;
mod preferences;

use std::cell::{Cell, RefCell};
use std::os::unix::process::parent_id;
use std::ptr::NonNull;

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType,
    NSEvent, NSEventModifierFlags, NSEventPhase, NSEventSubtype, NSEventType, NSResponder,
    NSTextInputClient, NSTextInputContext, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSViewLayerContentsRedrawPolicy, NSWindow, NSWindowDelegate, NSWindowOcclusionState,
    NSWindowStyleMask,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSNotification, NSPoint,
    NSRange, NSRangePointer, NSRect, NSSize, NSString, NSURL,
};
use raw_window_handle::{AppKitWindowHandle, RawWindowHandle};

use crate::clock::instant;
use crate::gpu::Error;
use crate::host::{
    AppState, FieldText, Geometry, Host, KeyPress, Preferences, Touch, TouchPhase, after_host,
    ask_host, notify_host, set_host, with_host,
};

pub use access::{
    access_changed, announce, announce_changes, announce_screen, is_screen_reader_on,
};

const POINTS_PER_WHEEL_LINE: f64 = 40.0;
const BACK_BUTTON: isize = 3;
// Apps opened by the system are children of launchd, which activates them itself.
const LAUNCHD: u32 = 1;
const FIRST_CHECK_DELAY: f64 = 1.0;

/// The window an app opens with.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowOptions {
    pub title: String,
    pub size: [f32; 2],
    pub min_size: Option<[f32; 2]>,
    pub resizable: bool,
}

/// The text field being edited: its content, unless it is secret, and its caret.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditedField {
    pub content: FieldText,
    pub secure: bool,
    pub caret: [f32; 4],
}

thread_local! {
    static VIEW: RefCell<Option<Retained<AratuView>>> = const { RefCell::new(None) };
}

/// Calls the host's `refreshed`, for a clock.
pub fn refresh() {
    with_host(|host| host.vsync());
}

/// Sets the field that input methods write in, or none.
pub fn edit(field: Option<EditedField>) {
    if let Some(view) = VIEW.with_borrow(Clone::clone) {
        view.edit(field);
    }
}

/// Makes `run` return.
pub fn stop() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.stop(None);
    let nothing = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        NSPoint::ZERO,
        NSEventModifierFlags::empty(),
        0.0,
        0,
        None,
        NSEventSubtype::ApplicationActivated.0,
        0,
        0,
    );
    if let Some(nothing) = nothing {
        app.postEvent_atStart(&nothing, true);
    }
}

/// Opens the window and runs the app until the window closes or `stop` is called.
pub fn run(opening: WindowOptions, host: Box<dyn Host>) -> Result<(), Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotTheMainThread)?;
    set_host(Some(host));
    autoreleasepool(|_| {
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        let delegate = Delegate::new(opening, mtm);
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        app.run();
        app.setDelegate(None);
        VIEW.take();
        if let Some(window) = delegate.ivars().window.take() {
            window.setDelegate(None);
            window.close();
        }
    });
    with_host(|host| host.closed());
    set_host(None);
    Ok(())
}

#[derive(Default)]
struct ViewState {
    geometry: Cell<Option<Geometry>>,
    preferences: Cell<Preferences>,
    field: RefCell<Option<EditedField>>,
    pending_key: RefCell<Option<KeyPress>>,
    in_input_method: Cell<bool>,
    is_switching_context: Cell<bool>,
}

define_class!(
    // SAFETY: `NSView` may be subclassed, and `Surface` has no `Drop`.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuView"]
    #[ivars = ViewState]
    struct AratuView;

    unsafe impl NSObjectProtocol for AratuView {}

    impl AratuView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(wantsUpdateLayer))]
        fn wants_update_layer(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            // SAFETY: `NSResponder` implements the method, which takes nothing.
            let resigns: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            let is_editing = self.ivars().field.borrow().is_some();
            if resigns && is_editing && !self.ivars().is_switching_context.get() {
                notify_host(|host| host.focus_lost());
            }
            resigns
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: `NSView` implements `setFrameSize:` with this signature.
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.update_geometry();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            // SAFETY: `NSView` implements the method, which takes nothing.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.update_geometry();
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.update_geometry();
        }

        #[unsafe(method(preferencesChanged:))]
        fn preferences_changed(&self, _: &NSNotification) {
            self.ivars().preferences.set(preferences::preferences());
            self.update_geometry();
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.mouse_event(TouchPhase::Began, event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.mouse_event(TouchPhase::Moved, event);
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.mouse_event(TouchPhase::Moved, event);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.mouse_event(TouchPhase::Ended, event);
        }

        #[unsafe(method(otherMouseDown:))]
        fn other_mouse_down(&self, event: &NSEvent) {
            if event.buttonNumber() == BACK_BUTTON {
                with_host(|host| {
                    host.go_back();
                });
            }
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let line = if event.hasPreciseScrollingDeltas() {
                1.0
            } else {
                POINTS_PER_WHEEL_LINE
            };
            let by = [event.scrollingDeltaX(), event.scrollingDeltaY()];
            let at = self.location_of(event);
            with_host(|host| host.scrolled(at, by.map(|by| (by * line) as f32)));
        }

        #[unsafe(method(magnifyWithEvent:))]
        fn magnify(&self, event: &NSEvent) {
            let grown = 1.0 + event.magnification() as f32;
            self.pinch_event(event, if grown > 0.0 { grown } else { 1.0 }, 0.0);
        }

        #[unsafe(method(rotateWithEvent:))]
        fn rotate(&self, event: &NSEvent) {
            self.pinch_event(event, 1.0, -event.rotation().to_radians());
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let press = key_press(event);
            if self.ivars().field.borrow().is_none() {
                return with_host(|host| host.key_pressed(press));
            }
            self.ivars().pending_key.replace(Some(press));
            self.interpretKeyEvents(&NSArray::from_slice(&[event]));
            let left = self.ivars().pending_key.take();
            if let Some(press) = left.filter(|_| self.composed_range().is_none()) {
                with_host(|host| host.key_pressed(press));
            }
        }

        #[unsafe(method_id(inputContext))]
        fn input_context(&self) -> Option<Retained<NSTextInputContext>> {
            let writes = self.ivars().field.borrow().is_some();
            // SAFETY: `NSView` implements `inputContext`, which returns one or nil.
            let context = || unsafe { msg_send![super(self), inputContext] };
            writes.then(context).flatten()
        }

        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: `NSView` implements `hitTest:` with this signature.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|_| self.native_view_at(point).unwrap_or_else(|| self.retain().into_super()))
        }

        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            false
        }

        #[unsafe(method_id(accessibilityChildren))]
        fn accessibility_children(&self) -> Retained<NSArray<AnyObject>> {
            access::elements(self)
        }

        #[unsafe(method_id(accessibilityHitTest:))]
        fn accessibility_hit_test(&self, point: NSPoint) -> Retained<AnyObject> {
            access::element_at(self, point)
        }
    }

    unsafe impl NSTextInputClient for AratuView {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, text: &AnyObject, over: NSRange) {
            self.ivars().pending_key.take();
            let over = (over.location != NSNotFound as usize)
                .then(|| [over.location, over.end()].map(|at| at as i32));
            self.with_input_method(|host| host.text_typed(plain_text(text), over));
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command(&self, _command: Sel) {
            if let Some(press) = self.ivars().pending_key.take() {
                with_host(|host| host.key_pressed(press));
            }
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(&self, text: &AnyObject, _selected: NSRange, _over: NSRange) {
            self.ivars().pending_key.take();
            self.with_input_method(|host| host.composition_changed(plain_text(text)));
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            if let Some(composed) = self.composed_range().and_then(|range| self.text_in(range)) {
                self.with_input_method(|host| host.text_typed(composed.to_string(), None));
            }
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            let field = self.ivars().field.borrow();
            field.as_ref().map_or(NO_RANGE, |field| range_of(field.content.selection))
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            self.composed_range().unwrap_or(NO_RANGE)
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            self.composed_range().is_some()
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn substring(
            &self,
            range: NSRange,
            actual: NSRangePointer,
        ) -> Option<Retained<NSAttributedString>> {
            let text = self.text_in(range).filter(|_| !self.is_secret());
            if let (Some(text), Some(actual)) = (&text, NonNull::new(actual)) {
                let range = NSRange::new(range.location, text.length());
                // SAFETY: AppKit passes no pointer or one to a range it wants written.
                unsafe { actual.write(range) };
            }
            text.map(|text| NSAttributedString::from_nsstring(&text))
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect(&self, _range: NSRange, _actual: NSRangePointer) -> NSRect {
            let field = self.ivars().field.borrow();
            let caret = field.as_ref().map(|field| field.caret.map(f64::from));
            let [x, y, width, height] = caret.unwrap_or_default();
            self.to_screen(NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)))
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_at(&self, _point: NSPoint) -> usize {
            NSNotFound as usize
        }
    }
);

const NO_RANGE: NSRange = NSRange {
    location: NSNotFound as usize,
    length: 0,
};

fn range_of([one, other]: [i32; 2]) -> NSRange {
    let [one, other] = [one, other].map(|at| at.max(0) as usize);
    NSRange::from(one.min(other)..one.max(other))
}

fn plain_text(text: &AnyObject) -> String {
    let attributed = text.downcast_ref::<NSAttributedString>();
    if let Some(attributed) = attributed {
        return attributed.string().to_string();
    }
    let text = text.downcast_ref::<NSString>();
    text.map(ToString::to_string).unwrap_or_default()
}

fn key_press(event: &NSEvent) -> KeyPress {
    let held = event.modifierFlags();
    let text = |text: Option<Retained<NSString>>| text.map(|text| text.to_string());
    KeyPress {
        code: event.keyCode(),
        text: text(event.characters()).unwrap_or_default(),
        unmodified: text(event.charactersIgnoringModifiers()).unwrap_or_default(),
        shift: held.contains(NSEventModifierFlags::Shift),
        alt: held.contains(NSEventModifierFlags::Option),
        command: held.contains(NSEventModifierFlags::Command),
    }
}

impl AratuView {
    fn new(frame: NSRect, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ViewState::default());
        // SAFETY: `initWithFrame:` is the designated initializer of `NSView`.
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.setLayerContentsRedrawPolicy(NSViewLayerContentsRedrawPolicy::Never);
        let options = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | NSTrackingAreaOptions::InVisibleRect;
        let moves = NSTrackingArea::alloc();
        // SAFETY: the area belongs to the view, which answers `mouseMoved:`, and has no more to say.
        let moves = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                moves,
                NSRect::ZERO,
                options,
                Some(&view),
                None,
            )
        };
        view.addTrackingArea(&moves);
        view.ivars().preferences.set(preferences::preferences());
        preferences::observe_preferences(&view);
        view
    }

    fn current_geometry(&self) -> Option<Geometry> {
        let scale = self.window()?.backingScaleFactor();
        let size = self.bounds().size;
        let geometry = Geometry {
            width: (size.width * scale).round() as u32,
            height: (size.height * scale).round() as u32,
            scale: scale as f32,
            safe_area: [0.0; 4],
            bottom_bar: 0.0,
            dark: is_dark(&self.effectiveAppearance()),
            text_scale: 1.0,
            preferences: self.ivars().preferences.get(),
        };
        (geometry.width > 0 && geometry.height > 0).then_some(geometry)
    }

    fn attach(&self) {
        let Some(geometry) = self.current_geometry() else {
            return;
        };
        self.ivars().geometry.set(Some(geometry));
        let handle = AppKitWindowHandle::new(NonNull::from(self).cast());
        with_host(|host| host.attached(RawWindowHandle::AppKit(handle), geometry));
    }

    fn update_geometry(&self) {
        let shown = self.ivars().geometry.get();
        if let (Some(shown), Some(geometry)) = (shown, self.current_geometry())
            && shown != geometry
        {
            self.ivars().geometry.set(Some(geometry));
            notify_host(move |host| host.resized(geometry));
        }
    }

    fn native_view_at(&self, point: NSPoint) -> Option<Retained<NSView>> {
        // SAFETY: the window has the view in another, for as long as it is told of events.
        let around = unsafe { self.superview() };
        let own = self.convertPoint_fromView(point, around.as_deref());
        let (view, at) =
            ask_host(|host| host.native_view_at([own.x as f32, own.y as f32])).flatten()?;
        view.hit(at)
    }

    fn location_of(&self, event: &NSEvent) -> [f32; 2] {
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        [point.x as f32, point.y as f32]
    }

    fn mouse_event(&self, phase: TouchPhase, event: &NSEvent) {
        let touch = Touch {
            phase,
            finger: None,
            at: self.location_of(event),
            time: instant(event.timestamp()),
        };
        with_host(|host| host.touch(touch));
    }

    fn pinch_event(&self, event: &NSEvent, scale: f32, turn: f32) {
        let over = NSEventPhase::Ended | NSEventPhase::Cancelled;
        let at = self.location_of(event);
        with_host(|host| {
            if event.phase().intersects(over) {
                host.pinch_ended();
            } else {
                host.pinched(at, scale, turn);
            }
        });
    }

    fn to_screen(&self, rect: NSRect) -> NSRect {
        let rect = self.convertRect_toView(rect, None);
        let window = self.window();
        window.map_or(rect, |window| window.convertRectToScreen(rect))
    }

    fn with_input_method(&self, tells: impl FnOnce(&mut dyn Host)) {
        self.ivars().in_input_method.set(true);
        with_host(tells);
        self.ivars().in_input_method.set(false);
    }

    fn composed_range(&self) -> Option<NSRange> {
        let field = self.ivars().field.borrow();
        field.as_ref()?.content.composing.map(range_of)
    }

    fn is_secret(&self) -> bool {
        let field = self.ivars().field.borrow();
        field.as_ref().is_some_and(|field| field.secure)
    }

    fn text_in(&self, range: NSRange) -> Option<Retained<NSString>> {
        let field = self.ivars().field.borrow();
        let text = NSString::from_str(&field.as_ref()?.content.text);
        let end = range.end().min(text.length());
        (range.location < end).then(|| text.substringWithRange(NSRange::from(range.location..end)))
    }

    fn edit(&self, field: Option<EditedField>) {
        let context = self.inputContext();
        let composed = self.composed_range().is_some();
        let writes = field.is_some();
        self.ivars().field.replace(field);
        let composes = self.composed_range().is_some();
        if let Some(context) = &context {
            if composed && !composes && !self.ivars().in_input_method.get() {
                context.discardMarkedText();
            }
            if composes {
                context.invalidateCharacterCoordinates();
            }
        }
        if context.is_some() != writes
            && let Some(window) = self.window()
        {
            self.ivars().is_switching_context.set(true);
            window.makeFirstResponder(None);
            window.makeFirstResponder(Some(self));
            self.ivars().is_switching_context.set(false);
        }
    }
}

fn is_dark(appearance: &NSAppearance) -> bool {
    // SAFETY: AppKit's constants, there for as long as the process runs.
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let names = NSArray::from_slice(&[light, dark]);
    let best = appearance.bestMatchFromAppearancesWithNames(&names);
    best.is_some_and(|best| &*best == dark)
}

fn dress(mtm: MainThreadMarker) {
    let mut forced = None;
    with_host(|host| forced = host.forced_dark());
    // SAFETY: AppKit's constants, there for as long as the process runs.
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let name = forced.map(|is_dark| if is_dark { dark } else { light });
    let appearance = name.and_then(NSAppearance::appearanceNamed);
    NSApplication::sharedApplication(mtm).setAppearance(appearance.as_deref());
}

/// Asks the host again whether it is light or dark.
pub fn update_appearance() {
    after_host(|| {
        if let Some(mtm) = MainThreadMarker::new().filter(|_| VIEW.with_borrow(Option::is_some)) {
            dress(mtm);
        }
    });
}

struct DelegateState {
    options: WindowOptions,
    window: RefCell<Option<Retained<NSWindow>>>,
    is_visible: Cell<bool>,
    is_key: Cell<bool>,
    state: Cell<AppState>,
}

define_class!(
    // SAFETY: `NSObject` asks nothing of its subclasses, and `Delegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuDelegate"]
    #[ivars = DelegateState]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _: &NSNotification) {
            self.open_window();
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _: &NSNotification) {
            self.set_state(AppState::Hidden);
        }

        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn restores_securely(&self, _: &NSApplication) -> bool {
            true
        }

        #[unsafe(method(application:openURLs:))]
        fn opens(&self, _: &NSApplication, urls: &NSArray<NSURL>) {
            for link in urls.iter().filter_map(|url| url.absoluteString()) {
                let link = link.to_string();
                notify_host(move |host| host.link_opened(&link));
            }
        }

        #[unsafe(method(application:continueUserActivity:restorationHandler:))]
        fn goes_on(&self, _: &NSApplication, activity: &AnyObject, _: *const AnyObject) -> bool {
            // SAFETY: an `NSUserActivity` has this property, which is nil if it is not of the web.
            let url: Option<Retained<NSURL>> = unsafe { msg_send![activity, webpageURL] };
            let link = url.and_then(|url| url.absoluteString());
            let is_of_web = link.is_some();
            if let Some(link) = link.map(|link| link.to_string()) {
                notify_host(move |host| host.link_opened(&link));
            }
            is_of_web
        }
    }

    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowWillClose:))]
        fn will_close(&self, _: &NSNotification) {
            self.set_state(AppState::Hidden);
            stop();
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn became_key(&self, _: &NSNotification) {
            self.ivars().is_key.set(true);
            self.update_state();
        }

        #[unsafe(method(windowDidResignKey:))]
        fn resigned_key(&self, _: &NSNotification) {
            self.ivars().is_key.set(false);
            self.update_state();
        }

        #[unsafe(method(windowDidChangeOcclusionState:))]
        fn occlusion_changed(&self, _: &NSNotification) {
            if let Some(window) = self.window() {
                self.update_visibility(&window);
            }
        }
    }

    impl Delegate {
        #[unsafe(method(checkVisibility))]
        fn check_visibility(&self) {
            if let Some(window) = self.window() {
                self.ivars().is_key.set(window.isKeyWindow());
                self.update_visibility(&window);
            }
        }
    }
);

impl Delegate {
    fn new(opening: WindowOptions, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateState {
            options: opening,
            window: RefCell::default(),
            is_visible: Cell::new(true),
            is_key: Cell::new(false),
            state: Cell::new(AppState::Inactive),
        });
        // SAFETY: `init` is the designated initializer of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }

    fn open_window(&self) {
        let mtm = self.mtm();
        let app = NSApplication::sharedApplication(mtm);
        let opening = &self.ivars().options;
        app.setMainMenu(Some(&menu::menu_bar(&opening.title, mtm)));
        NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);

        let mut style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable;
        style.set(NSWindowStyleMask::Resizable, opening.resizable);
        let [width, height] = opening.size.map(f64::from);
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(width, height));
        let window = NSWindow::alloc(mtm);
        // SAFETY: the window is not released when it closes, as it is owned here.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                window,
                frame,
                style,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitle(&NSString::from_str(&opening.title));
        window.setRestorable(false);
        if let Some([width, height]) = opening.min_size {
            window.setContentMinSize(NSSize::new(width.into(), height.into()));
        }
        dress(mtm);
        let view = AratuView::new(frame, mtm);
        window.setContentView(Some(&view));
        window.makeFirstResponder(Some(&view));
        window.setDelegate(Some(ProtocolObject::from_ref(self)));
        window.center();
        VIEW.set(Some(view.clone()));
        self.ivars().window.replace(Some(window.clone()));

        view.attach();
        if parent_id() != LAUNCHD {
            #[expect(
                deprecated,
                reason = "what another process started comes to the front no other way"
            )]
            app.activateIgnoringOtherApps(true);
        }
        window.makeKeyAndOrderFront(None);
        let nothing: Option<&AnyObject> = None;
        // SAFETY: `checkVisibility` takes nothing, and the run loop keeps the delegate until it is over.
        unsafe {
            let () = msg_send![
                self,
                performSelector: sel!(checkVisibility),
                withObject: nothing,
                afterDelay: FIRST_CHECK_DELAY
            ];
        }
    }

    fn window(&self) -> Option<Retained<NSWindow>> {
        self.ivars().window.borrow().clone()
    }

    fn update_visibility(&self, window: &NSWindow) {
        let seen = window.occlusionState();
        let seen = seen.contains(NSWindowOcclusionState::Visible);
        self.ivars().is_visible.set(seen);
        self.update_state();
    }

    fn update_state(&self) {
        let state = self.ivars();
        self.set_state(match (state.is_visible.get(), state.is_key.get()) {
            (false, _) => AppState::Hidden,
            (true, true) => AppState::Active,
            (true, false) => AppState::Inactive,
        });
    }

    fn set_state(&self, standing: AppState) {
        if self.ivars().state.replace(standing) != standing {
            notify_host(move |host| host.state_changed(standing));
        }
    }
}
