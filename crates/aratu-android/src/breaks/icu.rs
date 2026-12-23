//! The system's own Unicode library, which the NDK has since Android 12.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::mem::transmute;
use std::ptr::{self, NonNull};

use aratu_fonts::utf16_to_bytes;

const LINE_BREAKS: c_int = 2;

#[repr(C)]
struct BreakIterator([u8; 0]);

type Handle = NonNull<BreakIterator>;
type Error = *mut c_int;
type Open = unsafe extern "C" fn(c_int, *const c_char, *const u16, i32, Error) -> Option<Handle>;
type SetText = unsafe extern "C" fn(Handle, *const u16, i32, Error);
type Next = unsafe extern "C" fn(Handle) -> i32;
type Close = unsafe extern "C" fn(Handle);

struct Functions {
    open: Open,
    set_text: SetText,
    next: Next,
    close: Close,
}

impl Functions {
    fn load() -> Option<Self> {
        // SAFETY: the name is a C string.
        let library = unsafe { libc::dlopen(c"libicu.so".as_ptr(), libc::RTLD_NOW) };
        let library = NonNull::new(library)?;
        let find = |name: &CStr| {
            // SAFETY: the library stays loaded, and the name is a C string.
            NonNull::new(unsafe { libc::dlsym(library.as_ptr(), name.as_ptr()) })
        };
        // SAFETY: the NDK declares these functions with these signatures.
        unsafe {
            Some(Self {
                open: transmute::<NonNull<c_void>, Open>(find(c"ubrk_open")?),
                set_text: transmute::<NonNull<c_void>, SetText>(find(c"ubrk_setText")?),
                next: transmute::<NonNull<c_void>, Next>(find(c"ubrk_next")?),
                close: transmute::<NonNull<c_void>, Close>(find(c"ubrk_close")?),
            })
        }
    }
}

struct Lines {
    functions: Functions,
    iterator: Handle,
    text: Vec<u16>,
}

impl Lines {
    fn new() -> Option<Self> {
        let functions = Functions::load()?;
        let mut error = 0;
        // SAFETY: the locale is a C string, the text may be null and `error` is valid for writes.
        let iterator =
            unsafe { (functions.open)(LINE_BREAKS, c"".as_ptr(), ptr::null(), 0, &raw mut error) };
        Some(Self {
            functions,
            iterator: iterator?,
            text: Vec::new(),
        })
    }

    fn breaks(&mut self, line: &str) -> Vec<usize> {
        self.text.clear();
        self.text.extend(line.encode_utf16());
        let length = i32::try_from(self.text.len()).unwrap_or(0);
        let mut error = 0;
        // SAFETY: the iterator is open, and its text stays as it is until the next one is set.
        unsafe {
            (self.functions.set_text)(self.iterator, self.text.as_ptr(), length, &raw mut error);
        }
        let next = || {
            // SAFETY: the iterator is open, and its text is alive.
            let at = unsafe { (self.functions.next)(self.iterator) };
            usize::try_from(at).ok()
        };
        utf16_to_bytes(line, std::iter::from_fn(next))
    }
}

impl Drop for Lines {
    fn drop(&mut self) {
        // SAFETY: this is the only reference to the iterator.
        unsafe { (self.functions.close)(self.iterator) };
    }
}

thread_local! {
    static LINES: RefCell<Option<Lines>> = RefCell::new(Lines::new());
}

pub(crate) fn line_breaks(line: &str) -> Option<Vec<usize>> {
    LINES.with_borrow_mut(|lines| Some(lines.as_mut()?.breaks(line)))
}
