//! The body of a request as one `NSData`, of parts that stay where they are: files are mapped, so that
//! none of them is in memory whole.

use std::ops::Range;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::Arc;

use aratu_net::{Body, BodyPart, Error};
use block2::RcBlock;
use dispatch2::{DispatchData, DispatchRetained};
use objc2::rc::Retained;
use objc2_foundation::{NSData, NSDataReadingOptions, NSString};

pub(super) fn data_of(body: Body) -> Result<Option<Retained<NSData>>, Error> {
    let mut whole: Option<DispatchRetained<DispatchData>> = None;
    for part in body.into_parts() {
        let part = match part {
            BodyPart::Bytes(bytes, range) => shared(bytes, range),
            BodyPart::File(path, _) => mapped(&path)?,
        };
        whole = Some(match whole {
            Some(before) => before.concat(&part),
            None => part,
        });
    }
    // SAFETY: dispatch data is an `NSData` on every system with 64 bits.
    let to_data = |whole| unsafe { Retained::cast_unchecked(Retained::from(whole)) };
    Ok(whole.map(to_data))
}

fn shared(bytes: Arc<Vec<u8>>, range: Range<usize>) -> DispatchRetained<DispatchData> {
    let part = NonNull::from(&bytes[range]);
    kept(part, bytes)
}

fn mapped(path: &Path) -> Result<DispatchRetained<DispatchData>, Error> {
    let name = NSString::from_str(&path.to_string_lossy());
    let options = NSDataReadingOptions::MappedIfSafe;
    let data = NSData::dataWithContentsOfFile_options_error(&name, options);
    let data = data.map_err(|error| {
        let reason = error.localizedDescription();
        Error::Other(format!("cannot read {}: {reason}", path.display()))
    })?;
    // SAFETY: nothing changes the data, which `kept` owns.
    let part = NonNull::from(unsafe { data.as_bytes_unchecked() });
    Ok(kept(part, data))
}

fn kept(part: NonNull<[u8]>, owner: impl Clone + 'static) -> DispatchRetained<DispatchData> {
    let on_end = RcBlock::new(move || {
        let _until_the_end = &owner;
    });
    // SAFETY: the block owns what `part` is in, and dispatch releases it after the last reader.
    unsafe { DispatchData::new(part.cast(), part.len(), None, RcBlock::as_ptr(&on_end)) }
}
