//! Where lines may break and words end in languages written without spaces, by the system's
//! dictionaries.

use aratu_fonts::utf16_to_bytes;
use objc2_core_foundation::{
    CFOptionFlags, CFRange, CFRetained, CFString, CFStringTokenizer, CFStringTokenizerTokenType,
    kCFStringTokenizerUnitLineBreak, kCFStringTokenizerUnitWordBoundary,
};

type Tokenizer = Option<CFRetained<CFStringTokenizer>>;

thread_local! {
    // It takes seven times as long to create one as to use it.
    static LINES: Tokenizer = new_tokenizer(kCFStringTokenizerUnitLineBreak);
}

fn new_tokenizer(unit: CFOptionFlags) -> Tokenizer {
    let empty = CFString::from_static_str("");
    // SAFETY: the string is there and the range is in it; the allocator and the locale may be null.
    unsafe { CFStringTokenizer::new(None, Some(&empty), CFRange::new(0, 0), unit, None) }
}

pub(crate) fn line_breaks(text: &str) -> Vec<usize> {
    LINES.with(|lines| starts(lines.as_deref(), text))
}

pub(crate) fn word_breaks(text: &str) -> Vec<usize> {
    let words = new_tokenizer(kCFStringTokenizerUnitWordBoundary);
    starts(words.as_deref(), text)
}

fn starts(tokenizer: Option<&CFStringTokenizer>, text: &str) -> Vec<usize> {
    let Some(tokenizer) = tokenizer else {
        return Vec::new();
    };
    let string = CFString::from_str(text);
    // SAFETY: the string is there, and the range is all of it.
    unsafe { tokenizer.set_string(Some(&string), CFRange::new(0, string.length())) };
    let next = || {
        let token = tokenizer.advance_to_next_token();
        (token != CFStringTokenizerTokenType::None)
            .then(|| tokenizer.current_token_range().location as usize)
    };
    utf16_to_bytes(text, std::iter::from_fn(next))
}
