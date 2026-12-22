//! Views of the app's among the layers of the scene: the app makes them, the scene places them.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use aratu_scene::{Guest, Layer, Placement, QuadStyle, Rect};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, Message, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_quartz_core::CALayer;
use raw_window_handle::RawWindowHandle;

use crate::boxes;
use crate::gpu::Error;
use crate::layers::{Placed, follow, turn};
use crate::slide;

use system::View;

/// What a view does as what it is in gets another size, to UIKit and AppKit alike: go along in its
/// width and its height, or stay as it is.
const FILLS: usize = 1 << 1 | 1 << 4;
const NOTHING: usize = 0;

#[cfg(target_os = "ios")]
mod system {
    use objc2::class;

    use super::*;

    pub(crate) use crate::uikit::View;

    /// A view to put others in, with its own place told by its corner.
    pub(super) fn wrapper(main: MainThreadMarker) -> Retained<View> {
        let _ = main;
        // SAFETY: a plain view, made on the main thread.
        let view: Retained<View> = unsafe { msg_send![class!(UIView), new] };
        layer_of(&view).setAnchorPoint(CGPoint { x: 0.0, y: 0.0 });
        view
    }

    pub(super) fn frame(view: &View, at: CGPoint, size: CGSize) {
        let origin = CGPoint { x: 0.0, y: 0.0 };
        // SAFETY: `UIView` has these setters, and its layer is placed by its corner.
        let _: () = unsafe { msg_send![view, setBounds: CGRect { origin, size }] };
        layer_of(view).setPosition(at);
    }

    pub(super) fn window_view(window: RawWindowHandle) -> Option<Retained<View>> {
        let RawWindowHandle::UiKit(handle) = window else {
            return None;
        };
        // SAFETY: the handle names the window's `UIView`, which its host keeps alive.
        let view: &AnyObject = unsafe { handle.ui_view.cast().as_ref() };
        view.retain().downcast().ok()
    }
}

#[cfg(target_os = "macos")]
mod system {
    use objc2::{MainThreadOnly, define_class};
    use objc2_app_kit::{NSResponder, NSViewLayerContentsRedrawPolicy};
    use objc2_foundation::NSObject;

    use super::*;

    pub(crate) use objc2_app_kit::NSView as View;

    define_class!(
        // SAFETY: `NSView` may be subclassed, and `Wrapper` has no `Drop`.
        #[unsafe(super(View, NSResponder, NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "AratuWrapper"]
        struct Wrapper;

        impl Wrapper {
            #[unsafe(method(isFlipped))]
            fn is_flipped(&self) -> bool {
                true
            }

            #[unsafe(method(wantsUpdateLayer))]
            fn wants_update_layer(&self) -> bool {
                true
            }
        }
    );

    /// A view to put others in, whose places are from its top left corner.
    pub(super) fn wrapper(main: MainThreadMarker) -> Retained<View> {
        // SAFETY: `init` is inherited from `NSView`, which has it.
        let view: Retained<Wrapper> = unsafe { msg_send![Wrapper::alloc(main), init] };
        view.setLayerContentsRedrawPolicy(NSViewLayerContentsRedrawPolicy::Never);
        view.setWantsLayer(true);
        view.into_super()
    }

    pub(super) fn frame(view: &View, at: CGPoint, size: CGSize) {
        view.setFrame(CGRect { origin: at, size });
    }

    pub(super) fn window_view(window: RawWindowHandle) -> Option<Retained<View>> {
        let RawWindowHandle::AppKit(handle) = window else {
            return None;
        };
        // SAFETY: the handle names the window's `NSView`, which its host keeps alive.
        let view: &AnyObject = unsafe { handle.ns_view.cast().as_ref() };
        view.retain().downcast().ok()
    }
}

fn layer_of(view: &View) -> Retained<CALayer> {
    // SAFETY: a `UIView` always has a layer, and an `NSView` that wants one does.
    unsafe { msg_send![view, layer] }
}

/// Puts a view in another, and its layer in that one's the right way up: AppKit would, but only as it
/// next displays them.
fn add(to: &View, view: &View, resizes: usize) {
    // SAFETY: `UIView` and `NSView` have both, and this is the main thread, where views are.
    unsafe {
        let _: () = msg_send![view, setAutoresizingMask: resizes];
        let _: () = msg_send![to, addSubview: view];
    }
    #[cfg(target_os = "macos")]
    {
        view.setWantsLayer(true);
        let layer = layer_of(view);
        layer.setGeometryFlipped(view.isFlipped() != to.isFlipped());
        layer_of(to).addSublayer(&layer);
    }
}

fn bounds_of(view: &View) -> CGRect {
    // SAFETY: `UIView` and `NSView` have it.
    unsafe { msg_send![view, bounds] }
}

/// What makes a view, if there is one to make.
type Make = Box<dyn FnOnce(MainThreadMarker) -> Option<Retained<View>>>;

/// A view of UIKit's or AppKit's that an app brings, made once what it is for shows; by default,
/// nothing.
#[derive(Default)]
pub struct NativeView(Option<Make>);

impl std::fmt::Debug for NativeView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NativeView")
    }
}

impl NativeView {
    /// `make` gives a `UIView` or an `NSView`, of any class; anything else shows nothing.
    pub fn new<V>(make: impl FnOnce(MainThreadMarker) -> Retained<V> + 'static) -> Self
    where
        V: Message + AsRef<AnyObject>,
    {
        Self(Some(Box::new(move |main| {
            let made = make(main);
            let made: &AnyObject = (*made).as_ref();
            made.retain().downcast().ok()
        })))
    }

    /// Has `around` call, once, what makes the view.
    pub fn within(self, around: impl FnOnce(&mut dyn FnMut()) + 'static) -> Self {
        let Some(make) = self.0 else {
            return self;
        };
        Self(Some(Box::new(move |main| {
            let (mut make, mut view) = (Some(make), None);
            around(&mut || view = make.take().and_then(|make| make(main)));
            view
        })))
    }
}

/// How the scene has a view: where, how large and how round, and over how many layers.
#[derive(Clone, Copy, PartialEq)]
struct Pose {
    place: Placement,
    rect: Rect,
    style: QuadStyle,
    depth: usize,
}

/// The app's view, in one of ours that is its box, in another that cuts it.
struct Seat {
    clipper: Retained<View>,
    holder: Retained<View>,
    pose: Cell<Option<Pose>>,
}

impl Seat {
    fn new(view: &View, main: MainThreadMarker) -> Self {
        let (clipper, holder) = (system::wrapper(main), system::wrapper(main));
        let nothing = CGSize {
            width: 0.0,
            height: 0.0,
        };
        system::frame(view, CGPoint { x: 0.0, y: 0.0 }, nothing);
        add(&holder, view, FILLS);
        add(&clipper, &holder, NOTHING);
        Self {
            clipper,
            holder,
            pose: Cell::new(None),
        }
    }

    fn take(&self, pose: Pose) {
        let before = self.pose.replace(Some(pose));
        if before == Some(pose) {
            return;
        }
        let point = |x: f32, y: f32| CGPoint {
            x: f64::from(x),
            y: f64::from(y),
        };
        let size = |rect: Rect| CGSize {
            width: f64::from(rect.w),
            height: f64::from(rect.h),
        };
        let (clipper, holder) = (layer_of(&self.clipper), layer_of(&self.holder));
        let Pose { place, rect, .. } = pose;
        let clip = place.clip.unwrap_or_default();
        system::frame(&self.clipper, point(clip.x, clip.y), size(clip));
        clipper.setMasksToBounds(place.clip.is_some());
        clipper.setOpacity(place.opacity);
        clipper.setZPosition(pose.depth as f64 + 0.5);

        let placed = Placed::of(&place, [rect.x, rect.y]);
        let [x, y] = placed.position;
        system::frame(&self.holder, point(x, y), size(rect));
        holder.setAffineTransform(turn(placed.transform));
        let was = before.map_or(QuadStyle::default(), |before| before.style);
        let (radius, corners) = (pose.style.corner_radius(), pose.style.rounded());
        boxes::round(&holder, radius, was.rounded(), corners, rect);
        holder.setMasksToBounds(radius > 0.0);
        if let Some(before) = before {
            let from = Placed::of(&before.place, [before.rect.x, before.rect.y]);
            slide::moved(&clipper, before.place.clip.unwrap_or_default(), clip);
            slide::shifted(&holder, from.position, placed.position);
        }
    }

    /// Has the view be out of the way of the system while nobody sees it.
    fn hide(&self, hidden: bool) {
        // SAFETY: `UIView` and `NSView` have it.
        unsafe { msg_send![&*self.clipper, setHidden: hidden] }
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        // SAFETY: `UIView` and `NSView` have it, and views are let go of where they were made.
        let _: () = unsafe { msg_send![&*self.clipper, removeFromSuperview] };
    }
}

/// The view with the layers of the scene, and with the app's views among them by their numbers.
pub struct Stage {
    view: Retained<View>,
    seats: RefCell<HashMap<u32, Seat>>,
    main: MainThreadMarker,
}

impl Stage {
    /// A stage in no window, for tests and screenshots.
    pub fn alone(main: MainThreadMarker) -> Rc<Self> {
        Rc::new(Self {
            view: system::wrapper(main),
            seats: RefCell::default(),
            main,
        })
    }

    /// A stage over all of a window's view, whatever size it takes.
    pub(crate) fn new(window: RawWindowHandle) -> Result<Rc<Self>, Error> {
        let main = MainThreadMarker::new().ok_or(Error::NotTheMainThread)?;
        let host = system::window_view(window).ok_or(Error::UnsupportedWindow)?;
        let stage = Self::alone(main);
        add(&host, &stage.view, NOTHING);
        stage.resize(bounds_of(&host).size);
        #[cfg(target_os = "ios")]
        // SAFETY: `UIView` has it; who a touch is for is asked of the scene.
        let _: () = unsafe { msg_send![&*stage.view, setUserInteractionEnabled: false] };
        Ok(stage)
    }

    pub(crate) fn layer(&self) -> Retained<CALayer> {
        layer_of(&self.view)
    }

    pub(crate) fn resize(&self, size: CGSize) {
        system::frame(&self.view, CGPoint { x: 0.0, y: 0.0 }, size);
    }

    /// Brings the view a guest is known by a number with, or lets go of the one it had.
    pub fn follow(&self, number: u32, view: Option<NativeView>) {
        let made = view.and_then(|view| (view.0?)(self.main));
        let seat = made.map(|view| Seat::new(&view, self.main));
        if let Some(seat) = &seat {
            add(&self.view, &seat.clipper, NOTHING);
        }
        let before = match seat {
            Some(seat) => self.seats.borrow_mut().insert(number, seat),
            None => self.seats.borrow_mut().remove(&number),
        };
        drop(before);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.seats.borrow().is_empty()
    }

    /// Puts a guest's view where its layer has it, over so many layers.
    pub(crate) fn place(
        &self,
        guest: &Guest,
        layer: &Layer,
        depth: usize,
        tracked: bool,
        scale: f32,
    ) {
        let seats = self.seats.borrow();
        let Some(seat) = seats.get(&guest.number) else {
            return;
        };
        let Guest { rect, style, .. } = *guest;
        let place = layer.placement();
        seat.take(Pose {
            place,
            rect,
            style,
            depth,
        });
        let is_cut = place.clip.is_some_and(|clip| clip.w.min(clip.h) <= 0.0);
        seat.hide(layer.track().is_none() && (is_cut || place.opacity <= 0.0));
        if tracked {
            let (clipper, holder) = (layer_of(&seat.clipper), layer_of(&seat.holder));
            follow(
                &holder,
                Some(&clipper),
                layer.track(),
                scale,
                [rect.x, rect.y],
            );
        }
    }

    /// The view that has all of a guest's, for the system to look for who a touch is for.
    pub fn view_of(&self, number: u32) -> Option<Seated> {
        let seats = self.seats.borrow();
        seats.get(&number).map(|seat| Seated(seat.holder.clone()))
    }
}

/// A view that has all of a guest's.
#[derive(Clone, Debug, PartialEq)]
pub struct Seated(Retained<View>);

impl Seated {
    pub(crate) fn view(&self) -> &View {
        &self.0
    }

    /// Who in it takes what the user does at a point of it, if anybody.
    #[cfg(target_os = "ios")]
    pub(crate) fn hit(
        &self,
        [x, y]: [f32; 2],
        event: Option<&AnyObject>,
    ) -> Option<Retained<View>> {
        let point = CGPoint {
            x: f64::from(x),
            y: f64::from(y),
        };
        // SAFETY: `UIView` has it, with a point of its own and the event being delivered.
        let hit: Option<Retained<View>> =
            unsafe { msg_send![&*self.0, hitTest: point, withEvent: event] };
        hit.filter(|hit| *hit != self.0)
    }

    /// As above; what AppKit is asked with is a point of the view it is in.
    #[cfg(target_os = "macos")]
    pub(crate) fn hit(&self, [x, y]: [f32; 2]) -> Option<Retained<View>> {
        let point = CGPoint {
            x: f64::from(x),
            y: f64::from(y),
        };
        // SAFETY: the view around it is alive as long as it has it.
        let around = unsafe { self.0.superview() };
        let hit = self
            .0
            .hitTest(self.0.convertPoint_toView(point, around.as_deref()));
        hit.filter(|hit| *hit != self.0)
    }
}
