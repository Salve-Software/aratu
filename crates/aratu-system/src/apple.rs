//! What iOS and macOS have in common.

use std::path::{Path, PathBuf};

use aratu_metal::pasteboard;
use aratu_ui::ReplySender;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{
    NSArray, NSSearchPathDirectory, NSSearchPathDomainMask, NSSearchPathForDirectoriesInDomains,
    NSString, NSURL,
};

pub(crate) fn parse_url(url: &str) -> Option<Retained<NSURL>> {
    NSURL::URLWithString(&NSString::from_str(url))
}

pub(crate) fn text_items(text: &str) -> Retained<NSArray<AnyObject>> {
    let is_link = text.starts_with("https://") && !text.contains(char::is_whitespace);
    let item: Retained<AnyObject> = match parse_url(text).filter(|_| is_link) {
        Some(url) => url.into(),
        None => NSString::from_str(text).into(),
    };
    NSArray::from_retained_slice(&[item])
}

pub(crate) fn file_items(path: &Path) -> Retained<NSArray<AnyObject>> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSArray::from_retained_slice(&[url.into()])
}

pub(crate) fn paste(sender: ReplySender<Option<String>>) {
    sender.send(pasteboard::read());
}

pub(crate) fn directory(kind: NSSearchPathDirectory) -> PathBuf {
    let domain = NSSearchPathDomainMask::UserDomainMask;
    let paths = NSSearchPathForDirectoriesInDomains(kind, domain, true);
    let first = paths.firstObject();
    first.map_or_else(std::env::temp_dir, |path| path.to_string().into())
}
