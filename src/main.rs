//! Option A: opens whatever text is highlighted.
//!
//!   option-a                 wait for the shortcut (what opening the app does)
//!   option-a --selection     act on the current selection once, for other launchers
//!   option-a "text"          act on this text; put -- before text that may start with a dash
//!   option-a --print "text"  say what would happen, open nothing

mod answer;
mod app;
mod files;
mod keys;
mod mac;
mod permission;
mod selection;
mod settings;
mod target;
mod window;

use std::process::{Command, Stdio};
use target::{Action, Item};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let said = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => return app::wait_for_shortcut(),
        ["--window"] => return window::settings(),
        ["--press", app] => {
            return act_on_selection(app.parse().unwrap_or(0)).iter().for_each(|line| window::message(line))
        }
        ["--selection"] => act_on_selection(mac::front_app()),
        ["--version"] => Some(concat!("Option A ", env!("CARGO_PKG_VERSION")).into()),
        ["--print", ref text @ ..] => Some(format!("{:?}", target::decide(&text.join(" ")))),
        ["--", ref text @ ..] | ref text => act(&text.join(" ")),
    };
    if let Some(line) = said {
        println!("{line}");
    }
}

fn act_on_selection(app: i32) -> Option<String> {
    match selection::read(app) {
        Some(text) => act(&text),
        None => Some("Option A may not read this app yet. Open Option A to see how to allow it".into()),
    }
}

/// Does the right thing with the text; returns a line to show, if there is one.
fn act(text: &str) -> Option<String> {
    match target::decide(text) {
        Action::Open(items, note) => {
            let failed = items.iter().filter(|item| !open(item)).count();
            if failed > 0 {
                Some("No app could open it".into())
            } else {
                note
            }
        }
        Action::Answer(line, value) => {
            selection::put(&value);
            Some(line)
        }
        Action::Say(line) => Some(line),
    }
}

fn open(item: &Item) -> bool {
    let run = |args: &[&str]| {
        let status = Command::new("/usr/bin/open").args(args).stderr(Stdio::null()).status();
        status.is_ok_and(|s| s.success())
    };
    match item {
        // A file type no app claims (.lock, .toml) still opens as text.
        Item::Open(target) => run(&[target]) || (target.starts_with('/') && run(&["-t", target])),
        Item::Edit(path) => run(&["-t", path]),
        Item::Reveal(path) => run(&["-R", path]),
    }
}
