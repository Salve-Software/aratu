//! The keychain, for `secret`.

use std::fs::{self, File};
use std::io;
use std::path::PathBuf;
use std::ptr;
use std::sync::Once;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSData, NSDictionary, NSNumber, NSString};

use crate::apple::identifier;
use crate::data_directory;

type Attributes = NSDictionary<NSString, AnyObject>;

const SUCCESS: i32 = 0;
const DUPLICATE_ITEM: i32 = -25_299;
const ITEM_NOT_FOUND: i32 = -25_300;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: &'static NSString;
    static kSecClassGenericPassword: &'static NSString;
    static kSecAttrService: &'static NSString;
    static kSecAttrAccount: &'static NSString;
    static kSecAttrAccessible: &'static NSString;
    static kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly: &'static NSString;
    static kSecValueData: &'static NSString;
    static kSecReturnData: &'static NSString;

    fn SecItemAdd(attributes: &Attributes, result: *mut *mut AnyObject) -> i32;
    fn SecItemUpdate(query: &Attributes, changes: &Attributes) -> i32;
    fn SecItemCopyMatching(query: &Attributes, result: *mut *mut AnyObject) -> i32;
    fn SecItemDelete(query: &Attributes) -> i32;
}

fn attributes(pairs: &[(&NSString, &AnyObject)]) -> Retained<Attributes> {
    let service = identifier().unwrap_or_else(|| NSString::from_str("aratu"));
    // SAFETY: the framework exports these as immutable string constants.
    let [class, password, of_service] =
        unsafe { [kSecClass, kSecClassGenericPassword, kSecAttrService] };
    let own = [(class, &**password), (of_service, &**service)];
    let own: [(&NSString, &AnyObject); 2] = own.map(|(key, value)| (key, value.as_ref()));
    let (keys, values): (Vec<_>, Vec<_>) = own.into_iter().chain(pairs.iter().copied()).unzip();
    NSDictionary::from_slices(&keys, &values)
}

fn told(status: i32) -> Result<(), String> {
    match status {
        SUCCESS => Ok(()),
        _ => Err(format!("the keychain returned {status}")),
    }
}

pub(crate) fn read_secret(key: &str) -> Result<Option<String>, String> {
    forget_what_another_installation_kept();
    let (key, yes) = (NSString::from_str(key), NSNumber::new_bool(true));
    let mut found: *mut AnyObject = ptr::null_mut();
    // SAFETY: the constants are immutable strings, and each has a value of the class it expects.
    let status = unsafe {
        let query = attributes(&[(kSecAttrAccount, &key), (kSecReturnData, &yes)]);
        SecItemCopyMatching(&query, &raw mut found)
    };
    // SAFETY: a found item is returned with a reference that is ours, or null.
    let found = unsafe { Retained::from_raw(found) };
    if status == ITEM_NOT_FOUND {
        return Ok(None);
    }
    told(status)?;
    let data = found.and_then(|found| found.downcast::<NSData>().ok());
    Ok(data.and_then(|data| String::from_utf8(data.to_vec()).ok()))
}

pub(crate) fn write_secret(key: &str, value: Option<&str>) -> Result<(), String> {
    let key = NSString::from_str(key);
    let Some(value) = value else {
        // SAFETY: the constant is an immutable string, and its value a string too.
        let status = unsafe { SecItemDelete(&attributes(&[(kSecAttrAccount, &key)])) };
        return match status {
            ITEM_NOT_FOUND => Ok(()),
            _ => told(status),
        };
    };
    let value = NSData::with_bytes(value.as_bytes());
    // SAFETY: the constants are immutable strings, and each has a value of the class it expects.
    let status = unsafe {
        let account: (&NSString, &AnyObject) = (kSecAttrAccount, &key);
        let data: (&NSString, &AnyObject) = (kSecValueData, &value);
        let access: (&NSString, &AnyObject) = (
            kSecAttrAccessible,
            kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        );
        let added = SecItemAdd(&attributes(&[account, access, data]), ptr::null_mut());
        if added == DUPLICATE_ITEM {
            let changes = NSDictionary::from_slices(&[access.0, data.0], &[access.1, data.1]);
            SecItemUpdate(&attributes(&[account]), &changes)
        } else {
            added
        }
    };
    told(status)?;
    mark_the_installation().map_err(|error| format!("the next start deletes it: {error}"))
}

fn mark() -> PathBuf {
    data_directory().join("has-secrets")
}

fn mark_the_installation() -> io::Result<()> {
    if !mark().exists() {
        fs::create_dir_all(data_directory())?;
        File::create(mark())?;
    }
    Ok(())
}

// The keychain outlives the app: without this, one installed again would find old tokens.
fn forget_what_another_installation_kept() {
    static CHECKED: Once = Once::new();
    CHECKED.call_once(|| {
        if !mark().exists() {
            // SAFETY: the query names the items of this app only.
            unsafe { SecItemDelete(&attributes(&[])) };
            let _is_tried_again_with_a_secret = mark_the_installation();
        }
    });
}
