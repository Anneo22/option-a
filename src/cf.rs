//! The few Apple C calls this program needs, wrapped so memory is always released.

use std::ffi::{c_char, c_void};
use std::ptr::null;

pub type Ref = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFTypeArrayCallBacks: c_void;
    static kCFLocaleCurrencyCode: Ref;
    fn CFLocaleCopyCurrent() -> Ref;
    fn CFLocaleGetValue(locale: Ref, name: Ref) -> Ref;
    fn CFRelease(r: Ref);
    fn CFGetTypeID(r: Ref) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFStringCreateWithBytes(a: Ref, bytes: *const u8, len: isize, encoding: u32, external: bool) -> Ref;
    fn CFStringGetLength(s: Ref) -> isize;
    fn CFStringGetCString(s: Ref, buffer: *mut c_char, size: isize, encoding: u32) -> bool;
    fn CFArrayCreate(a: Ref, values: *const Ref, count: isize, callbacks: *const c_void) -> Ref;
    fn CFDataCreate(a: Ref, bytes: *const u8, len: isize) -> Ref;
    fn CFDataGetBytePtr(d: Ref) -> *const u8;
    fn CFDataGetLength(d: Ref) -> isize;
}
const UTF8: u32 = 0x0800_0100;

/// An Apple object this program owns; released when it goes out of scope.
pub struct Owned(pub Ref);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

impl Owned {
    pub fn new(r: Ref) -> Option<Owned> {
        // Not then_some: that would build, and release, an Owned around null.
        if r.is_null() {
            None
        } else {
            Some(Owned(r))
        }
    }
}

pub fn string(s: &str) -> Owned {
    Owned(unsafe { CFStringCreateWithBytes(null(), s.as_ptr(), s.len() as isize, UTF8, false) })
}

pub fn array(items: &[Owned]) -> Owned {
    let refs: Vec<Ref> = items.iter().map(|i| i.0).collect();
    Owned(unsafe { CFArrayCreate(null(), refs.as_ptr(), refs.len() as isize, &raw const kCFTypeArrayCallBacks) })
}

pub fn data(bytes: &[u8]) -> Owned {
    Owned(unsafe { CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize) })
}

/// # Safety
/// `data` must be a live CFData that outlives the returned bytes.
pub unsafe fn bytes<'a>(data: Ref) -> &'a [u8] {
    let (start, len) = (CFDataGetBytePtr(data), CFDataGetLength(data));
    if start.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts(start, len as usize)
    }
}

/// The currency of the region set in System Settings.
pub fn local_currency() -> String {
    unsafe {
        let code = Owned::new(CFLocaleCopyCurrent()).and_then(|l| text(CFLocaleGetValue(l.0, kCFLocaleCurrencyCode)));
        code.unwrap_or_else(|| "EUR".into())
    }
}

/// `None` when the object is missing or is not text.
///
/// # Safety
/// `r` must be null or a live Core Foundation object.
pub unsafe fn text(r: Ref) -> Option<String> {
    if r.is_null() || CFGetTypeID(r) != CFStringGetTypeID() {
        return None;
    }
    let mut buffer = vec![0u8; CFStringGetLength(r) as usize * 3 + 1];
    if !CFStringGetCString(r, buffer.as_mut_ptr().cast(), buffer.len() as isize, UTF8) {
        return None;
    }
    buffer.truncate(buffer.iter().position(|b| *b == 0)?);
    String::from_utf8(buffer).ok()
}
