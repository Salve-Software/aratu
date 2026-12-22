use std::ffi::{CStr, c_void};
use std::sync::LazyLock;

#[repr(C)]
struct Transaction([u8; 0]);

type Callback = unsafe extern "C" fn(*mut c_void, *mut c_void);
type SetCallback = unsafe extern "C" fn(*mut Transaction, *mut c_void, Callback);

unsafe extern "C" {
    fn ASurfaceTransaction_create() -> *mut Transaction;
    fn ASurfaceTransaction_delete(transaction: *mut Transaction);
    fn ASurfaceTransaction_apply(transaction: *mut Transaction);
    fn ASurfaceTransaction_setOnComplete(
        transaction: *mut Transaction,
        context: *mut c_void,
        callback: Callback,
    );
}

// Before Android 12 there is no commit callback, and the one for the presented frame stands in.
fn set_commit_callback() -> SetCallback {
    const ON_COMMIT: &CStr = c"ASurfaceTransaction_setOnCommit";
    static SETTER: LazyLock<SetCallback> = LazyLock::new(|| {
        // SAFETY: the name is a C string.
        let symbol = unsafe { libc::dlsym(libc::RTLD_DEFAULT, ON_COMMIT.as_ptr()) };
        if symbol.is_null() {
            return ASurfaceTransaction_setOnComplete;
        }
        // SAFETY: the NDK declares this function with this signature.
        unsafe { std::mem::transmute::<*mut c_void, SetCallback>(symbol) }
    });
    *SETTER
}

/// Runs `callback`, on a system thread, after the compositor commits all the pending transactions.
pub fn after_commit(callback: impl FnOnce() + Send + 'static) {
    unsafe extern "C" fn run<F: FnOnce()>(callback: *mut c_void, _: *mut c_void) {
        // SAFETY: `after_commit` leaked this box for this call alone.
        let callback = unsafe { Box::from_raw(callback.cast::<F>()) };
        callback();
    }
    fn runner_of<F: FnOnce()>(_: &F) -> Callback {
        run::<F>
    }
    let runner = runner_of(&callback);
    let context = Box::into_raw(Box::new(callback)).cast();
    // SAFETY: the transaction is only used here, and `context` lives until the callback.
    unsafe {
        let transaction = ASurfaceTransaction_create();
        set_commit_callback()(transaction, context, runner);
        ASurfaceTransaction_apply(transaction);
        ASurfaceTransaction_delete(transaction);
    }
}
