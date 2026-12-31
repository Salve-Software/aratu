//! Native views placed between the layers of a scene.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use aratu_scene::{
    Clip, GlassGroup, Layer, Material, NativeViewFrame, Placement, QuadStyle, Radii, Rect,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, Message, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_quartz_core::CALayer;
use raw_window_handle::RawWindowHandle;

use crate::gpu::Error;
use crate::layers::corners::{CornerLayers, Window};
use crate::layers::placement::{NodePlacement, play_track, to_affine_transform, to_point};
use crate::materials::{JoinedGlass, MaterialView};
use crate::rounding::{self, Rounding};
use crate::slide;

use system::View;

// The same bits in `UIViewAutoresizing` and `NSAutoresizingMaskOptions`: flexible width and height.
pub(crate) const FLEXIBLE_SIZE: usize = 1 << 1 | 1 << 4;
const FIXED_SIZE: usize = 0;

#[cfg(target_os = "ios")]
pub(crate) mod system {
    use objc2::class;
    use objc2_foundation::NSArray;

    use super::{
        AnyObject, CGPoint, CGRect, CGSize, MainThreadMarker, Message, RawWindowHandle, Retained,
        layer_of, msg_send,
    };

    pub(crate) use crate::uikit::View;

    pub(crate) fn plain_view(main: MainThreadMarker) -> Retained<View> {
        let _ = main;
        // SAFETY: a plain view, created on the main thread.
        let view: Retained<View> = unsafe { msg_send![class!(UIView), new] };
        layer_of(&view).setAnchorPoint(CGPoint { x: 0.0, y: 0.0 });
        view
    }

    pub(super) fn set_frame(view: &View, at: CGPoint, size: CGSize) {
        let origin = CGPoint { x: 0.0, y: 0.0 };
        // SAFETY: `UIView` has these setters, and its layer is placed by its corner.
        let _: () = unsafe { msg_send![view, setBounds: CGRect { origin, size }] };
        layer_of(view).setPosition(at);
    }

    pub(super) fn show_part(view: &View, part: CGRect) {
        // SAFETY: as above.
        let _: () = unsafe { msg_send![view, setBounds: part] };
        layer_of(view).setPosition(part.origin);
    }

    pub(super) fn first_responder_in(view: &View) -> Option<Retained<View>> {
        // SAFETY: `UIView` has both, and its subviews are views.
        let (is_first, inside): (bool, Retained<NSArray<View>>) =
            unsafe { (msg_send![view, isFirstResponder], msg_send![view, subviews]) };
        if is_first {
            return Some(view.retain());
        }
        inside.iter().find_map(|view| first_responder_in(&view))
    }

    pub(super) fn place_in(of: &View, around: &View) -> CGRect {
        // SAFETY: `UIView` has both, and the two are in one window.
        unsafe {
            let own: CGRect = msg_send![of, bounds];
            msg_send![of, convertRect: own, toView: around]
        }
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
pub(crate) mod system {
    use objc2::{MainThreadOnly, define_class};
    use objc2_app_kit::{NSResponder, NSViewLayerContentsRedrawPolicy};
    use objc2_foundation::NSObject;

    use super::{
        AnyObject, CGPoint, CGRect, CGSize, MainThreadMarker, Message, RawWindowHandle, Retained,
        msg_send,
    };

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

    pub(crate) fn plain_view(main: MainThreadMarker) -> Retained<View> {
        // SAFETY: `init` is inherited from `NSView`, which has it.
        let view: Retained<Wrapper> = unsafe { msg_send![Wrapper::alloc(main), init] };
        view.setLayerContentsRedrawPolicy(NSViewLayerContentsRedrawPolicy::Never);
        view.setWantsLayer(true);
        view.into_super()
    }

    pub(super) fn set_frame(view: &View, at: CGPoint, size: CGSize) {
        view.setFrame(CGRect { origin: at, size });
    }

    pub(super) fn show_part(view: &View, part: CGRect) {
        view.setFrame(part);
        view.setBoundsOrigin(part.origin);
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

pub(crate) fn layer_of(view: &View) -> Retained<CALayer> {
    // SAFETY: a `UIView` always has a layer, and an `NSView` that wants one does.
    unsafe { msg_send![view, layer] }
}

impl Window for Retained<View> {
    fn layer(&self) -> Retained<CALayer> {
        layer_of(self)
    }

    fn show(&self, part: CGRect) {
        system::show_part(self, part);
    }
}

pub(crate) fn add_subview(to: &View, view: &View, autoresizing: usize) {
    // SAFETY: `UIView` and `NSView` have both, and this is the main thread, where views are.
    unsafe {
        let _: () = msg_send![view, setAutoresizingMask: autoresizing];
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

fn size_of(rect: Rect) -> CGSize {
    CGSize {
        width: f64::from(rect.w),
        height: f64::from(rect.h),
    }
}

type CreateView = Box<dyn FnOnce(MainThreadMarker) -> Option<Retained<View>>>;

#[derive(Default)]
enum Shows {
    #[default]
    Nothing,
    View(CreateView),
    Material(Material),
}

/// A `UIView` or `NSView` provided by the app, created when it is first shown. The default shows
/// nothing.
#[derive(Default)]
pub struct NativeView(Shows);

impl std::fmt::Debug for NativeView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Shows::Material(material) => write!(f, "{material:?}"),
            _ => f.write_str("NativeView"),
        }
    }
}

impl NativeView {
    /// Creates one from a function that returns a `UIView` or an `NSView`.
    pub fn new<V>(create: impl FnOnce(MainThreadMarker) -> Retained<V> + 'static) -> Self
    where
        Retained<V>: Into<Retained<AnyObject>>,
    {
        Self(Shows::View(Box::new(move |main| {
            let created: Retained<AnyObject> = create(main).into();
            created.downcast().ok()
        })))
    }

    /// A material of the system. It takes no touches, and one shown under the same number becomes it.
    pub fn of_material(material: Material) -> Self {
        Self(Shows::Material(material))
    }

    /// Runs the creation inside `around`, which must call its argument once.
    pub fn within(self, around: impl FnOnce(&mut dyn FnMut()) + 'static) -> Self {
        let Shows::View(create) = self.0 else {
            return self;
        };
        Self(Shows::View(Box::new(move |main| {
            let (mut create, mut view) = (Some(create), None);
            around(&mut || view = create.take().and_then(|create| create(main)));
            view
        })))
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Pose {
    placement: Placement,
    rect: Rect,
    style: QuadStyle,
    level: usize,
}

impl Pose {
    fn node(&self) -> NodePlacement {
        NodePlacement::new(&self.placement, [self.rect.x, self.rect.y])
    }
}

struct Mount {
    clipper: Retained<View>,
    corners: RefCell<CornerLayers<Retained<View>>>,
    holder: Retained<View>,
    own_corners: RefCell<OwnCorners>,
    view: Retained<View>,
    material: Option<MaterialView>,
    pose: Cell<Option<Pose>>,
}

// Windows in the holder, for corners that no layer rounds by itself: under a mask the system would
// not blur what is behind a view.
#[derive(Default)]
struct OwnCorners {
    windows: CornerLayers<Retained<View>>,
    innermost: Option<Retained<View>>,
}

impl Mount {
    fn of_material(material: Material, main: MainThreadMarker) -> Self {
        let material = MaterialView::new(material, main);
        let mut mount = Self::new(material.view(), main);
        mount.material = Some(material);
        mount
    }

    fn new(view: &View, main: MainThreadMarker) -> Self {
        let (clipper, holder) = (system::plain_view(main), system::plain_view(main));
        let nothing = CGSize {
            width: 0.0,
            height: 0.0,
        };
        system::set_frame(view, CGPoint { x: 0.0, y: 0.0 }, nothing);
        add_subview(&holder, view, FLEXIBLE_SIZE);
        add_subview(&clipper, &holder, FIXED_SIZE);
        Self {
            clipper,
            corners: RefCell::default(),
            holder,
            own_corners: RefCell::default(),
            view: view.retain(),
            material: None,
            pose: Cell::new(None),
        }
    }

    fn group(&self) -> Option<GlassGroup> {
        self.material.as_ref()?.group()
    }

    #[cfg(target_os = "ios")]
    fn is_touched(&self) -> bool {
        let material = self.material.as_ref();
        material.is_some_and(MaterialView::is_interactive)
    }

    fn cut_corners(&self, layer: &Layer, scale: f32, main: MainThreadMarker) {
        self.corners.borrow_mut().follow(layer, scale, |innermost| {
            let window = system::plain_view(main);
            add_subview(innermost.unwrap_or(&self.clipper), &window, FIXED_SIZE);
            add_subview(&window, &self.holder, FIXED_SIZE);
            window
        });
    }

    fn cut_own_corners(&self, radii: Radii, rect: Rect, main: MainThreadMarker) {
        let mut own = self.own_corners.borrow_mut();
        let OwnCorners { windows, innermost } = &mut *own;
        let size = size_of(rect);
        let content = innermost.get_or_insert_with(|| {
            let content = system::plain_view(main);
            system::set_frame(&content, to_point([0.0, 0.0]), size);
            add_subview(&self.holder, &content, FIXED_SIZE);
            add_subview(&content, &self.view, FLEXIBLE_SIZE);
            content
        });
        system::set_frame(content, to_point([0.0, 0.0]), size);
        let clip = Clip::rounded(rect.at(0.0, 0.0), radii);
        windows.cut(&[clip], None, |around| {
            let window = system::plain_view(main);
            add_subview(around.unwrap_or(&self.holder), &window, FIXED_SIZE);
            add_subview(&window, content, FIXED_SIZE);
            window
        });
    }

    fn round(&self, before: Option<Pose>, now: &Pose, main: MainThreadMarker) {
        let rounding = |pose: &Pose| Rounding::new(pose.style.radii(), pose.rect);
        let was_round = before.as_ref().map(rounding).unwrap_or_default();
        let is_round = rounding(now);
        let is_done = if let Some(material) = &self.material {
            material.has_rounded(was_round, is_round)
        } else {
            rounding::cut_simple_corners(&layer_of(&self.holder), was_round, is_round);
            !is_round.takes_an_outline()
        };
        if !is_done {
            self.cut_own_corners(now.style.radii(), now.rect, main);
        } else if self.own_corners.borrow().innermost.is_some() {
            self.cut_own_corners(Radii::NONE, now.rect, main);
        }
    }

    fn set_pose(&self, pose: Pose, main: MainThreadMarker) -> bool {
        let before = self.pose.replace(Some(pose));
        if before == Some(pose) {
            return false;
        }
        let (clipper, holder) = (layer_of(&self.clipper), layer_of(&self.holder));
        let Pose {
            placement, rect, ..
        } = pose;
        let clip = placement.clip_rect().unwrap_or_default();
        system::set_frame(&self.clipper, to_point([clip.x, clip.y]), size_of(clip));
        clipper.setMasksToBounds(placement.clip.is_some());
        clipper.setOpacity(placement.opacity);
        clipper.setZPosition(pose.level as f64);

        let node = pose.node();
        system::set_frame(&self.holder, to_point(node.position), size_of(rect));
        holder.setAffineTransform(to_affine_transform(node.transform));
        self.round(before, &pose, main);
        if let Some(before) = before {
            let clip_before = before.placement.clip_rect().unwrap_or_default();
            slide::rect_changed(&clipper, clip_before, clip);
            slide::position_changed(&holder, before.node().position, node.position);
        }
        true
    }

    fn set_hidden(&self, hidden: bool) {
        // SAFETY: `UIView` and `NSView` have it.
        unsafe { msg_send![&*self.clipper, setHidden: hidden] }
    }
}

impl Drop for Mount {
    fn drop(&mut self) {
        // SAFETY: `UIView` and `NSView` have it, and views are let go of where they were created.
        let _: () = unsafe { msg_send![&*self.clipper, removeFromSuperview] };
    }
}

/// The view that hosts the layers of a scene and its native views.
pub struct SceneView {
    view: Retained<View>,
    mounts: RefCell<HashMap<u32, Mount>>,
    joined: RefCell<HashMap<GlassGroup, JoinedGlass>>,
    main: MainThreadMarker,
}

impl SceneView {
    /// Creates one outside any window, for tests and screenshots.
    pub fn offscreen(main: MainThreadMarker) -> Rc<Self> {
        Rc::new(Self {
            view: system::plain_view(main),
            mounts: RefCell::default(),
            joined: RefCell::default(),
            main,
        })
    }

    pub(crate) fn new(window: RawWindowHandle) -> Result<Rc<Self>, Error> {
        let main = MainThreadMarker::new().ok_or(Error::NotTheMainThread)?;
        let host = system::window_view(window).ok_or(Error::UnsupportedWindow)?;
        let scene_view = Self::offscreen(main);
        add_subview(&host, &scene_view.view, FIXED_SIZE);
        scene_view.resize(bounds_of(&host).size);
        #[cfg(target_os = "ios")]
        // SAFETY: `UIView` has it; who a touch is for is asked of the scene.
        let _: () = unsafe { msg_send![&*scene_view.view, setUserInteractionEnabled: false] };
        Ok(scene_view)
    }

    pub(crate) fn layer(&self) -> Retained<CALayer> {
        layer_of(&self.view)
    }

    pub(crate) fn resize(&self, size: CGSize) {
        system::set_frame(&self.view, CGPoint { x: 0.0, y: 0.0 }, size);
    }

    /// Sets or removes the native view with this number.
    pub fn set_native_view(&self, number: u32, view: Option<NativeView>) {
        let mount = match view.unwrap_or_default().0 {
            Shows::Nothing => None,
            Shows::View(create) => create(self.main).map(|view| Mount::new(&view, self.main)),
            Shows::Material(material) if self.show_in_place(number, material) => return,
            Shows::Material(material) => Some(Mount::of_material(material, self.main)),
        };
        if let Some(mount) = &mount {
            self.put_in_group(mount);
        }
        let before = match mount {
            Some(mount) => self.mounts.borrow_mut().insert(number, mount),
            None => self.mounts.borrow_mut().remove(&number),
        };
        #[cfg(target_os = "ios")]
        let was_touched = before.as_ref().is_some_and(Mount::is_touched);
        drop(before);
        #[cfg(target_os = "ios")]
        if was_touched {
            crate::uikit::glass_left();
        }
        self.drop_empty_groups();
    }

    fn show_in_place(&self, number: u32, material: Material) -> bool {
        let mounts = self.mounts.borrow();
        let Some(mount) = mounts.get(&number) else {
            return false;
        };
        let before = mount.group();
        let shown = mount.material.as_ref();
        let is_done = shown.is_some_and(|shown| shown.try_show(material));
        if is_done && mount.group() != before {
            self.put_in_group(mount);
            drop(mounts);
            self.drop_empty_groups();
        }
        is_done
    }

    fn put_in_group(&self, mount: &Mount) {
        let mut joined = self.joined.borrow_mut();
        if let Some(group) = mount.group()
            && !joined.contains_key(&group)
            && let Some(glass) = JoinedGlass::new(group, self.main)
        {
            let whole = bounds_of(&self.view);
            system::set_frame(glass.around(), whole.origin, whole.size);
            add_subview(&self.view, glass.around(), FLEXIBLE_SIZE);
            joined.insert(group, glass);
        }
        let around = mount.group().and_then(|group| joined.get(&group));
        let around = around.map_or(&*self.view, JoinedGlass::inside);
        add_subview(around, &mount.clipper, FIXED_SIZE);
    }

    fn drop_empty_groups(&self) {
        let mounts = self.mounts.borrow();
        let is_used = |group: &GlassGroup| mounts.values().any(|it| it.group() == Some(*group));
        self.joined.borrow_mut().retain(|group, _| is_used(group));
    }

    pub(crate) fn place_groups(&self) {
        let mounts = self.mounts.borrow();
        for (group, glass) in &*self.joined.borrow() {
            let own = mounts.values().filter(|it| it.group() == Some(*group));
            let levels = own.filter_map(|mount| Some(mount.pose.get()?.level));
            if let Some(lowest) = levels.min() {
                layer_of(glass.around()).setZPosition(lowest as f64);
            }
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.mounts.borrow().is_empty()
    }

    pub(crate) fn place(
        &self,
        view: &NativeViewFrame,
        layer: &Layer,
        level: usize,
        tracked: bool,
        scale: f32,
    ) {
        let mounts = self.mounts.borrow();
        let Some(mount) = mounts.get(&view.number) else {
            return;
        };
        let NativeViewFrame { rect, style, .. } = *view;
        let place = layer.placement();
        let pose = Pose {
            placement: place,
            rect,
            style,
            level,
        };
        let is_moved = mount.set_pose(pose, self.main);
        let is_cut = place.clip.is_some_and(|clip| clip.is_empty());
        mount.set_hidden(layer.track().is_none() && (is_cut || place.opacity <= 0.0));
        if tracked {
            let (clipper, holder) = (layer_of(&mount.clipper), layer_of(&mount.holder));
            play_track(
                &holder,
                Some(&clipper),
                layer.track(),
                scale,
                [rect.x, rect.y],
            );
        }
        if tracked || is_moved {
            mount.cut_corners(layer, scale, self.main);
        }
    }

    /// Returns the number of the native view that has the keyboard, and where in it somebody writes.
    #[cfg(target_os = "ios")]
    pub fn native_field(&self) -> Option<(u32, [f32; 4])> {
        let mounts = self.mounts.borrow();
        mounts.iter().find_map(|(number, mount)| {
            let field = system::first_responder_in(&mount.holder)?;
            let CGRect { origin, size } = system::place_in(&field, &mount.holder);
            let whole = bounds_of(&mount.holder).size;
            let within = |from: f64, length: f64, whole: f64| {
                let [start, end] = [from, from + length].map(|side| side.clamp(0.0, whole));
                [start, end - start].map(|side| side as f32)
            };
            let [x, width] = within(origin.x, size.width, whole.width);
            let [y, height] = within(origin.y, size.height, whole.height);
            Some((*number, [x, y, width, height]))
        })
    }

    /// Returns the native view with this number, for hit testing.
    pub fn native_view(&self, number: u32) -> Option<MountedView> {
        let mounts = self.mounts.borrow();
        mounts
            .get(&number)
            .map(|mount| MountedView(mount.holder.clone()))
    }
}

/// A native view that is in the window.
#[derive(Clone, Debug, PartialEq)]
pub struct MountedView(Retained<View>);

impl MountedView {
    pub(crate) fn view(&self) -> &View {
        &self.0
    }

    /// Returns the view that it is in, which is as large as its box.
    #[cfg(target_os = "macos")]
    pub fn around(&self) -> &objc2_app_kit::NSView {
        &self.0
    }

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
