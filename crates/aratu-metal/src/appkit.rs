//! The macOS side of the shell: the app's one window, and what it tells its owner.

mod access;
mod menu;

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

use crate::gpu::Error;
use crate::host::{
    FieldText, Geometry, Host, Press, Standing, TouchPhase, ask, set_host, tell, with_host,
};

pub use access::{access_changed, is_read_aloud, read_again, screen_changed};

/// How far a wheel scrolls for each of its lines, in points.
const WHEEL_LINE: f64 = 40.0;
/// The number of the mouse's button that goes back.
const BACK_BUTTON: isize = 3;
/// The process that starts what is opened through the system, which brings it to the front itself.
const LAUNCHD: u32 = 1;
/// When the window is first looked at, in seconds after it opens: only changes are told.
const FIRST_LOOK: f64 = 1.0;

/// The window an app opens with.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    pub title: String,
    pub size: [f32; 2],
    pub resizable: bool,
}

/// A field that input methods write in: what it holds, unless it is secret, and where its caret is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub holds: FieldText,
    pub secure: bool,
    pub caret: [f32; 4],
}

thread_local! {
    static VIEW: RefCell<Option<Retained<Surface>>> = const { RefCell::new(None) };
}

/// Calls the host's `refreshed`, for a clock.
pub fn refresh() {
    with_host(|host| host.refreshed());
}

/// Has input methods write in a field from now on, or in none: they rest while there is none.
pub fn edit(field: Option<Field>) {
    if let Some(view) = VIEW.with_borrow(Clone::clone) {
        view.edit(field);
    }
}

/// Has `run` return, once what led here is over.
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

/// Opens the app's window, which reports to `host`, until it closes or `stop` is called.
pub fn run(opening: Opening, host: Box<dyn Host>) -> Result<(), Error> {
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
    with_host(|host| host.ended());
    set_host(None);
    Ok(())
}

/// What the view was last known to be like, and what is written in it.
#[derive(Default)]
struct SurfaceState {
    geometry: Cell<Option<Geometry>>,
    field: RefCell<Option<Field>>,
    press: RefCell<Option<Press>>,
    writing: Cell<bool>,
}

define_class!(
    // SAFETY: `NSView` may be subclassed, and `Surface` has no `Drop`.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuView"]
    #[ivars = SurfaceState]
    struct Surface;

    unsafe impl NSObjectProtocol for Surface {}

    impl Surface {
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

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: `NSView` implements `setFrameSize:` with this signature.
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.measure();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            // SAFETY: `NSView` implements the method, which takes nothing.
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.measure();
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.measure();
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.point(TouchPhase::Began, event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.point(TouchPhase::Moved, event);
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.point(TouchPhase::Moved, event);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.point(TouchPhase::Ended, event);
        }

        #[unsafe(method(otherMouseDown:))]
        fn other_mouse_down(&self, event: &NSEvent) {
            if event.buttonNumber() == BACK_BUTTON {
                with_host(|host| {
                    host.back();
                });
            }
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let line = match event.hasPreciseScrollingDeltas() {
                true => 1.0,
                false => WHEEL_LINE,
            };
            let by = [event.scrollingDeltaX(), event.scrollingDeltaY()];
            let at = self.place_of(event);
            with_host(|host| host.scrolled(at, by.map(|by| (by * line) as f32)));
        }

        #[unsafe(method(magnifyWithEvent:))]
        fn magnify(&self, event: &NSEvent) {
            let grown = 1.0 + event.magnification() as f32;
            self.spread(event, if grown > 0.0 { grown } else { 1.0 }, 0.0);
        }

        #[unsafe(method(rotateWithEvent:))]
        fn rotate(&self, event: &NSEvent) {
            self.spread(event, 1.0, -event.rotation().to_radians());
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let press = press_of(event);
            if self.ivars().field.borrow().is_none() {
                return with_host(|host| host.pressed(press));
            }
            self.ivars().press.replace(Some(press));
            self.interpretKeyEvents(&NSArray::from_slice(&[event]));
            let left = self.ivars().press.take();
            if let Some(press) = left.filter(|_| self.composing().is_none()) {
                with_host(|host| host.pressed(press));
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
            hit.map(|_| self.guest_at(point).unwrap_or_else(|| self.retain().into_super()))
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

    unsafe impl NSTextInputClient for Surface {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, text: &AnyObject, over: NSRange) {
            self.ivars().press.take();
            let over = (over.location != NSNotFound as usize)
                .then(|| [over.location, over.end()].map(|at| at as i32));
            self.write(|host| host.typed(plain(text), over));
        }

        #[unsafe(method(doCommandBySelector:))]
        fn do_command(&self, _command: Sel) {
            if let Some(press) = self.ivars().press.take() {
                with_host(|host| host.pressed(press));
            }
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked_text(&self, text: &AnyObject, _selected: NSRange, _over: NSRange) {
            self.ivars().press.take();
            self.write(|host| host.composed(plain(text)));
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            if let Some(composed) = self.composing().and_then(|range| self.text_in(range)) {
                self.write(|host| host.typed(composed.to_string(), None));
            }
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            let field = self.ivars().field.borrow();
            field.as_ref().map_or(NOWHERE, |field| range_of(field.holds.selection))
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            self.composing().unwrap_or(NOWHERE)
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            self.composing().is_some()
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

const NOWHERE: NSRange = NSRange {
    location: NSNotFound as usize,
    length: 0,
};

/// The range between two places in a text, whichever comes first.
fn range_of([one, other]: [i32; 2]) -> NSRange {
    let [one, other] = [one, other].map(|at| at.max(0) as usize);
    NSRange::from(one.min(other)..one.max(other))
}

/// What an input method writes, which is a string with attributes or without.
fn plain(text: &AnyObject) -> String {
    let attributed = text.downcast_ref::<NSAttributedString>();
    if let Some(attributed) = attributed {
        return attributed.string().to_string();
    }
    let text = text.downcast_ref::<NSString>();
    text.map(ToString::to_string).unwrap_or_default()
}

fn press_of(event: &NSEvent) -> Press {
    let held = event.modifierFlags();
    let text = |text: Option<Retained<NSString>>| text.map(|text| text.to_string());
    Press {
        code: event.keyCode(),
        text: text(event.characters()).unwrap_or_default(),
        plain: text(event.charactersIgnoringModifiers()).unwrap_or_default(),
        shift: held.contains(NSEventModifierFlags::Shift),
        alt: held.contains(NSEventModifierFlags::Option),
        command: held.contains(NSEventModifierFlags::Command),
    }
}

impl Surface {
    fn new(frame: NSRect, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(SurfaceState::default());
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
        view
    }

    /// What the view is like now; nothing while it has no window or no size.
    fn look(&self) -> Option<Geometry> {
        let scale = self.window()?.backingScaleFactor();
        let size = self.bounds().size;
        let geometry = Geometry {
            width: (size.width * scale).round() as u32,
            height: (size.height * scale).round() as u32,
            scale: scale as f32,
            safe_area: [0.0; 4],
            dark: is_dark(&self.effectiveAppearance()),
            text_scale: 1.0,
        };
        (geometry.width > 0 && geometry.height > 0).then_some(geometry)
    }

    /// Gives the host the view to draw in.
    fn attach(&self) {
        let Some(geometry) = self.look() else { return };
        self.ivars().geometry.set(Some(geometry));
        let handle = AppKitWindowHandle::new(NonNull::from(self).cast());
        with_host(|host| host.attached(RawWindowHandle::AppKit(handle), geometry));
    }

    /// Tells the host what the view is like, when it has it and that changed.
    fn measure(&self) {
        let shown = self.ivars().geometry.get();
        if let (Some(shown), Some(geometry)) = (shown, self.look())
            && shown != geometry
        {
            self.ivars().geometry.set(Some(geometry));
            tell(move |host| host.resized(geometry));
        }
    }

    /// Who in a guest takes what is done at a point of what the view is in, if one is there.
    fn guest_at(&self, point: NSPoint) -> Option<Retained<NSView>> {
        // SAFETY: the window has the view in another, for as long as it is told of events.
        let around = unsafe { self.superview() };
        let own = self.convertPoint_fromView(point, around.as_deref());
        let (guest, at) = ask(|host| host.guest_at([own.x as f32, own.y as f32])).flatten()?;
        guest.hit(at)
    }

    /// Where an event is, in points from the view's top left corner.
    fn place_of(&self, event: &NSEvent) -> [f32; 2] {
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        [point.x as f32, point.y as f32]
    }

    fn point(&self, phase: TouchPhase, event: &NSEvent) {
        let [x, y] = self.place_of(event);
        with_host(|host| host.touch(phase, None, x, y));
    }

    fn spread(&self, event: &NSEvent, scale: f32, turn: f32) {
        let over = NSEventPhase::Ended | NSEventPhase::Cancelled;
        let at = self.place_of(event);
        with_host(|host| match event.phase().intersects(over) {
            true => host.spread_ended(),
            false => host.spread(at, scale, turn),
        });
    }

    /// A rectangle of the view's on the screen, as readers and input methods take it.
    fn to_screen(&self, rect: NSRect) -> NSRect {
        let rect = self.convertRect_toView(rect, None);
        let window = self.window();
        window.map_or(rect, |window| window.convertRectToScreen(rect))
    }

    /// Tells the host what an input method wrote, which that method then need not be told.
    fn write(&self, tells: impl FnOnce(&mut dyn Host)) {
        self.ivars().writing.set(true);
        with_host(tells);
        self.ivars().writing.set(false);
    }

    /// The range of the text an input method is not done with.
    fn composing(&self) -> Option<NSRange> {
        let field = self.ivars().field.borrow();
        field.as_ref()?.holds.composing.map(range_of)
    }

    fn is_secret(&self) -> bool {
        let field = self.ivars().field.borrow();
        field.as_ref().is_some_and(|field| field.secure)
    }

    /// What the field holds in a range, as far as it goes.
    fn text_in(&self, range: NSRange) -> Option<Retained<NSString>> {
        let field = self.ivars().field.borrow();
        let text = NSString::from_str(&field.as_ref()?.holds.text);
        let end = range.end().min(text.length());
        (range.location < end).then(|| text.substringWithRange(NSRange::from(range.location..end)))
    }

    fn edit(&self, field: Option<Field>) {
        let context = self.inputContext();
        let composed = self.composing().is_some();
        let writes = field.is_some();
        self.ivars().field.replace(field);
        let composes = self.composing().is_some();
        if let Some(context) = &context {
            if composed && !composes && !self.ivars().writing.get() {
                context.discardMarkedText();
            }
            if composes {
                context.invalidateCharacterCoordinates();
            }
        }
        if context.is_some() != writes
            && let Some(window) = self.window()
        {
            window.makeFirstResponder(None);
            window.makeFirstResponder(Some(self));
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

struct DelegateState {
    opening: Opening,
    window: RefCell<Option<Retained<NSWindow>>>,
    seen: Cell<bool>,
    keyed: Cell<bool>,
    standing: Cell<Standing>,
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
            self.open();
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _: &NSNotification) {
            self.stand(Standing::Hidden);
        }

        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn restores_securely(&self, _: &NSApplication) -> bool {
            true
        }

        #[unsafe(method(application:openURLs:))]
        fn opens(&self, _: &NSApplication, urls: &NSArray<NSURL>) {
            for link in urls.iter().filter_map(|url| url.absoluteString()) {
                let link = link.to_string();
                tell(move |host| host.opened(&link));
            }
        }
    }

    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowWillClose:))]
        fn will_close(&self, _: &NSNotification) {
            self.stand(Standing::Hidden);
            stop();
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn became_key(&self, _: &NSNotification) {
            self.ivars().keyed.set(true);
            self.look_around();
        }

        #[unsafe(method(windowDidResignKey:))]
        fn resigned_key(&self, _: &NSNotification) {
            self.ivars().keyed.set(false);
            self.look_around();
        }

        #[unsafe(method(windowDidChangeOcclusionState:))]
        fn occlusion_changed(&self, _: &NSNotification) {
            if let Some(window) = self.window() {
                self.see(&window);
            }
        }
    }

    impl Delegate {
        #[unsafe(method(firstLook))]
        fn first_look(&self) {
            if let Some(window) = self.window() {
                self.ivars().keyed.set(window.isKeyWindow());
                self.see(&window);
            }
        }
    }
);

impl Delegate {
    fn new(opening: Opening, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateState {
            opening,
            window: RefCell::default(),
            seen: Cell::new(true),
            keyed: Cell::new(true),
            standing: Cell::new(Standing::Active),
        });
        // SAFETY: `init` is the designated initializer of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }

    /// Opens the window with its first frame drawn, so that it is never seen empty.
    fn open(&self) {
        let mtm = self.mtm();
        let app = NSApplication::sharedApplication(mtm);
        let opening = &self.ivars().opening;
        app.setMainMenu(Some(&menu::bar(&opening.title, mtm)));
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
        let mut has_dark = false;
        with_host(|host| has_dark = host.has_dark());
        if !has_dark {
            // SAFETY: AppKit's constant, there for as long as the process runs.
            let light = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua });
            window.setAppearance(light.as_deref());
        }
        let view = Surface::new(frame, mtm);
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
        // SAFETY: `firstLook` takes nothing, and the run loop keeps the delegate until it is over.
        unsafe {
            msg_send![self, performSelector: sel!(firstLook), withObject: nothing, afterDelay: FIRST_LOOK]
        }
    }

    fn window(&self) -> Option<Retained<NSWindow>> {
        self.ivars().window.borrow().clone()
    }

    fn see(&self, window: &NSWindow) {
        let seen = window.occlusionState();
        let seen = seen.contains(NSWindowOcclusionState::Visible);
        self.ivars().seen.set(seen);
        self.look_around();
    }

    /// Tells where the app stands, from whether its window has the keys and can be seen.
    fn look_around(&self) {
        let state = self.ivars();
        self.stand(match (state.seen.get(), state.keyed.get()) {
            (false, _) => Standing::Hidden,
            (true, true) => Standing::Active,
            (true, false) => Standing::Inactive,
        });
    }

    fn stand(&self, standing: Standing) {
        if self.ivars().standing.replace(standing) != standing {
            tell(move |host| host.stands(standing));
        }
    }
}
