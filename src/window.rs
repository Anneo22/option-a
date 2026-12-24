//! The two things Option A ever draws: a short message, and its settings window.
//! AppKit is loaded only here, in a process that ends when the window closes.

use crate::mac::{class, load, string, Ref};
use crate::{keys, permission, send, settings};
use std::process::Command;
use std::ptr::null;

#[repr(C)]
#[derive(Clone, Copy)]
struct Point(f64, f64);
#[repr(C)]
#[derive(Clone, Copy)]
struct Rect(Point, Point);

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFRunLoopDefaultMode: Ref;
    fn CFRunLoopRunInMode(mode: Ref, seconds: f64, once: bool) -> i32;
}
extern "C" {
    fn getppid() -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
}

/// AppKit, without a Dock icon.
fn app() -> Ref {
    load("AppKit");
    unsafe {
        let app = send!(class(c"NSApplication"), "sharedApplication"; Ref);
        send!(app, "setActivationPolicy:", 1 => isize; bool);
        app
    }
}

/// A quiet pill near the bottom of the screen in use. It never takes the keyboard.
pub fn message(text: &str) {
    app();
    unsafe {
        let screen = send!(send!(class(c"NSScreen"), "mainScreen"; Ref), "frame"; Rect);
        let label = send!(class(c"NSTextField"), "labelWithString:", string(text).0 => Ref; Ref);
        let font = send!(class(c"NSFont"), "systemFontOfSize:weight:", 15.0 => f64, 0.23 => f64; Ref);
        send!(label, "setFont:", font => Ref; ());
        let Point(width, height) = send!(label, "fittingSize"; Point);
        let width = width.min(screen.1 .0 - 120.0).ceil();
        let size = Point(width + 44.0, height + 24.0);
        send!(label, "setFrame:", Rect(Point(22.0, 12.0), Point(width, height)) => Rect; ());

        let left = (screen.0 .0 + (screen.1 .0 - size.0) / 2.0).round();
        let panel = send!(send!(class(c"NSPanel"), "alloc"; Ref), "initWithContentRect:styleMask:backing:defer:",
            Rect(Point(left, screen.0 .1 + 120.0), size) => Rect, 1 << 7 => usize, 2 => usize, false => bool; Ref);
        send!(panel, "setLevel:", 25 => isize; ());
        send!(panel, "setOpaque:", false => bool; ());
        send!(panel, "setBackgroundColor:", send!(class(c"NSColor"), "clearColor"; Ref) => Ref; ());
        send!(panel, "setIgnoresMouseEvents:", true => bool; ());
        send!(panel, "setCollectionBehavior:", 1 | 1 << 8 => usize; ()); // every Space, over full screen

        let glass = send!(send!(class(c"NSVisualEffectView"), "alloc"; Ref), "init"; Ref);
        send!(glass, "setMaterial:", 13 => isize; ()); // HUD window
        send!(glass, "setState:", 1 => isize; ());
        send!(glass, "setWantsLayer:", true => bool; ());
        send!(send!(glass, "layer"; Ref), "setCornerRadius:", size.1 / 2.0 => f64; ());
        send!(glass, "addSubview:", label => Ref; ());
        send!(panel, "setContentView:", glass => Ref; ());
        send!(panel, "orderFrontRegardless"; ());

        // Long lines stay up longer.
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 1.4 + text.chars().count() as f64 * 0.02, false);
    }
}

pub fn settings() {
    let app = app();
    load("ServiceManagement");
    let shortcut = &settings::get().shortcut;
    let (title, body, first) = if keys::parse(shortcut).is_none() {
        let body = format!("\u{201c}{shortcut}\u{201d} is not a shortcut Option A understands. Change it in Settings.");
        ("That shortcut does not work".into(), body, "Done")
    } else if !permission::granted() {
        let body = format!("Option A needs your permission to read what you highlight.\n\nOpen System Settings with the button below. Switch Option A on in the list, or add it with + if it is not there.\n\nIf macOS then offers Choose Apps, Option A works only in the apps you pick.\n\nThen highlight anything and press {shortcut}.");
        ("One permission to go".into(), body, "Open System Settings")
    } else {
        let body = format!("Highlight anything and press {shortcut}. Files, folders, links and notes open. Sums, measures and prices are answered. Everything else is searched on the web.");
        (format!("{shortcut} is ready"), body, "Done")
    };
    unsafe {
        let alert = send!(send!(class(c"NSAlert"), "alloc"; Ref), "init"; Ref);
        send!(alert, "setMessageText:", string(&title).0 => Ref; ());
        send!(alert, "setInformativeText:", string(&body).0 => Ref; ());
        for button in [first, "Settings\u{2026}", "Quit Option A"] {
            send!(alert, "addButtonWithTitle:", string(button).0 => Ref; Ref);
        }
        let login = send!(class(c"SMAppService"), "mainAppService"; Ref);
        let at_login = send!(login, "status"; isize) == 1;
        send!(alert, "setShowsSuppressionButton:", true => bool; ());
        let check = send!(alert, "suppressionButton"; Ref);
        send!(check, "setTitle:", string("Open at login").0 => Ref; ());
        send!(check, "setState:", at_login as isize => isize; ());
        send!(app, "activateIgnoringOtherApps:", true => bool; ());
        let answer = send!(alert, "runModal"; isize);

        match (at_login, send!(check, "state"; isize) == 1) {
            (false, true) => send!(login, "registerAndReturnError:", null() => Ref; bool),
            (true, false) => send!(login, "unregisterAndReturnError:", null() => Ref; bool),
            _ => true,
        };
        let page = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
        match answer {
            1000 if first != "Done" => drop(Command::new("/usr/bin/open").arg(page).status()),
            1001 => {
                settings::create();
                drop(Command::new("/usr/bin/open").args(["-t", &settings::path()]).status());
            }
            // The app that waits for the shortcut started this window.
            1002 if getppid() > 1 => drop(kill(getppid(), 15)),
            _ => {}
        }
    }
}
