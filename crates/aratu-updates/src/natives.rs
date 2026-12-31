//! The functions of the app that Java calls.

use std::ptr;

use aratu_android::{load_class, with_activity};
use aratu_patch::Loaded;
use jni::errors::Result;
use jni::objects::{JClass, JObject};
use jni::strings::JNIString;
use jni::{Env, NativeMethod};

pub(crate) enum Classes<'a> {
    OfWhoLoadsTheLibrary,
    OfActivity(&'a JObject<'a>),
}

// An activity that opens later in this process begins with these. What the last update had in its own version, and this
// one leaves alone, is that of the store again.
pub(crate) fn take_the_place(before: Option<&Loaded>, updated: &Loaded) {
    let taken = with_activity(|env, activity| {
        let classes = Classes::OfActivity(activity);
        let replaced = before.into_iter().flat_map(Loaded::replaced);
        let is_left_alone = |(name, _): &(&str, u64)| updated.entry(name).is_none();
        for (name, entry) in replaced.filter(is_left_alone) {
            classes.enter(env, name, entry)?;
        }
        classes.enter_all(env, updated)
    });
    taken.expect("the methods of an update are those of the app");
}

fn words_of(name: &str) -> Option<[&str; 3]> {
    name.split(' ').collect::<Vec<_>>().try_into().ok()
}

impl Classes<'_> {
    fn find<'local>(&self, env: &mut Env<'local>, name: &str) -> Result<JClass<'local>> {
        match self {
            Self::OfWhoLoadsTheLibrary => env.find_class(JNIString::from(name)),
            Self::OfActivity(activity) => {
                load_class(env, activity, &JNIString::from(name.replace('/', ".")))
            }
        }
    }

    // Java would find the functions of the app by their names.
    pub(crate) fn enter_all(&self, env: &mut Env, updated: &Loaded) -> Result<()> {
        let mut entries = updated.entries();
        entries.try_for_each(|(name, entry)| self.enter(env, name, entry))
    }

    fn enter(&self, env: &mut Env, name: &str, entry: u64) -> Result<()> {
        let Some([class, method, signature]) = words_of(name) else {
            return Ok(());
        };
        let class = self.find(env, class)?;
        let [method, signature] = [method, signature].map(JNIString::from);
        let function = ptr::without_provenance_mut(entry as usize);
        // SAFETY: the tool read the signature from the class, and the function is one for it.
        unsafe {
            let method = NativeMethod::from_raw_parts(&method, &signature, function);
            env.register_native_methods(&class, &[method])
        }
    }
}
