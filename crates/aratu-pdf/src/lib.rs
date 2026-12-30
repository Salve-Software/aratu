//! PDF documents: the pages that a finger scrolls and zooms, pictures of them, and their words. The system reads them,
//! with `PDFKit` on an iPhone and `PdfRenderer` on Android. Linux and Windows have none for an app.
#![cfg_attr(
    any(target_vendor = "apple", target_os = "android"),
    expect(
        unsafe_code,
        reason = "PDFKit is Objective-C, and Java draws into memory of Rust"
    )
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
mod document;
mod paper;
mod sheets;
mod source;
mod test_phone;
#[cfg(test)]
mod tests;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod unsupported;
mod view;
mod words;
mod worker;
#[cfg(all(test, target_vendor = "apple"))]
mod written;

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_vendor = "apple")]
use apple as platform;
pub use document::Document;
use serde::{Deserialize, Serialize};
pub use source::PdfSource;
pub use test_phone::open_documents_with;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use unsupported as platform;
pub use view::{PdfView, pdf};

/// Why a document does not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum Error {
    #[error("the file is not there")]
    NotFound,
    /// It is no PDF, or only a part of one.
    #[error("the file is damaged")]
    Damaged,
    /// It wants a password, or another one: ask the user, and call `unlock`.
    #[error("the document has a password")]
    Locked,
    #[error("this system reads no PDF")]
    Unsupported,
}
