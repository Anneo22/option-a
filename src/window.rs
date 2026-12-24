//! The two things Option A ever draws: a short message, and its settings window.
//! AppKit is loaded only here, in a process that ends when the window closes.

use crate::cf::{self, Ref};
use crate::{keys, selection, settings};
use std::ffi::{c_char, CString};
use std::process::Command;
use std::ptr::null;

#[repr(C)]
#[derive(Clone, Copy)]
struct Point(f64, f64);
#[repr(C)]
#[derive(Clone, Copy)]
struct Rect(Point, Point);

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Ref;
    fn sel_registerName(name: *const c_char) -> Ref;
    fn objc_msgSend();
}
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    static kAXTrustedCheckOptionPrompt: Ref;
    fn AXIsProcessTrustedWithOptions(options: Ref) -> bool;
    fn CGEventCreate(source: Ref) -> Ref;
    fn CGEventGetLocation(event: Ref) -> Point;
    fn CGGetDisplaysWithPoint(p: Point, max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(display: u32) -> Rect;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: Ref;
    static kCFRunLoopDefaultMode: Ref;
    fn CFRunLoopRunInMode(mode: Ref, seconds: f64, once: bool) -> i32;
    fn CFDictionaryCreate(a: Ref, keys: *const Ref, values: *const Ref, n: isize, k: Ref, v: Ref) -> Ref;
}
extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> Ref;
    fn getppid() -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
}

/// Sends an Objective-C message: `send!(object, "name:", argument: Type => ReturnType)`.
macro_rules! send {
    ($to:expr, $name:literal $(, $arg:expr => $type:ty)* ; $ret:ty) => {{
        let f: unsafe extern "C" fn(Ref, Ref $(, $type)*) -> $ret = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f($to, sel_registerName(concat!($name, "\0").as_ptr().cast()) $(, $arg)*)
    }};
}

fn class(name: &str) -> Ref {
    let name = CString::new(name).unwrap_or_default();
    unsafe { objc_getClass(name.as_ptr()) }
}

fn load(framework: &str) {
    let path = format!("/System/Library/Frameworks/{framework}.framework/{framework}\0");
    unsafe { dlopen(path.as_ptr().cast(), 1) };
}

/// A quiet pill near the bottom of the screen the pointer is on.
pub fn message(text: &str) {
    load("AppKit");
    unsafe {
        let app = send!(class("NSApplication"), "sharedApplication"; Ref);
        send!(app, "setActivationPolicy:", 1 => isize; bool);

        let label = send!(class("NSTextField"), "labelWithString:", cf::string(text).0 => Ref; Ref);
        let font = send!(class("NSFont"), "systemFontOfSize:weight:", 15.0 => f64, 0.23 => f64; Ref);
        send!(label, "setFont:", font => Ref; ());
        let size = send!(label, "fittingSize"; Point);
        let screen = pointer_screen();
        let text_width = size.0.min(screen.1 .0 - 120.0);
        let (width, height) = (text_width + 44.0, size.1 + 24.0);
        let frame = Rect(
            Point((screen.0 .0 + (screen.1 .0 - width) / 2.0).round(), screen.0 .1 + 120.0),
            Point(width.round(), height.round()),
        );

        // Borderless and never active, so the app in front stays in front.
        let panel = send!(class("NSPanel"), "alloc"; Ref);
        let panel = send!(panel, "initWithContentRect:styleMask:backing:defer:",
            frame => Rect, 1 << 7 => usize, 2 => usize, false => bool; Ref);
        send!(panel, "setLevel:", 25 => isize; ());
        send!(panel, "setOpaque:", false => bool; ());
        send!(panel, "setBackgroundColor:", send!(class("NSColor"), "clearColor"; Ref) => Ref; ());
        send!(panel, "setIgnoresMouseEvents:", true => bool; ());
        send!(panel, "setCollectionBehavior:", 1 | 1 << 8 => usize; ()); // every Space, over full screen

        let glass = send!(class("NSVisualEffectView"), "alloc"; Ref);
        let glass = send!(glass, "initWithFrame:", Rect(Point(0.0, 0.0), frame.1) => Rect; Ref);
        send!(glass, "setMaterial:", 13 => isize; ()); // HUD window
        send!(glass, "setState:", 1 => isize; ());
        send!(glass, "setWantsLayer:", true => bool; ());
        let layer = send!(glass, "layer"; Ref);
        send!(layer, "setCornerRadius:", frame.1 .1 / 2.0 => f64; ());
        send!(layer, "setMasksToBounds:", true => bool; ());
        let inside = Rect(Point(22.0, ((frame.1 .1 - size.1) / 2.0).round()), Point(text_width + 1.0, size.1));
        send!(label, "setFrame:", inside => Rect; ());
        send!(glass, "addSubview:", label => Ref; ());
        send!(panel, "setContentView:", glass => Ref; ());
        send!(panel, "orderFrontRegardless"; ());

        // Long lines stay up longer.
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 1.4 + text.chars().count() as f64 * 0.02, false);
        send!(send!(panel, "animator"; Ref), "setAlphaValue:", 0.0 => f64; ());
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.3, false);
    }
}

/// In AppKit coordinates, which start at the bottom of the main screen.
fn pointer_screen() -> Rect {
    unsafe {
        let main = CGDisplayBounds(CGMainDisplayID());
        let (mut display, mut count) = (0, 0);
        if let Some(event) = cf::Owned::new(CGEventCreate(null())) {
            CGGetDisplaysWithPoint(CGEventGetLocation(event.0), 1, &mut display, &mut count);
        }
        let b = if count > 0 { CGDisplayBounds(display) } else { main };
        Rect(Point(b.0 .0, main.1 .1 - b.0 .1 - b.1 .1), b.1)
    }
}

/// Shows the macOS request for the Accessibility permission, if it is not granted yet.
pub fn ask_permission() {
    unsafe {
        let options = CFDictionaryCreate(null(), &kAXTrustedCheckOptionPrompt, &kCFBooleanTrue, 1, null(), null());
        AXIsProcessTrustedWithOptions(options);
    }
}

pub fn settings() {
    load("AppKit");
    load("ServiceManagement");
    let shortcut = &settings::get().shortcut;
    let name = keys::pretty(shortcut);
    let valid = keys::parse(shortcut).is_some();
    let allowed = selection::allowed();
    let title = match (valid, allowed) {
        (false, _) => "That shortcut does not work".to_string(),
        (_, false) => "One permission to go".to_string(),
        _ => format!("{name} is ready"),
    };
    let body = match (valid, allowed) {
        (false, _) => format!("\u{201c}{name}\u{201d} is not a shortcut Option A understands. Open Settings to change it."),
        (_, false) => format!("To read what you highlight, Option A needs to be switched on in System Settings, under Privacy & Security > Accessibility.\n\nThen highlight anything and press {name}."),
        _ => format!("Highlight anything and press {name}. Files, folders, links and notes open. Sums, measures and prices are answered. Everything else is searched on the web."),
    };
    unsafe {
        let app = send!(class("NSApplication"), "sharedApplication"; Ref);
        send!(app, "setActivationPolicy:", 1 => isize; bool);
        let alert = send!(send!(class("NSAlert"), "alloc"; Ref), "init"; Ref);
        send!(alert, "setMessageText:", cf::string(&title).0 => Ref; ());
        send!(alert, "setInformativeText:", cf::string(&body).0 => Ref; ());
        let first = if allowed || !valid { "Done" } else { "Open System Settings" };
        for button in [first, "Settings\u{2026}", "Quit Option A"] {
            send!(alert, "addButtonWithTitle:", cf::string(button).0 => Ref; Ref);
        }
        // Enabled at login is 1.
        let login = send!(class("SMAppService"), "mainAppService"; Ref);
        let at_login = send!(login, "status"; isize) == 1;
        send!(alert, "setShowsSuppressionButton:", true => bool; ());
        let check = send!(alert, "suppressionButton"; Ref);
        send!(check, "setTitle:", cf::string("Open at login").0 => Ref; ());
        send!(check, "setState:", at_login as isize => isize; ());
        send!(app, "activateIgnoringOtherApps:", true => bool; ());
        let answer = send!(alert, "runModal"; isize);

        let wanted = send!(check, "state"; isize) == 1;
        if wanted && !at_login {
            send!(login, "registerAndReturnError:", null() => Ref; bool);
        } else if !wanted && at_login {
            send!(login, "unregisterAndReturnError:", null() => Ref; bool);
        }
        match answer {
            1000 if !allowed && valid => {
                let page = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
                let _ = Command::new("/usr/bin/open").arg(page).status();
            }
            1001 => {
                settings::create();
                let _ = Command::new("/usr/bin/open").args(["-t", &settings::path()]).status();
            }
            // The app that waits for the shortcut started this window.
            1002 if getppid() > 1 => {
                kill(getppid(), 15);
            }
            _ => {}
        }
    }
}
