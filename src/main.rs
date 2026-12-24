//! Option A: opens whatever text is highlighted.
//!
//!   option-a               wait for the shortcut (what opening the app does)
//!   option-a --selection   act on the current selection once, for other launchers
//!   option-a "text"        act on this text
//!   option-a --print "text"  say what would happen, open nothing

mod answer;
mod app;
mod cf;
mod files;
mod keys;
mod selection;
mod settings;
mod target;
mod window;

use std::process::{Command, Stdio};
use target::{Action, Item};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => app::wait_for_shortcut(),
        Some("--window") => window::settings(),
        Some("--press") => {
            if let Some(message) = act_on_selection() {
                window::message(&message);
            }
        }
        Some("--selection") => say(act_on_selection()),
        Some("--print") => println!("{:?}", target::decide(&args[1..].join(" "))),
        Some("--version") => println!("Option A {}", env!("CARGO_PKG_VERSION")),
        Some(_) => say(act(&args.join(" "))),
    }
}

fn say(message: Option<String>) {
    if let Some(message) = message {
        println!("{message}");
    }
}

fn act_on_selection() -> Option<String> {
    if !selection::allowed() {
        return Some("Allow Option A in System Settings > Privacy & Security > Accessibility".into());
    }
    act(&selection::read())
}

/// Does the right thing with the text; returns a line to show, if there is one.
fn act(text: &str) -> Option<String> {
    match target::decide(text) {
        Action::Open(items, note) => {
            let failed = items.iter().filter(|i| !open(i)).count();
            match items[..] {
                // No app handles this kind of link.
                [Item::Link(_)] if failed > 0 => {
                    open(&Item::Link(target::search(text)));
                    None
                }
                _ if failed > 0 => Some("macOS could not open it".into()),
                _ => note,
            }
        }
        Action::Answer { shown, value } => {
            selection::put(&value);
            Some(shown)
        }
        Action::Say(message) => Some(message),
    }
}

fn open(item: &Item) -> bool {
    let run = |args: &[&str]| {
        let status = Command::new("/usr/bin/open").args(args).stderr(Stdio::null()).status();
        status.is_ok_and(|s| s.success())
    };
    match item {
        Item::Link(url) => run(&[url]),
        Item::Note(path) => run(&[&format!("obsidian://open?path={}", target::percent_encode(path))]) || run(&[path]),
        // A file type no app claims (.lock, .toml) still opens as text.
        Item::File(path) => run(&[path]) || run(&["-t", path]),
        Item::Edit(path) => run(&["-t", path]),
        Item::Reveal(path) => run(&["-R", path]),
    }
}
