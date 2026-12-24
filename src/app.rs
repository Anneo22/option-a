//! The part that stays open. It only waits for the shortcut: every press starts this
//! program again to do the work, so nothing heavy is ever loaded here.

use crate::mac::{self, Ref};
use crate::{keys, permission, settings};
use std::process::Command;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};

#[repr(C)]
struct EventKind {
    class: u32,
    kind: u32,
}

type Handler = extern "C" fn(Ref, Ref, *mut u8) -> i32;
type AppleEventHandler = extern "C" fn(Ref, Ref, isize) -> i16;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> Ref;
    fn InstallEventHandler(
        target: Ref,
        f: Handler,
        n: usize,
        kinds: *const EventKind,
        data: *mut u8,
        out: *mut Ref,
    ) -> i32;
    fn RegisterEventHotKey(
        key: u32,
        modifiers: u32,
        id: EventKind,
        target: Ref,
        options: u32,
        out: *mut *mut u8,
    ) -> i32;
    fn UnregisterEventHotKey(hotkey: *mut u8) -> i32;
    fn AEInstallEventHandler(class: u32, id: u32, f: AppleEventHandler, data: isize, system: bool) -> i16;
    fn RunApplicationEventLoop();
}

const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

static HOTKEY: AtomicPtr<u8> = AtomicPtr::new(null_mut());

pub fn wait_for_shortcut() {
    let first_time = settings::create();
    let pressed = EventKind { class: code(b"keyb"), kind: 5 };
    unsafe {
        InstallEventHandler(GetApplicationEventTarget(), on_press, 1, &pressed, null_mut(), null_mut());
        // Opening the app while it is running reads the settings again and shows the window.
        AEInstallEventHandler(code(b"aevt"), code(b"rapp"), on_reopen, 0, false);
    }
    let working = register();
    if first_time || !working || !permission::granted() {
        permission::ask();
        start(&["--window"]);
    }
    unsafe { RunApplicationEventLoop() }
}

fn register() -> bool {
    let old = HOTKEY.swap(null_mut(), Ordering::Relaxed);
    if !old.is_null() {
        unsafe { UnregisterEventHotKey(old) };
    }
    let Some((key, modifiers)) = keys::parse(&settings::load().shortcut) else { return false };
    let mut hotkey = null_mut();
    let id = EventKind { class: code(b"OptA"), kind: 1 };
    let status = unsafe { RegisterEventHotKey(key.into(), modifiers, id, GetApplicationEventTarget(), 0, &mut hotkey) };
    HOTKEY.store(hotkey, Ordering::Relaxed);
    status == 0
}

extern "C" fn on_press(_: Ref, _: Ref, _: *mut u8) -> i32 {
    start(&["--press", &mac::front_app().to_string()]);
    0
}

extern "C" fn on_reopen(_: Ref, _: Ref, _: isize) -> i16 {
    register();
    start(&["--window"]);
    0
}

fn start(args: &[&str]) {
    let Ok(program) = std::env::current_exe() else { return };
    if let Ok(mut child) = Command::new(program).args(args).spawn() {
        std::thread::spawn(move || child.wait());
    }
}
