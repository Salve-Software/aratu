//! The methods of `AratuActivity`, called from Rust.

use std::time::Instant;

use android_activity::AndroidApp;
use jni::objects::{JIntArray, JObject, JObjectArray, JString, JValue};
use jni::refs::Global;
use jni::signature::MethodSignature;
use jni::strings::JNIStr;
use jni::sys::{jfloat, jint, jobject};
use jni::{Env, JavaVM, jni_sig, jni_str};

use crate::access::AccessItem;
use crate::events::{EditorState, Event, Listener};
use crate::native_views::{NativeView, NativeViewPlacement, NativeViewSurroundings, Touch};
use crate::{activity, natives};

pub(crate) const NANOS_PER_MILLI: i64 = 1_000_000;

fn int_array<'local>(
    env: &mut Env<'local>,
    numbers: impl Iterator<Item = jint>,
) -> jni::errors::Result<JIntArray<'local>> {
    let numbers: Vec<jint> = numbers.collect();
    let array = env.new_int_array(numbers.len())?;
    array.set_region(env, 0, &numbers)?;
    Ok(array)
}

/// A connected `AratuActivity`.
pub struct Bridge {
    vm: JavaVM,
    activity: Global<JObject<'static>>,
    listener: Listener,
}

impl Bridge {
    /// Connects to the activity of the app. `wake` runs after each event, and `present_frame` when
    /// the keyboard is about to move, with the vsync if it is known; both on other threads.
    pub fn connect(
        app: &AndroidApp,
        wake: impl Fn() + Send + Sync + 'static,
        present_frame: impl Fn(Option<Instant>) + Send + Sync + 'static,
    ) -> Option<Self> {
        // SAFETY: the pointer is the virtual machine of this process, which never ends before it.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let raw = app.activity_as_ptr() as jobject;
        let activity = vm.attach_current_thread(|env| -> jni::errors::Result<_> {
            // SAFETY: `raw` is a global reference to the activity, valid while `app` is.
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&raw)? };
            let activity = env.new_global_ref(activity.as_ref())?;
            natives::register(env, activity.as_ref())?;
            activity::connect(env, &vm, activity.as_ref())?;
            Ok(activity)
        });
        let bridge = Self {
            vm,
            activity: activity.ok()?,
            listener: Listener::new(wake, present_frame),
        };
        bridge.send(jni_str!("connect"), jni_sig!("()V"), &[]);
        Some(bridge)
    }

    /// Returns the events since the last call.
    pub fn take_events(&self) -> Vec<Event> {
        self.listener.take()
    }

    /// Gives the input method a field to edit, with an `android.text.InputType`.
    pub fn start_editing(&self, state: &EditorState, input_type: i32, editable: bool) {
        let [anchor, cursor] = state.selection;
        self.call(|env, activity| {
            let text = env.new_string(&state.text)?;
            env.call_method(
                activity,
                jni_str!("startEditing"),
                jni_sig!("(Ljava/lang/String;IIIZ)V"),
                &[
                    JValue::Object(&text),
                    JValue::Int(anchor),
                    JValue::Int(cursor),
                    JValue::Int(input_type),
                    JValue::Bool(editable),
                ],
            )?;
            Ok(())
        });
    }

    pub fn stop_editing(&self) {
        self.send(jni_str!("stopEditing"), jni_sig!("()V"), &[]);
    }

    pub fn show_keyboard(&self) {
        self.send(jni_str!("showKeyboard"), jni_sig!("()V"), &[]);
    }

    pub fn hide_keyboard(&self) {
        self.send(jni_str!("hideKeyboard"), jni_sig!("()V"), &[]);
    }

    /// Asks for the keyboard, to move it with a finger. A `KeyboardMoving` tells when it is held.
    pub fn hold_keyboard(&self) {
        self.send(jni_str!("holdKeyboard"), jni_sig!("()V"), &[]);
    }

    /// Lets a held keyboard go on to be whole, or to leave.
    pub fn release_keyboard(&self, visible: bool) {
        let visible = [JValue::Bool(visible)];
        self.send(jni_str!("releaseKeyboard"), jni_sig!("(Z)V"), &visible);
    }

    /// Moves a keyboard that the app drives, and presents the frame that goes with it.
    pub fn move_keyboard(&self, inset: i32, progress: f32, finished: bool) {
        self.send(
            jni_str!("moveKeyboard"),
            jni_sig!("(IFZ)V"),
            &[
                JValue::Int(inset),
                JValue::Float(progress),
                JValue::Bool(finished),
            ],
        );
    }

    /// Shows the text toolbar beside a selection, given in pixels.
    pub fn show_menu(&self, selection: [i32; 4]) {
        self.send(
            jni_str!("showMenu"),
            jni_sig!("(IIII)V"),
            &selection.map(JValue::Int),
        );
    }

    pub fn hide_menu(&self) {
        self.send(jni_str!("hideMenu"), jni_sig!("()V"), &[]);
    }

    /// Shows or moves the magnifier over a point, given in pixels.
    pub fn show_loupe(&self, [x, y]: [f32; 2]) {
        let point = [JValue::Float(x), JValue::Float(y)];
        self.send(jni_str!("showLoupe"), jni_sig!("(FF)V"), &point);
    }

    pub fn hide_loupe(&self) {
        self.send(jni_str!("hideLoupe"), jni_sig!("()V"), &[]);
    }

    /// Replaces the accessibility elements of the screen.
    pub fn update_accessibility(&self, items: &[AccessItem], is_new_screen: bool) {
        self.call(|env, activity| {
            let numbers = int_array(env, items.iter().flat_map(AccessItem::numbers))?;
            let count = AccessItem::TEXTS * items.len();
            let texts = JObjectArray::<JString>::new(env, count, JString::null())?;
            for (index, text) in items.iter().flat_map(AccessItem::texts).enumerate() {
                let text = env.new_string(text)?;
                texts.set_element(env, index, &text)?;
                env.delete_local_ref(text);
            }
            env.call_method(
                activity,
                jni_str!("updateAccessibility"),
                jni_sig!("([I[Ljava/lang/String;Z)V"),
                &[
                    JValue::Object(&numbers),
                    JValue::Object(&texts),
                    JValue::Bool(is_new_screen),
                ],
            )?;
            Ok(())
        });
    }

    /// Adds a native view under the window. `Event::NativeViewDrawn` identifies it by `serial`.
    pub fn add_native_view(&self, number: u32, serial: i64, view: NativeView, color_under: i32) {
        view.mount(number, serial, color_under);
    }

    pub fn remove_native_view(&self, number: u32) {
        let number = [JValue::Int(number as i32)];
        self.send(jni_str!("removeNativeView"), jni_sig!("(I)V"), &number);
    }

    /// Moves the native views to where the frame just presented has their holes.
    pub fn place_native_views(&self, placements: &[NativeViewPlacement]) {
        self.call(|env, activity| {
            let numbers = placements.iter().flat_map(NativeViewPlacement::numbers);
            let numbers = int_array(env, numbers)?;
            env.call_method(
                activity,
                jni_str!("placeNativeViews"),
                jni_sig!("([I)V"),
                &[JValue::Object(&numbers)],
            )?;
            Ok(())
        });
    }

    /// Tells the native views at rest what is around them. The others get no touches.
    pub fn set_native_view_surroundings(&self, surroundings: &[NativeViewSurroundings]) {
        self.call(|env, activity| {
            let numbers = surroundings
                .iter()
                .flat_map(NativeViewSurroundings::numbers);
            let numbers = int_array(env, numbers)?;
            env.call_method(
                activity,
                jni_str!("setNativeViewSurroundings"),
                jni_sig!("([I)V"),
                &[JValue::Object(&numbers)],
            )?;
            Ok(())
        });
    }

    /// Passes a touch on the window to a native view.
    pub fn touch_native_view(&self, number: u32, touch: &Touch) {
        self.call(|env, activity| {
            let ids = int_array(env, touch.pointers.iter().map(|pointer| pointer.id))?;
            let coords: Vec<jfloat> = (touch.pointers.iter())
                .flat_map(|pointer| [pointer.x, pointer.y, pointer.pressure, pointer.size])
                .collect();
            let coord_array = env.new_float_array(coords.len())?;
            coord_array.set_region(env, 0, &coords)?;
            env.call_method(
                activity,
                jni_str!("touchNativeView"),
                jni_sig!("(IJJI[I[FII)V"),
                &[
                    JValue::Int(number as i32),
                    JValue::Long(touch.down_time / NANOS_PER_MILLI),
                    JValue::Long(touch.event_time / NANOS_PER_MILLI),
                    JValue::Int(touch.action),
                    JValue::Object(&ids),
                    JValue::Object(&coord_array),
                    JValue::Int(touch.device),
                    JValue::Int(touch.source),
                ],
            )?;
            Ok(())
        });
    }

    /// Sets whether the back gesture navigates inside the app; if not, it leaves the app.
    pub fn set_can_go_back(&self, can_go_back: bool) {
        let can_go_back = [JValue::Bool(can_go_back)];
        self.send(jni_str!("setCanGoBack"), jni_sig!("(Z)V"), &can_go_back);
    }

    /// Reports the first frame on the screen, until which the system keeps the splash screen.
    pub fn first_frame_shown(&self) {
        self.send(jni_str!("firstFrameShown"), jni_sig!("()V"), &[]);
    }

    pub fn leave_app(&self) {
        self.send(jni_str!("leaveApp"), jni_sig!("()V"), &[]);
    }

    /// Sets the theme of the native views and dialogs made from now on, and the icons of the bars.
    pub fn set_appearance(&self, is_dark: bool, has_dark_bar_icons: bool) {
        let appearance = [is_dark, has_dark_bar_icons].map(JValue::Bool);
        self.send(jni_str!("setAppearance"), jni_sig!("(ZZ)V"), &appearance);
    }

    /// Returns the font scale that the user chose, or 1 if it is unknown.
    pub fn font_scale(&self) -> f32 {
        let mut scale = 1.0;
        self.call(|env, activity| {
            let value = env.call_method(activity, jni_str!("fontScale"), jni_sig!("()F"), &[])?;
            scale = value.f()?;
            Ok(())
        });
        scale
    }

    /// Returns the most frames a second that the display can show, or 0 if it is unknown.
    pub fn highest_refresh_rate(&self) -> f32 {
        let mut rate = 0.0;
        self.call(|env, activity| {
            let method = jni_str!("highestRefreshRate");
            let value = env.call_method(activity, method, jni_sig!("()F"), &[])?;
            rate = value.f()?;
            Ok(())
        });
        rate
    }

    /// Returns the size that the window will have, and its insets from the left, the top, the right
    /// and the bottom. All of them are in pixels.
    pub fn expected_window(&self) -> Option<([u32; 2], [i32; 4])> {
        let mut expected = None;
        self.call(|env, activity| {
            let method = jni_str!("expectedWindow");
            let value = env.call_method(activity, method, jni_sig!("()[I"), &[])?;
            let array = env.cast_local::<JIntArray>(value.l()?)?;
            let mut numbers = [0; 6];
            array.get_region(env, 0, &mut numbers)?;
            let [width, height, insets @ ..] = numbers;
            expected = Some(([width, height].map(i32::unsigned_abs), insets));
            Ok(())
        });
        expected
    }

    /// Returns the link that opened the app. The next ones are events.
    pub fn take_first_link(&self) -> Option<String> {
        let mut link = None;
        self.call(|env, activity| {
            let value = env.call_method(
                activity,
                jni_str!("takeFirstLink"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?;
            let text = env.cast_local::<JString>(value.l()?)?;
            if !text.is_null() {
                link = Some(text.try_to_string(env)?);
            }
            Ok(())
        });
        link
    }

    fn send(&self, method: &JNIStr, signature: MethodSignature, arguments: &[JValue]) {
        self.call(|env, activity| {
            env.call_method(activity, method, signature, arguments)?;
            Ok(())
        });
    }

    // A call only fails after the activity is destroyed, when there is nothing left to do.
    fn call(&self, run: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()>) {
        let _ = self
            .vm
            .attach_current_thread(|env| run(env, self.activity.as_ref()));
    }
}
