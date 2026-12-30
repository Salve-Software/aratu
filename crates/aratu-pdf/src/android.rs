//! `dev.aratu.pdf.PageReader`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use aratu_android::{with_class, with_context};
use aratu_system::cache_directory;
use aratu_ui::Image;
use jni::objects::{Global, JFloatArray, JObject, JString, JValue};
use jni::strings::JNIStr;
use jni::{jni_sig, jni_str};

use crate::worker::Part;
use crate::{Error, PdfSource, worker};

const READER: &JNIStr = jni_str!("dev.aratu.pdf.PageReader");
const OPEN: i32 = 0;
const LOCKED: i32 = 2;

pub(crate) struct Engine(Global<JObject<'static>>);

impl worker::Engine for Engine {
    fn open(source: &PdfSource, password: Option<&str>) -> Result<Self, Error> {
        match source {
            PdfSource::File(path) if !path.exists() => Err(Error::NotFound),
            PdfSource::File(path) => Self::open_file(path, password),
            PdfSource::Static(bytes) => Self::open_bytes(bytes, password),
            PdfSource::Bytes(bytes) => Self::open_bytes(bytes, password),
        }
    }

    fn sizes(&self) -> Vec<[f32; 2]> {
        let sizes = with_context(|env, _| {
            let sizes = env
                .call_method(&self.0, jni_str!("sizes"), jni_sig!("()[F"), &[])?
                .l()?;
            let sizes = env.cast_local::<JFloatArray>(sizes)?;
            let mut read = vec![0.0; sizes.len(env)?];
            sizes.get_region(env, 0, &mut read)?;
            Ok(read)
        });
        let sizes = sizes.unwrap_or_default();
        let pages = sizes.chunks_exact(2);
        pages
            .map(|size| [size[0].max(1.0), size[1].max(1.0)])
            .collect()
    }

    fn draw(&self, part: Part) -> Option<Image> {
        let [width, height] = part.pixels;
        let mut texels = vec![0; width as usize * height as usize * 4];
        with_context(|env, _| {
            let area = env.new_float_array(part.area.len())?;
            area.set_region(env, 0, &part.area)?;
            // SAFETY: the texels outlive the call, which does not keep the buffer.
            let buffer = unsafe { env.new_direct_byte_buffer(texels.as_mut_ptr(), texels.len()) }?;
            let signature = jni_sig!("(I[FIILjava/nio/ByteBuffer;)V");
            let arguments = [
                JValue::Int(part.page as i32),
                JValue::Object(&area),
                JValue::Int(width as i32),
                JValue::Int(height as i32),
                JValue::Object(&buffer),
            ];
            env.call_method(&self.0, jni_str!("draw"), signature, &arguments)?
                .v()
        })?;
        Image::new(width, height, texels)
    }

    fn text(&self, page: usize) -> Option<String> {
        with_context(|env, _| {
            let page = [JValue::Int(page as i32)];
            let signature = jni_sig!("(I)Ljava/lang/String;");
            let text = env
                .call_method(&self.0, jni_str!("text"), signature, &page)?
                .l()?;
            env.cast_local::<JString>(text)?.try_to_string(env)
        })
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        with_context(|env, _| {
            env.call_method(&self.0, jni_str!("close"), jni_sig!("()V"), &[])?
                .v()
        });
    }
}

impl Engine {
    fn open_file(path: &Path, password: Option<&str>) -> Result<Self, Error> {
        let opened = with_class(READER, |env, class, _| {
            let path = env.new_string(path.to_string_lossy())?;
            let password = match password {
                Some(password) => env.new_string(password)?.into(),
                None => JObject::null(),
            };
            let signature = jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V");
            let arguments = [JValue::Object(&path), JValue::Object(&password)];
            let reader = env.new_object(class, signature, &arguments)?;
            let problem = env
                .call_method(&reader, jni_str!("problem"), jni_sig!("()I"), &[])?
                .i()?;
            Ok((env.new_global_ref(reader)?, problem))
        });
        let (reader, problem) = opened.ok_or(Error::Damaged)?;
        let engine = Self(reader);
        match problem {
            OPEN => Ok(engine),
            LOCKED => Err(Error::Locked),
            _ => Err(Error::Damaged),
        }
    }

    // The reader wants a file. It has it open, so it may be deleted at once.
    fn open_bytes(bytes: &[u8], password: Option<&str>) -> Result<Self, Error> {
        let path = place_for_file();
        let opened = match fs::write(&path, bytes) {
            Ok(()) => Self::open_file(&path, password),
            Err(_) => Err(Error::Damaged),
        };
        let _ = fs::remove_file(&path);
        opened
    }
}

fn place_for_file() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    cache_directory().join(format!("document-{}-{number}.pdf", std::process::id()))
}
