use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use android_activity::AndroidApp;
use jni::objects::{
    JClass, JFloatArray, JIntArray, JLongArray, JObject, JObjectArray, JString, JValue,
};
use jni::refs::Global;
use jni::sys::{jboolean, jfloat, jint, jlong, jobject};
use jni::{Env, JavaVM, NativeMethod, jni_sig, jni_str, native_method};

use crate::choreographer::instant;
use crate::guests::{self, NativeView, Opening, Seat, Touch};
use crate::net;

/// What a text field holds: its text, and its selection and composition in UTF-16 units.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub text: String,
    pub selection: [i32; 2],
    pub composing: Option<[i32; 2]>,
}

/// Something the activity heard, `Reading` when a service begins to read the screen or none does.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Edges([i32; 4]),
    Slides(Way),
    Edited(Edit),
    Submitted,
    Back,
    BackStarted,
    BackMoved(f32),
    BackCancelled,
    MenuClosed,
    Reading(bool),
    ShortOfMemory,
    Asked(i32, i32, String),
    Marked(i32, i32, i32),
    Opened(String),
    GuestDrew(i64),
}

/// The way of the keyboard, in pixels it covers: to nowhere if it halts, and led if it did not begin.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub from: i32,
    pub to: Option<i32>,
    pub least: i32,
    pub began: Option<Instant>,
    pub lasts: Duration,
    pub refresh: Duration,
    pub curve: Vec<f32>,
}

/// Something on screen as a service reads it, in pixels: `AratuActivity.Item` in its numbers.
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

type Wake = Arc<dyn Fn() + Send + Sync>;
type Show = Arc<dyn Fn(Option<Instant>) + Send + Sync>;

/// What the activity heard and the shell has not taken: one, as natives are static.
struct Inbox {
    events: Vec<Event>,
    wake: Option<Wake>,
    show: Option<Show>,
}

static INBOX: Mutex<Inbox> = Mutex::new(Inbox {
    events: Vec::new(),
    wake: None,
    show: None,
});

fn inbox() -> MutexGuard<'static, Inbox> {
    INBOX.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps an event for the shell and wakes it; an edge or an edit replaces the one before.
fn hear(event: Event) {
    let wake = {
        let mut inbox = inbox();
        let replaces = matches!(
            (&event, inbox.events.last()),
            (Event::Edges(_), Some(Event::Edges(_))) | (Event::Edited(_), Some(Event::Edited(_)))
        );
        if replaces {
            inbox.events.pop();
        }
        inbox.events.push(event);
        inbox.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}

const NATIVES: [NativeMethod; 17] = [
    native_method! {
        static fn edges_changed(left: jint, top: jint, right: jint, bottom: jint),
    },
    native_method! {
        static fn edges_slide(ends: jint[], times: jlong[], curve: jfloat[]),
    },
    native_method! {
        static fn show_frame(refresh: jlong),
    },
    native_method! {
        static fn edited(content: JString, anchor: jint, cursor: jint, from: jint, to: jint),
    },
    native_method! {
        static fn submitted(),
    },
    native_method! {
        static fn went_back(),
    },
    native_method! {
        static fn back_started(),
    },
    native_method! {
        static fn back_moved(progress: jfloat),
    },
    native_method! {
        static fn back_cancelled(),
    },
    native_method! {
        static fn short_of_memory(),
    },
    native_method! {
        static fn menu_closed(),
    },
    native_method! {
        static fn reading(on: jboolean),
    },
    native_method! {
        static fn asked(number: jint, action: jint, text: JString),
    },
    native_method! {
        static fn marked(number: jint, color: jint, width: jint),
    },
    native_method! {
        static fn opened(link: JString),
    },
    native_method! {
        static fn run(activity: JObject, task: jlong),
    },
    native_method! {
        static fn guest_drew(serial: jlong),
    },
];

fn run<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    activity: JObject<'local>,
    task: jlong,
) -> jni::errors::Result<()> {
    guests::run(env, &activity, task)
}

fn guest_drew<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    serial: jlong,
) -> jni::errors::Result<()> {
    hear(Event::GuestDrew(serial));
    Ok(())
}

fn edges_changed<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
) -> jni::errors::Result<()> {
    hear(Event::Edges([left, top, right, bottom]));
    Ok(())
}

fn edges_slide<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    ends: JIntArray<'local>,
    times: JLongArray<'local>,
    curve: JFloatArray<'local>,
) -> jni::errors::Result<()> {
    let (mut covered, mut told) = ([0; 3], [0; 3]);
    ends.get_region(env, 0, &mut covered)?;
    times.get_region(env, 0, &mut told)?;
    let mut steps = vec![0.0; curve.len(env)?];
    curve.get_region(env, 0, &mut steps)?;
    let ([from, to, least], [began, lasts, refresh]) = (covered, told);
    let nanos = |nanos: i64| Duration::from_nanos(nanos.max(0).unsigned_abs());
    hear(Event::Slides(Way {
        from,
        to: (to >= 0).then_some(to),
        least,
        began: (began != 0).then(|| instant(began)),
        lasts: nanos(lasts),
        refresh: nanos(refresh),
        curve: steps,
    }));
    Ok(())
}

fn show_frame<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    refresh: jlong,
) -> jni::errors::Result<()> {
    let show = inbox().show.clone();
    if let Some(show) = show {
        show((refresh != 0).then(|| instant(refresh)));
    }
    Ok(())
}

fn edited<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    content: JString<'local>,
    anchor: jint,
    cursor: jint,
    from: jint,
    to: jint,
) -> jni::errors::Result<()> {
    hear(Event::Edited(Edit {
        text: content.try_to_string(env)?,
        selection: [anchor, cursor],
        composing: (from >= 0 && to >= 0).then_some([from, to]),
    }));
    Ok(())
}

fn submitted<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    hear(Event::Submitted);
    Ok(())
}

fn went_back<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    hear(Event::Back);
    Ok(())
}

fn back_started<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    hear(Event::BackStarted);
    Ok(())
}

fn back_moved<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    progress: jfloat,
) -> jni::errors::Result<()> {
    hear(Event::BackMoved(progress));
    Ok(())
}

fn back_cancelled<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<()> {
    hear(Event::BackCancelled);
    Ok(())
}

fn short_of_memory<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
) -> jni::errors::Result<()> {
    hear(Event::ShortOfMemory);
    Ok(())
}

fn menu_closed<'local>(_env: &mut Env<'local>, _class: JClass<'local>) -> jni::errors::Result<()> {
    hear(Event::MenuClosed);
    Ok(())
}

fn reading<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    on: jboolean,
) -> jni::errors::Result<()> {
    hear(Event::Reading(on));
    Ok(())
}

fn asked<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jint,
    action: jint,
    text: JString<'local>,
) -> jni::errors::Result<()> {
    hear(Event::Asked(number, action, text.try_to_string(env)?));
    Ok(())
}

fn marked<'local>(
    _env: &mut Env<'local>,
    _class: JClass<'local>,
    number: jint,
    color: jint,
    width: jint,
) -> jni::errors::Result<()> {
    hear(Event::Marked(number, color, width));
    Ok(())
}

fn opened<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    link: JString<'local>,
) -> jni::errors::Result<()> {
    hear(Event::Opened(link.try_to_string(env)?));
    Ok(())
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
            let class = env.get_object_class(&activity)?;
            // SAFETY: `native_method!` builds each function from the signature it names, and the
            // class declares natives with those names and signatures.
            unsafe { env.register_native_methods(class, &NATIVES)? };
            net::connect(env, &vm, activity.as_ref())?;
            guests::connect(env, &vm, activity.as_ref())?;
            Ok(activity)
        });
        let bridge = Self {
            vm,
            activity: activity.ok()?,
        };
        {
            let mut inbox = inbox();
            inbox.events.clear();
            inbox.wake = Some(Arc::new(wake));
            inbox.show = Some(Arc::new(show));
        }
        bridge.call(|env, activity| {
            env.call_method(activity, jni_str!("connect"), jni_sig!("()V"), &[])?;
            Ok(())
        });
        Some(bridge)
    }

    /// What the activity heard since the last time.
    pub fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut inbox().events)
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
        self.call(|env, activity| {
            env.call_method(activity, jni_str!("stopEditing"), jni_sig!("()V"), &[])?;
            Ok(())
        });
    }

    /// Brings the keyboard back for the field being edited, if the user put it away.
    pub fn show_keyboard(&self) {
        self.call(|env, activity| {
            env.call_method(activity, jni_str!("showKeyboard"), jni_sig!("()V"), &[])?;
            Ok(())
        });
    }

    /// Shows the system's menu for the text being edited, next to an area in pixels.
    pub fn show_menu(&self, sides: [i32; 4]) {
        self.call(|env, activity| {
            env.call_method(
                activity,
                jni_str!("showMenu"),
                jni_sig!("(IIII)V"),
                &sides.map(JValue::Int),
            )?;
            Ok(())
        });
    }

    pub fn hide_menu(&self) {
        self.call(|env, activity| {
            env.call_method(activity, jni_str!("hideMenu"), jni_sig!("()V"), &[])?;
            Ok(())
        });
    }

    /// Shows what is around a point of the window larger above it, or takes that along.
    pub fn show_loupe(&self, [x, y]: [f32; 2]) {
        self.call(|env, activity| {
            let point = [JValue::Float(x), JValue::Float(y)];
            env.call_method(activity, jni_str!("showLoupe"), jni_sig!("(FF)V"), &point)?;
            Ok(())
        });
    }

    pub fn hide_loupe(&self) {
        self.call(|env, activity| {
            env.call_method(activity, jni_str!("hideLoupe"), jni_sig!("()V"), &[])?;
            Ok(())
        });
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
            let facts: Vec<jint> = facts.collect();
            let told_facts = env.new_int_array(facts.len())?;
            told_facts.set_region(env, 0, &facts)?;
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
                    JValue::Object(&told_facts),
                    JValue::Object(&words),
                    JValue::Bool(screen),
                ],
            )?;
            Ok(())
        });
    }

    /// Puts the keyboard where it covers so many pixels, if the app leads it, `over` at the end.
    pub fn move_keyboard(&self, covered: i32, done: f32, over: bool) {
        self.call(|env, activity| {
            env.call_method(
                activity,
                jni_str!("moveKeyboard"),
                jni_sig!("(IFZ)V"),
                &[
                    JValue::Int(covered),
                    JValue::Float(done),
                    JValue::Bool(over),
                ],
            )?;
            Ok(())
        });
    }

    /// Has a view be the guest of a number, once it is made. Its first frame is told of by `serial`.
    pub fn bring_guest(&self, number: u32, serial: i64, view: NativeView) {
        view.bring(number, serial);
    }

    pub fn leave_guest(&self, number: u32) {
        self.call(|env, activity| {
            let number = [JValue::Int(number as i32)];
            env.call_method(activity, jni_str!("leaveGuest"), jni_sig!("(I)V"), &number)?;
            Ok(())
        });
    }

    /// Puts guests where a frame that was just shown has them, from the thread that shows it.
    pub fn place_guests(&self, seats: &[Seat]) {
        self.call(|env, activity| {
            let facts = seats.iter().flat_map(|seat| {
                let number = std::iter::once(seat.number as i32);
                let size = number.chain(seat.size);
                size.chain(seat.part).chain(seat.place)
            });
            let facts: Vec<jint> = facts.collect();
            let told = env.new_int_array(facts.len())?;
            told.set_region(env, 0, &facts)?;
            let told = [JValue::Object(&told)];
            env.call_method(activity, jni_str!("placeGuests"), jni_sig!("([I)V"), &told)?;
            Ok(())
        });
    }

    /// Leaves the touches on parts of the window to the guests under it.
    pub fn open_guests(&self, openings: &[Opening]) {
        self.call(|env, activity| {
            let facts = openings.iter().flat_map(|Opening { sides, without }| {
                let count = std::iter::once(without.len() as i32);
                count.chain(*sides).chain(without.iter().copied().flatten())
            });
            let facts: Vec<jint> = facts.collect();
            let told = env.new_int_array(facts.len())?;
            told.set_region(env, 0, &facts)?;
            let told = [JValue::Object(&told)];
            env.call_method(activity, jni_str!("openGuests"), jni_sig!("([I)V"), &told)?;
            Ok(())
        });
    }

    /// Hands a guest what a finger does on it.
    pub fn touch_guest(&self, number: u32, touch: &Touch) {
        self.call(|env, activity| {
            let ids: Vec<jint> = touch.fingers.iter().map(|finger| finger.id).collect();
            let fingers = touch.fingers.iter();
            let told = fingers.flat_map(|finger| {
                let [x, y] = finger.at;
                [x, y, finger.pressure, finger.size]
            });
            let told: Vec<jfloat> = told.collect();
            let (told_ids, told_places) = (
                env.new_int_array(ids.len())?,
                env.new_float_array(told.len())?,
            );
            told_ids.set_region(env, 0, &ids)?;
            told_places.set_region(env, 0, &told)?;
            env.call_method(
                activity,
                jni_str!("touchGuest"),
                jni_sig!("(IJJI[I[FII)V"),
                &[
                    JValue::Int(number as i32),
                    JValue::Long(touch.began / 1_000_000),
                    JValue::Long(touch.now / 1_000_000),
                    JValue::Int(touch.action),
                    JValue::Object(&told_ids),
                    JValue::Object(&told_places),
                    JValue::Int(touch.device),
                    JValue::Int(touch.source),
                ],
            )?;
            Ok(())
        });
    }

    /// Has the user feel that a long press was taken.
    pub fn buzz(&self) {
        self.call(|env, activity| {
            env.call_method(activity, jni_str!("buzz"), jni_sig!("()V"), &[])?;
            Ok(())
        });
    }

    /// Whether going back stays inside the app; when it does not, the system leaves it.
    pub fn set_goes_back(&self, inside: bool) {
        self.call(|env, activity| {
            env.call_method(
                activity,
                jni_str!("setGoesBack"),
                jni_sig!("(Z)V"),
                &[JValue::Bool(inside)],
            )?;
            Ok(())
        });
    }

    /// Tells the window its first frame is on the screen, which it counts as drawn from then on.
    pub fn shown_first_frame(&self) {
        self.call(|env, activity| {
            env.call_method(activity, jni_str!("shownFirstFrame"), jni_sig!("()V"), &[])?;
            Ok(())
        });
    }

    /// Leaves the app, as going back from its first screen does.
    pub fn leave(&self) {
        self.call(|env, activity| {
            env.call_method(activity, jni_str!("leave"), jni_sig!("()V"), &[])?;
            Ok(())
        });
    }

    /// Whether the icons of the system bars are dark, for an app with a light background.
    pub fn set_dark_icons(&self, dark: bool) {
        self.call(|env, activity| {
            env.call_method(
                activity,
                jni_str!("setDarkIcons"),
                jni_sig!("(Z)V"),
                &[JValue::Bool(dark)],
            )?;
            Ok(())
        });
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

    /// Calls into the activity; it can only fail once the activity is gone, with nothing to do.
    fn call(&self, run: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<()>) {
        let _ = self
            .vm
            .attach_current_thread(|env| run(env, self.activity.as_ref()));
    }
}
