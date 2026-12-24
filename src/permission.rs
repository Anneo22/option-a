//! Whether macOS lets this program read other apps, and asking for it.

use crate::mac::{self, Ref};
use crate::send;
use std::ffi::c_void;
use std::ptr::null;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    static kAXTrustedCheckOptionPrompt: Ref;
    static kCFBooleanTrue: Ref;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn AXIsProcessTrustedWithOptions(options: Ref) -> bool;
    fn CFDictionaryCreate(
        a: Ref,
        keys: *const Ref,
        values: *const Ref,
        count: isize,
        k: *const c_void,
        v: *const c_void,
    ) -> Ref;
}

fn check(options: &[(Ref, Ref)]) -> bool {
    let (keys, values): (Vec<Ref>, Vec<Ref>) = options.iter().copied().unzip();
    unsafe {
        let (k, v) = (&raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks);
        let options = CFDictionaryCreate(null(), keys.as_ptr(), values.as_ptr(), keys.len() as isize, k, v);
        AXIsProcessTrustedWithOptions(mac::Owned(options).0)
    }
}

fn prompt() -> (Ref, Ref) {
    unsafe { (kAXTrustedCheckOptionPrompt, kCFBooleanTrue) }
}

/// True as soon as one app may be read.
pub fn granted() -> bool {
    check(&[])
}

/// Up to macOS 27.2 this shows a request and adds Option A to the list in System Settings.
pub fn ask() {
    check(&[prompt()]);
}

/// From macOS 27.3 people can allow single apps. If the one in front is not allowed, macOS asks.
pub fn covers_front_app() -> bool {
    let target = mac::constant(c"kAXTrustedCheckOptionTargetBundleIdentifier");
    let (Some(target), Some(all)) = (target, mac::constant(c"kAXTrustedCheckTargetAllApplications")) else {
        return true;
    };
    if check(&[(target, all)]) {
        return true;
    }
    mac::load("AppKit");
    let front = unsafe {
        let workspace = send!(mac::class(c"NSWorkspace"), "sharedWorkspace"; Ref);
        send!(send!(workspace, "frontmostApplication"; Ref), "bundleIdentifier"; Ref)
    };
    front.is_null() || check(&[(target, front), prompt()])
}
