//! The few Apple calls this program needs, wrapped so memory is always released.

use std::ffi::{c_char, c_void, CStr};
use std::ptr::{null, null_mut};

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
    fn CFURLCreateWithString(a: Ref, text: Ref, base: Ref) -> Ref;
    fn CFURLCopyFileSystemPath(url: Ref, style: isize) -> Ref;
}
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn GetFrontProcess(process: *mut [u32; 2]) -> i16;
    fn GetProcessPID(process: *const [u32; 2], pid: *mut i32) -> i32;
}
#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Ref;
    pub fn sel_registerName(name: *const c_char) -> Ref;
    pub fn objc_msgSend();
}
extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> Ref;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *const Ref;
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
        (!r.is_null()).then(|| Owned(r))
    }
}

pub fn string(s: &str) -> Owned {
    Owned(unsafe { CFStringCreateWithBytes(null(), s.as_ptr(), s.len() as isize, UTF8, false) })
}

pub fn list(item: &Owned) -> Owned {
    Owned(unsafe { CFArrayCreate(null(), &item.0, 1, &raw const kCFTypeArrayCallBacks) })
}

pub fn data(bytes: &[u8]) -> Owned {
    Owned(unsafe { CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize) })
}

/// # Safety
/// `data` must be a live CFData.
pub unsafe fn bytes(data: Ref) -> Vec<u8> {
    let len = CFDataGetLength(data) as usize;
    if len == 0 {
        vec![]
    } else {
        std::slice::from_raw_parts(CFDataGetBytePtr(data), len).to_vec()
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
    let ok = CFStringGetCString(r, buffer.as_mut_ptr().cast(), buffer.len() as isize, UTF8);
    ok.then(|| CStr::from_bytes_until_nul(&buffer).ok()?.to_str().ok().map(String::from)).flatten()
}

/// Finder copies `file:///.file/id=1.2`, a reference that only macOS can turn into a path.
pub fn path(url: &str) -> Option<String> {
    let url = Owned::new(unsafe { CFURLCreateWithString(null(), string(url).0, null()) })?;
    let path = Owned::new(unsafe { CFURLCopyFileSystemPath(url.0, 0) })?;
    unsafe { text(path.0) }
}

/// The app in front. Quick in the part that stays open, 35 ms in a program that just started.
pub fn front_app() -> i32 {
    let (mut process, mut pid) = ([0; 2], 0);
    unsafe {
        GetFrontProcess(&mut process);
        GetProcessPID(&process, &mut pid);
    }
    pid
}

/// The currency of the region set in System Settings.
pub fn local_currency() -> String {
    let code = Owned::new(unsafe { CFLocaleCopyCurrent() })
        .and_then(|l| unsafe { text(CFLocaleGetValue(l.0, kCFLocaleCurrencyCode)) });
    code.unwrap_or_else(|| "EUR".into())
}

/// A constant that only newer versions of macOS have.
pub fn constant(name: &CStr) -> Option<Ref> {
    let everywhere = null_mut::<c_void>().wrapping_byte_sub(2);
    unsafe { dlsym(everywhere, name.as_ptr()).as_ref().copied() }
}

/// Loads a framework only when it is needed: AppKit alone would triple the start time.
pub fn load(framework: &str) {
    let path = format!("/System/Library/Frameworks/{framework}.framework/{framework}\0");
    unsafe { dlopen(path.as_ptr().cast(), 1) };
}

pub fn class(name: &CStr) -> Ref {
    unsafe { objc_getClass(name.as_ptr()) }
}

/// Sends an Objective-C message: `send!(object, "name:", argument => Type; ReturnType)`.
#[macro_export]
macro_rules! send {
    ($to:expr, $name:literal $(, $arg:expr => $type:ty)* ; $ret:ty) => {{
        use $crate::mac::{objc_msgSend, sel_registerName, Ref};
        let f: unsafe extern "C" fn(Ref, Ref $(, $type)*) -> $ret =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f($to, sel_registerName(concat!($name, "\0").as_ptr().cast()) $(, $arg)*)
    }};
}
