use std::ffi::{CStr, c_void};
use std::sync::LazyLock;

#[repr(C)]
struct Transaction([u8; 0]);

type Told = unsafe extern "C" fn(*mut c_void, *mut c_void);
type Tell = unsafe extern "C" fn(*mut Transaction, *mut c_void, Told);

unsafe extern "C" {
    fn ASurfaceTransaction_create() -> *mut Transaction;
    fn ASurfaceTransaction_delete(transaction: *mut Transaction);
    fn ASurfaceTransaction_apply(transaction: *mut Transaction);
    fn ASurfaceTransaction_setOnComplete(
        transaction: *mut Transaction,
        context: *mut c_void,
        told: Told,
    );
}

/// What tells of a commit, from Android 12 on; before it, what tells of the frame when it is shown.
fn teller() -> Tell {
    const ON_COMMIT: &CStr = c"ASurfaceTransaction_setOnCommit";
    static TELLER: LazyLock<Tell> = LazyLock::new(|| {
        // SAFETY: the name is a string that ends, and looking it up changes nothing.
        let found = unsafe { libc::dlsym(libc::RTLD_DEFAULT, ON_COMMIT.as_ptr()) };
        match found.is_null() {
            true => ASurfaceTransaction_setOnComplete,
            // SAFETY: the function of this name in the system's library has this signature.
            false => unsafe { std::mem::transmute::<*mut c_void, Tell>(found) },
        }
    });
    *TELLER
}

/// Calls `then`, on a thread of the system, once it put on the screen all it was sent so far.
pub fn after_commit(then: impl FnOnce() + Send + 'static) {
    unsafe extern "C" fn told<F: FnOnce()>(then: *mut c_void, _: *mut c_void) {
        // SAFETY: it is the box that was leaked for this call, the only one there is.
        let then = unsafe { Box::from_raw(then.cast::<F>()) };
        then();
    }
    fn told_for<F: FnOnce()>(_: &F) -> Told {
        told::<F>
    }
    let told = told_for(&then);
    let then = Box::into_raw(Box::new(then)).cast();
    // SAFETY: the transaction is made, applied and deleted here, and `then` lives until its call.
    unsafe {
        let transaction = ASurfaceTransaction_create();
        teller()(transaction, then, told);
        ASurfaceTransaction_apply(transaction);
        ASurfaceTransaction_delete(transaction);
    }
}
