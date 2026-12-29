//! The activity of an app, as the app sees it.

use std::sync::Arc;
use std::time::Instant;

use jni::objects::{JIntArray, JObject, JValue};
use jni::signature::MethodSignature;
use jni::strings::JNIStr;
use jni::sys::{jfloat, jint};
use jni::{Env, jni_sig, jni_str};

use crate::access::AccessItem;
use crate::activity::attached;
use crate::events::{EditorState, Event, FillableField};
use crate::inbox::{Configuration, Inbox};
use crate::input::Touch;
use crate::native_views::{NativeView, NativeViewPlacement, NativeViewSurroundings};
use crate::texts::{text_array, text_of};
use crate::turns::{self, Guest};
use crate::window::Window;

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

/// The activity that an app runs in, with its `AratuDelegate`.
#[derive(Clone)]
pub struct Bridge(Arc<Inbox>);

impl Bridge {
    /// Returns the activity whose app runs on this thread.
    pub fn of_this_thread() -> Option<Self> {
        Inbox::of_this_thread().map(Self)
    }

    /// Returns whether the app runs on the main thread of the system.
    pub fn is_on_main_thread(&self) -> bool {
        self.0.is_on_main_thread
    }

    /// Returns whether the thread is there for the app alone, and ends with it.
    pub fn has_own_thread(&self) -> bool {
        turns::seats::has_own_thread(&self.0)
    }

    /// Keeps whether the app can be seen, and returns whether any of this thread can.
    pub fn set_in_sight(&self, is_in_sight: bool) -> bool {
        self.0.set_in_sight(is_in_sight);
        is_in_sight || turns::is_any_in_sight()
    }

    /// Gives the app a turn now, on its thread.
    pub fn give_turn(&self) {
        turns::give_turn(self.0.number);
    }

    /// Gives an app its turns on this thread. Returns once the app has ended, or at once if the thread
    /// is the main one or has several apps.
    pub fn run(&self, app: Box<dyn Guest>) -> std::io::Result<()> {
        turns::run(Arc::clone(&self.0), app)
    }

    /// Returns a function that asks for a turn of the app soon, from any thread.
    pub fn waker(&self) -> impl Fn() + Send + Sync + use<> {
        let bell = Arc::clone(&self.0.bell);
        move || bell.ring()
    }

    /// Puts the events since the last call in `events`, which comes empty.
    pub fn take_events(&self, events: &mut Vec<Event>) {
        self.0.take_events(events);
    }

    pub fn configuration(&self) -> Configuration {
        self.0.configuration()
    }

    /// Returns what the app saved the last time that it ran, if the system ended it.
    pub fn saved_state(&self) -> Option<Vec<u8>> {
        self.0.saved_state()
    }

    /// Answers the event that asks for the state of the app.
    pub fn save_state(&self, state: Vec<u8>) {
        self.0.save_state(state);
    }

    /// Calls `f` with the window, if there is one. The system does not take it away meanwhile.
    pub fn with_window<T>(&self, f: impl FnOnce(&Window) -> T) -> Option<T> {
        self.0.with_window(f)
    }

    /// Calls `let_go` on the main thread when the window goes. It has to wait until nobody draws.
    pub fn on_window_lost(&self, let_go: impl Fn() + Send + Sync + 'static) {
        self.0.on_window_lost(Arc::new(let_go));
    }

    /// Calls `show` on the main thread when the keyboard is about to move, with the vsync if it is
    /// known.
    pub fn on_keyboard_frame(&self, show: impl Fn(Option<Instant>) + Send + Sync + 'static) {
        self.0.on_keyboard_frame(Arc::new(show));
    }

    /// Tells the system that the frame that it waited for is on the screen.
    pub fn window_drawn(&self) {
        self.send(jni_str!("windowDrawn"), jni_sig!("()V"), &[]);
    }

    /// Gives the input method a field to edit, with its `InputType`, the `IME_ACTION_` that its return key does,
    /// whether the app copies and pastes styles itself, and which one it is to an autofill service, if any.
    pub fn start_editing(
        &self,
        state: &EditorState,
        [input_type, action]: [i32; 2],
        is_editable: bool,
        has_styles: bool,
        field: Option<u32>,
    ) {
        let [anchor, cursor] = state.selection;
        self.call(|env, delegate| {
            let text = env.new_string(&state.text)?;
            env.call_method(
                delegate,
                jni_str!("startEditing"),
                jni_sig!("(Ljava/lang/String;IIIIZZII)V"),
                &[
                    JValue::Object(&text),
                    JValue::Int(anchor),
                    JValue::Int(cursor),
                    JValue::Int(input_type),
                    JValue::Int(action),
                    JValue::Bool(is_editable),
                    JValue::Bool(has_styles),
                    JValue::Int(field.unwrap_or_default().cast_signed()),
                    JValue::Int(state.number),
                ],
            )?;
            Ok(())
        });
    }

    /// Tells an autofill service of the fields on the screen that it may fill in.
    pub fn show_fields(&self, fields: &[FillableField]) {
        self.call(|env, delegate| {
            let numbers = fields.iter().flat_map(|field| {
                let [left, top, right, bottom] = field.sides;
                let number = field.number.cast_signed();
                let is_enabled = field.is_enabled.into();
                [
                    number,
                    field.input_type,
                    is_enabled,
                    left,
                    top,
                    right,
                    bottom,
                ]
            });
            let numbers = int_array(env, numbers)?;
            let texts = fields.iter().flat_map(|field| [field.hints, &field.text]);
            let texts = text_array(env, &texts.collect::<Vec<_>>())?;
            env.call_method(
                delegate,
                jni_str!("showFields"),
                jni_sig!("([I[Ljava/lang/String;)V"),
                &[JValue::Object(&numbers), JValue::Object(&texts)],
            )?;
            Ok(())
        });
    }

    /// Tells an autofill service where the field is that is written in, by its sides.
    pub fn move_field(&self, number: u32, [left, top, right, bottom]: [i32; 4]) {
        let sides = [left, top, right, bottom].map(JValue::Int);
        let [left, top, right, bottom] = sides;
        self.send(
            jni_str!("moveField"),
            jni_sig!("(IIIII)V"),
            &[JValue::Int(number.cast_signed()), left, top, right, bottom],
        );
    }

    /// Has an autofill service offer to save what is in the fields that it was told of.
    pub fn save_fields(&self) {
        self.send(jni_str!("saveFields"), jni_sig!("()V"), &[]);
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
        self.call(|env, delegate| {
            let numbers = int_array(env, items.iter().flat_map(AccessItem::numbers))?;
            let texts: Vec<_> = items.iter().flat_map(AccessItem::texts).collect();
            let texts = text_array(env, &texts)?;
            env.call_method(
                delegate,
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
        self.call(|env, delegate| {
            let numbers = placements.iter().flat_map(NativeViewPlacement::numbers);
            let numbers = int_array(env, numbers)?;
            env.call_method(
                delegate,
                jni_str!("placeNativeViews"),
                jni_sig!("([I)V"),
                &[JValue::Object(&numbers)],
            )?;
            Ok(())
        });
    }

    /// Tells the native views at rest what is around them. The others get no touches.
    pub fn set_native_view_surroundings(&self, surroundings: &[NativeViewSurroundings]) {
        self.call(|env, delegate| {
            let numbers = surroundings
                .iter()
                .flat_map(NativeViewSurroundings::numbers);
            let numbers = int_array(env, numbers)?;
            env.call_method(
                delegate,
                jni_str!("setNativeViewSurroundings"),
                jni_sig!("([I)V"),
                &[JValue::Object(&numbers)],
            )?;
            Ok(())
        });
    }

    /// Passes a touch on the window to a native view.
    pub fn touch_native_view(&self, number: u32, touch: &Touch) {
        self.call(|env, delegate| {
            let ids = int_array(env, touch.pointers.iter().map(|pointer| pointer.id))?;
            let coords: Vec<jfloat> = (touch.pointers.iter())
                .flat_map(|pointer| [pointer.x, pointer.y, pointer.pressure, pointer.size])
                .collect();
            let coord_array = env.new_float_array(coords.len())?;
            coord_array.set_region(env, 0, &coords)?;
            env.call_method(
                delegate,
                jni_str!("touchNativeView"),
                jni_sig!("(IJJI[I[FII)V"),
                &[
                    JValue::Int(number as i32),
                    JValue::Long(touch.down_time_millis),
                    JValue::Long(touch.time_nanos / NANOS_PER_MILLI),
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

    /// Sets the theme of the native views and dialogs made from now on, and of the bars.
    pub fn set_appearance(&self, is_dark: bool) {
        let is_dark = [JValue::Bool(is_dark)];
        self.send(jni_str!("setAppearance"), jni_sig!("(Z)V"), &is_dark);
    }

    /// Returns the most frames a second that the display can show, or 0 if it is unknown.
    pub fn highest_refresh_rate(&self) -> f32 {
        let mut rate = 0.0;
        self.call(|env, delegate| {
            let method = jni_str!("highestRefreshRate");
            let value = env.call_method(delegate, method, jni_sig!("()F"), &[])?;
            rate = value.f()?;
            Ok(())
        });
        rate
    }

    /// Returns the size that the window will have, and its insets from the left, the top, the right
    /// and the bottom. All of them are in pixels.
    pub fn expected_window(&self) -> Option<([u32; 2], [i32; 4])> {
        let mut expected = None;
        self.call(|env, delegate| {
            let method = jni_str!("expectedWindow");
            let value = env.call_method(delegate, method, jni_sig!("()[I"), &[])?;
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
        self.call(|env, delegate| {
            let value = env.call_method(
                delegate,
                jni_str!("takeFirstLink"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?;
            link = text_of(env, &value.l()?)?;
            Ok(())
        });
        link
    }

    fn send(&self, method: &JNIStr, signature: MethodSignature, arguments: &[JValue]) {
        self.call(|env, delegate| {
            env.call_method(delegate, method, signature, arguments)?;
            Ok(())
        });
    }

    // A call only fails after the activity is destroyed, when there is nothing left to do.
    fn call(&self, run: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()>) {
        let _ = attached(|env| run(env, &self.0.delegate));
    }
}
