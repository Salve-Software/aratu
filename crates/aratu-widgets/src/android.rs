//! What `WidgetPainter` in Java asks for, and how the app tells it that there is something new.

use std::path::PathBuf;
use std::sync::OnceLock;

use aratu_android::images::write_to_bitmap;
use aratu_android::{prepare_process, with_class, with_context};
use aratu_ui::Appearance;
use aratu_ui::images::Apart;
use jni::errors::Result;
use jni::objects::{JClass, JDoubleArray, JObject, JString, JValue};
use jni::{Env, NativeMethod, jni_sig, jni_str, native_method};

use crate::{Size, Widgets, drawing};

// Java finds it by its exported name, in a process that may have no app open.
const _: NativeMethod = native_method! {
    java_type = "dev.aratu.widgets.WidgetPainter",
    static extern fn draw(
        app: android.content.Context,
        name: JString,
        look: jdouble[],
        into: android.graphics.Bitmap,
    ) -> JString,
};
static WIDGETS: OnceLock<&'static Widgets> = OnceLock::new();

/// Keeps the widgets of the app, which Java asks for by their names.
#[doc(hidden)]
pub fn register(widgets: &'static Widgets) {
    let _ = WIDGETS.set(widgets);
}

fn draw<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    app: JObject<'local>,
    name: JString<'local>,
    look: JDoubleArray<'local>,
    into: JObject<'local>,
) -> Result<JString<'local>> {
    prepare_process(env, &app)?;
    let mut parts = [0.0; 6];
    look.get_region(env, 0, &mut parts)?;
    let [
        width,
        height,
        pixels_per_point,
        text_scale,
        darkness,
        unix_millis,
    ] = parts;
    let apart = Apart {
        size: [width as f32, height as f32],
        pixels_per_point: pixels_per_point as f32,
        text_scale: text_scale as f32,
        appearance: if darkness > 0.0 {
            Appearance::Dark
        } else {
            Appearance::Light
        },
        unix_millis: unix_millis as i64,
    };
    let (name, size) = (name.try_to_string(env)?, Size::of(apart.size));
    let drawn = WIDGETS
        .get()
        .and_then(|widgets| drawing::draw(widgets, &name, size, &apart));
    let Some((image, told)) = drawn else {
        return Ok(JString::null());
    };
    write_to_bitmap(env, &into, &image);
    env.new_string(serde_json::to_string(&told).unwrap_or_default())
}

pub(crate) fn shared_folder() -> Option<PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    let find = || {
        with_context(|env, context| {
            let signature = jni_sig!("()Ljava/io/File;");
            let folder = env
                .call_method(context, jni_str!("getFilesDir"), signature, &[])?
                .l()?;
            let signature = jni_sig!("()Ljava/lang/String;");
            let folder = env
                .call_method(&folder, jni_str!("getPath"), signature, &[])?
                .l()?;
            let folder = env.cast_local::<JString>(folder)?.try_to_string(env)?;
            Ok(PathBuf::from(folder).join("aratu"))
        })
    };
    FOLDER.get_or_init(find).clone()
}

pub(crate) fn draw_again() {
    with_class(
        jni_str!("dev.aratu.widgets.WidgetProvider"),
        |env, class, context| {
            let signature = jni_sig!("(Landroid/content/Context;)V");
            let arguments = [JValue::Object(context)];
            env.call_static_method(class, jni_str!("drawAgain"), signature, &arguments)
                .map(drop)
        },
    );
}
