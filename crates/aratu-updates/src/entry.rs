//! Where the system enters an app that takes updates.

#[cfg(any(target_vendor = "apple", target_os = "android"))]
use crate::start::begin;

#[cfg(target_vendor = "apple")]
mod apple {
    use std::ffi::{c_char, c_int};

    use super::begin;

    type Main = unsafe extern "C" fn(c_int, *const *const c_char) -> c_int;

    unsafe extern "C" {
        #[link_name = "_mh_execute_header"]
        static PROGRAM: u8;
        fn main(count: c_int, arguments: *const *const c_char) -> c_int;
    }

    // `aratu build` has the linker tell the system to begin here instead of in `main`.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn aratu_main(count: c_int, arguments: *const *const c_char) -> c_int {
        // SAFETY: the header is that of this program, which begins with this function.
        let updated = unsafe { begin(&raw const PROGRAM) };
        let entry = updated.and_then(|updated| updated.entry("_main"));
        // SAFETY: a patch has a function that is called as `main` is.
        let updated = entry.map(|entry| unsafe { std::mem::transmute::<u64, Main>(entry) });
        // SAFETY: the system gave these to the program.
        unsafe { updated.unwrap_or(main)(count, arguments) }
    }
}

#[cfg(target_os = "android")]
mod android {
    use std::ffi::c_void;
    use std::ptr;

    use aratu_patch::Loaded;
    use jni::errors::Result;
    use jni::strings::JNIString;
    use jni::sys::{JNI_VERSION_1_6, jint};
    use jni::{Env, JavaVM, NativeMethod};

    use super::begin;

    unsafe extern "C" {
        #[link_name = "__ehdr_start"]
        static PROGRAM: u8;
    }

    #[unsafe(no_mangle)]
    unsafe extern "system" fn JNI_OnLoad(vm: *mut jni::sys::JavaVM, _: *mut c_void) -> jint {
        // SAFETY: the header is that of this library, which begins with this function.
        if let Some(updated) = unsafe { begin(&raw const PROGRAM) } {
            // SAFETY: the system gives its machine to a library that it loads.
            let vm = unsafe { JavaVM::from_raw(vm) };
            let taken = vm.attach_current_thread(|env| take_the_place(env, &updated));
            taken.expect("the methods of an update are those of the app");
        }
        JNI_VERSION_1_6
    }

    // Java would find the functions of the app by their names.
    fn take_the_place(env: &mut Env, updated: &Loaded) -> Result<()> {
        for (name, entry) in updated.entries() {
            let words: Vec<JNIString> = name.split(' ').map(JNIString::from).collect();
            let [class, method, signature] = &*words else {
                continue;
            };
            let class = env.find_class(class)?;
            let function = ptr::without_provenance_mut(entry as usize);
            // SAFETY: the tool read the signature from the class, and the function is a new version of the one for it.
            unsafe {
                let method = NativeMethod::from_raw_parts(method, signature, function);
                env.register_native_methods(&class, &[method])?;
            }
        }
        Ok(())
    }
}
