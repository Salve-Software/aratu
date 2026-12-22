//! What is asked of the activity, each by a method of `AratuActivity`, in Java.

use std::time::Instant;

use android_activity::AndroidApp;
use jni::objects::{JIntArray, JObject, JObjectArray, JString, JValue};
use jni::refs::Global;
use jni::signature::MethodSignature;
use jni::strings::JNIStr;
use jni::sys::{jfloat, jint, jobject};
use jni::{Env, JavaVM, jni_sig, jni_str};

use crate::heard::{self, Edit, Event};
use crate::native_views::{self, NativeView, NativeViewPlacement, Touch, TouchOpening};
use crate::{natives, net};

/// Something on screen as a service reads it, in pixels: `Item`, in Java, in its numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub number: i32,
    pub frame: [i32; 4],
    pub role: i32,
    pub marks: i32,
    pub inside: i32,
    pub scrolled: [i32; 2],
    pub selected: [i32; 2],
    pub listed: [i32; 2],
    pub words: [String; 2],
}

fn ints<'local>(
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
}

impl Bridge {
    /// Hears the activity, `None` in some other: `wake` is for events, `show` for keyboard frames.
    pub fn connect(
        app: &AndroidApp,
        wake: impl Fn() + Send + Sync + 'static,
        show: impl Fn(Option<Instant>) + Send + Sync + 'static,
    ) -> Option<Self> {
        // SAFETY: the activity's glue got this pointer from the running virtual machine, which
        // lives as long as the process.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let raw = app.activity_as_ptr() as jobject;
        let activity = vm.attach_current_thread(|env| -> jni::errors::Result<_> {
            // SAFETY: `raw` is a global reference to the activity, valid while `app` is.
            let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&raw)? };
            let activity = env.new_global_ref(activity.as_ref())?;
            natives::register(env, activity.as_ref())?;
            net::connect(env, &vm, activity.as_ref())?;
            native_views::connect(env, &vm, activity.as_ref())?;
            Ok(activity)
        });
        let bridge = Self {
            vm,
            activity: activity.ok()?,
        };
        heard::listen(wake, show);
        bridge.send(jni_str!("connect"), jni_sig!("()V"), &[]);
        Some(bridge)
    }

    /// What the activity heard since the last time.
    pub fn take_events(&self) -> Vec<Event> {
        heard::take()
    }

    /// Gives the input method a field with its `InputType`; one that `writes` brings the keyboard.
    pub fn edit(&self, edit: &Edit, kind: i32, writes: bool) {
        let [anchor, cursor] = edit.selection;
        self.call(|env, activity| {
            let content = env.new_string(&edit.text)?;
            env.call_method(
                activity,
                jni_str!("edit"),
                jni_sig!("(Ljava/lang/String;IIIZ)V"),
                &[
                    JValue::Object(&content),
                    JValue::Int(anchor),
                    JValue::Int(cursor),
                    JValue::Int(kind),
                    JValue::Bool(writes),
                ],
            )?;
            Ok(())
        });
    }

    /// Takes the field from the input method and puts the keyboard away.
    pub fn stop_editing(&self) {
        self.send(jni_str!("stopEditing"), jni_sig!("()V"), &[]);
    }

    /// Brings the keyboard back for the field being edited, if the user put it away.
    pub fn show_keyboard(&self) {
        self.send(jni_str!("showKeyboard"), jni_sig!("()V"), &[]);
    }

    /// Shows the system's menu for the text being edited, next to an area in pixels.
    pub fn show_menu(&self, sides: [i32; 4]) {
        self.send(
            jni_str!("showMenu"),
            jni_sig!("(IIII)V"),
            &sides.map(JValue::Int),
        );
    }

    pub fn hide_menu(&self) {
        self.send(jni_str!("hideMenu"), jni_sig!("()V"), &[]);
    }

    /// Shows what is around a point of the window larger above it, or takes that along.
    pub fn show_loupe(&self, [x, y]: [f32; 2]) {
        let point = [JValue::Float(x), JValue::Float(y)];
        self.send(jni_str!("showLoupe"), jni_sig!("(FF)V"), &point);
    }

    pub fn hide_loupe(&self) {
        self.send(jni_str!("hideLoupe"), jni_sig!("()V"), &[]);
    }

    /// Tells what is on screen to the services that read it.
    pub fn show_items(&self, items: &[Item], screen: bool) {
        self.call(|env, activity| {
            let facts = items.iter().flat_map(|item| {
                let place = [item.number, item.role, item.marks, item.inside];
                let spans = item.scrolled.into_iter().chain(item.selected);
                let spans = spans.chain(item.listed);
                place.into_iter().chain(item.frame).chain(spans)
            });
            let facts = ints(env, facts)?;
            let words = JObjectArray::<JString>::new(env, 2 * items.len(), JString::null())?;
            let texts = items.iter().flat_map(|item| &item.words);
            for (at, text) in texts.enumerate() {
                let text = env.new_string(text)?;
                words.set_element(env, at, &text)?;
                env.delete_local_ref(text);
            }
            env.call_method(
                activity,
                jni_str!("showItems"),
                jni_sig!("([I[Ljava/lang/String;Z)V"),
                &[
                    JValue::Object(&facts),
                    JValue::Object(&words),
                    JValue::Bool(screen),
                ],
            )?;
            Ok(())
        });
    }

    /// Puts the keyboard where it covers so many pixels, if the app leads it, `over` at the end.
    pub fn move_keyboard(&self, covered: i32, done: f32, over: bool) {
        self.send(
            jni_str!("moveKeyboard"),
            jni_sig!("(IFZ)V"),
            &[
                JValue::Int(covered),
                JValue::Float(done),
                JValue::Bool(over),
            ],
        );
    }

    /// Has a view be the native view of a number, once it is made. Its first frame is told of by `serial`.
    pub fn add_native_view(&self, number: u32, serial: i64, view: NativeView) {
        view.bring(number, serial);
    }

    pub fn remove_native_view(&self, number: u32) {
        let number = [JValue::Int(number as i32)];
        self.send(jni_str!("removeNativeView"), jni_sig!("(I)V"), &number);
    }

    /// Puts native views where a frame that was just shown has them, from the thread that shows it.
    pub fn place_native_views(&self, placements: &[NativeViewPlacement]) {
        self.call(|env, activity| {
            let facts = placements.iter().flat_map(|placement| {
                let number = std::iter::once(placement.number as i32);
                let size = number.chain(placement.size);
                size.chain(placement.source_crop)
                    .chain(placement.dest_frame)
            });
            let told = ints(env, facts)?;
            let told = [JValue::Object(&told)];
            env.call_method(
                activity,
                jni_str!("placeNativeViews"),
                jni_sig!("([I)V"),
                &told,
            )?;
            Ok(())
        });
    }

    /// Leaves the touches on parts of the window to the native views under it.
    pub fn set_touch_openings(&self, openings: &[TouchOpening]) {
        self.call(|env, activity| {
            let facts = openings.iter().flat_map(|TouchOpening { rect, excluded }| {
                let count = std::iter::once(excluded.len() as i32);
                count.chain(*rect).chain(excluded.iter().copied().flatten())
            });
            let told = ints(env, facts)?;
            let told = [JValue::Object(&told)];
            env.call_method(
                activity,
                jni_str!("setTouchOpenings"),
                jni_sig!("([I)V"),
                &told,
            )?;
            Ok(())
        });
    }

    /// Hands a native view what a finger does on it.
    pub fn touch_native_view(&self, number: u32, touch: &Touch) {
        self.call(|env, activity| {
            let fingers = touch.fingers.iter();
            let ids = ints(env, fingers.clone().map(|finger| finger.id))?;
            let told = fingers.flat_map(|finger| {
                let [x, y] = finger.at;
                [x, y, finger.pressure, finger.size]
            });
            let told: Vec<jfloat> = told.collect();
            let places = env.new_float_array(told.len())?;
            places.set_region(env, 0, &told)?;
            env.call_method(
                activity,
                jni_str!("touchNativeView"),
                jni_sig!("(IJJI[I[FII)V"),
                &[
                    JValue::Int(number as i32),
                    JValue::Long(touch.began / 1_000_000),
                    JValue::Long(touch.now / 1_000_000),
                    JValue::Int(touch.action),
                    JValue::Object(&ids),
                    JValue::Object(&places),
                    JValue::Int(touch.device),
                    JValue::Int(touch.source),
                ],
            )?;
            Ok(())
        });
    }

    /// Has the user feel that a long press was taken.
    pub fn buzz(&self) {
        self.send(jni_str!("buzz"), jni_sig!("()V"), &[]);
    }

    /// Whether going back stays inside the app; when it does not, the system leaves it.
    pub fn set_goes_back(&self, inside: bool) {
        self.send(
            jni_str!("setGoesBack"),
            jni_sig!("(Z)V"),
            &[JValue::Bool(inside)],
        );
    }

    /// Tells the window its first frame is on the screen, which it counts as drawn from then on.
    pub fn shown_first_frame(&self) {
        self.send(jni_str!("shownFirstFrame"), jni_sig!("()V"), &[]);
    }

    /// Leaves the app, as going back from its first screen does.
    pub fn leave(&self) {
        self.send(jni_str!("leave"), jni_sig!("()V"), &[]);
    }

    /// Whether the icons of the system bars are dark, for an app with a light background.
    pub fn set_dark_icons(&self, dark: bool) {
        self.send(
            jni_str!("setDarkIcons"),
            jni_sig!("(Z)V"),
            &[JValue::Bool(dark)],
        );
    }

    /// How much larger than written the user asks text to be; one if the activity cannot say.
    pub fn font_scale(&self) -> f32 {
        let mut scale = 1.0;
        self.call(|env, activity| {
            let asked = env.call_method(activity, jni_str!("fontScale"), jni_sig!("()F"), &[])?;
            scale = asked.f()?;
            Ok(())
        });
        scale
    }

    /// The link the activity was started with, if that is what started it.
    pub fn link(&self) -> Option<String> {
        let mut link = None;
        self.call(|env, activity| {
            let asked = env.call_method(
                activity,
                jni_str!("link"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?;
            let asked = env.cast_local::<JString>(asked.l()?)?;
            if !asked.is_null() {
                link = Some(asked.try_to_string(env)?);
            }
            Ok(())
        });
        link
    }

    /// Calls a method that only passes numbers on.
    fn send(&self, method: &JNIStr, signature: MethodSignature, values: &[JValue]) {
        self.call(|env, activity| {
            env.call_method(activity, method, signature, values)?;
            Ok(())
        });
    }

    /// Calls into the activity; it can only fail once the activity is gone, with nothing to do.
    fn call(&self, run: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()>) {
        let _ = self
            .vm
            .attach_current_thread(|env| run(env, self.activity.as_ref()));
    }
}
