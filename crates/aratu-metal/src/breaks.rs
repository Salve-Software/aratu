//! Where lines may break in languages written without spaces, by the system's dictionaries.

use aratu_fonts::utf16_to_bytes;
use objc2_core_foundation::{
    CFRange, CFRetained, CFString, CFStringTokenizer, CFStringTokenizerTokenType,
    kCFStringTokenizerUnitLineBreak,
};

thread_local! {
    // It takes seven times as long to create one as to use it.
    static LINES: Option<CFRetained<CFStringTokenizer>> = new_line_tokenizer();
}

fn new_line_tokenizer() -> Option<CFRetained<CFStringTokenizer>> {
    let empty = CFString::from_static_str("");
    let range = CFRange::new(0, 0);
    // SAFETY: the string is there and the range is in it; the allocator and the locale may be null.
    unsafe {
        CFStringTokenizer::new(
            None,
            Some(&empty),
            range,
            kCFStringTokenizerUnitLineBreak,
            None,
        )
    }
}

pub(crate) fn line_breaks(text: &str) -> Vec<usize> {
    let string = CFString::from_str(text);
    let starts = LINES.with(|lines| lines.as_deref().map(|lines| starts(lines, &string)));
    utf16_to_bytes(text, starts.into_iter().flatten())
}

fn starts(tokenizer: &CFStringTokenizer, text: &CFString) -> Vec<usize> {
    // SAFETY: the string is there, and the range is all of it.
    unsafe { tokenizer.set_string(Some(text), CFRange::new(0, text.length())) };
    std::iter::from_fn(|| {
        let token = tokenizer.advance_to_next_token();
        (token != CFStringTokenizerTokenType::None)
            .then(|| tokenizer.current_token_range().location as usize)
    })
    .collect()
}
