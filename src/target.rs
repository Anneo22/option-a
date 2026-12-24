//! Decides what the highlighted text is.

use crate::files::{self, Lookup};
use crate::{answer, settings};
use std::path::Path;

#[derive(Debug, PartialEq, Clone)]
pub enum Item {
    Link(String),
    /// A note inside an Obsidian vault.
    Note(String),
    File(String),
    /// Scripts open in the text editor: opening one normally could run it.
    Edit(String),
    /// Programs and installers are shown in Finder, never started.
    Reveal(String),
}

#[derive(Debug, PartialEq)]
pub enum Action {
    /// What to open, plus a line to show when the choice is not obvious.
    Open(Vec<Item>, Option<String>),
    Say(String),
    /// A result: the line to show, and the value to put on the clipboard.
    Answer {
        shown: String,
        value: String,
    },
}

const DOMAINS: &[&str] = &[
    "com", "org", "net", "io", "it", "co", "uk", "dev", "app", "ai", "eu", "me", "gov", "edu", "info", "xyz", "so",
    "sh", "tv", "ly", "fm", "gg", "de", "fr", "es", "nl", "be", "ch", "at", "se", "no", "dk", "fi", "pl", "pt", "ie",
    "ca", "au", "nz", "jp", "br", "in", "us", "cc", "page", "blog", "site", "cloud", "tech", "news", "shop", "store",
    "online", "wiki",
];
const MAX_LINES: usize = 10;

pub fn decide(text: &str) -> Action {
    let text = text.trim();
    if text.is_empty() {
        return Action::Say("Nothing highlighted".into());
    }
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.len() > 1 {
        // A list where every line is a path or a link.
        if lines.len() <= MAX_LINES {
            let items: Option<Vec<Item>> = lines
                .iter()
                .map(|l| existing_path(l).map(|p| item_for(&p)).or_else(|| link(clean(l)).map(Item::Link)))
                .collect();
            if let Some(items) = items {
                return Action::Open(items, None);
            }
        }
        // A path the window wrapped over several lines.
        for joined in [lines.concat(), lines.join(" ")] {
            if let Some(path) = existing_path(&joined) {
                return Action::Open(vec![item_for(&path)], None);
            }
        }
        return Action::Open(vec![Item::Link(search(text))], None);
    }

    if let Some(path) = existing_path(text) {
        return Action::Open(vec![item_for(&path)], None);
    }
    if let Some(action) = note(text) {
        return action;
    }
    if let Some(a) = answer::answer(text, !cfg!(test)) {
        return Action::Answer { shown: a.shown, value: a.value };
    }
    let word = clean(text);
    if word.is_empty() {
        return Action::Say("Nothing highlighted".into());
    }
    let missing = looks_like_home_path(word);
    // "github.com/x/README.md" is a link; "deploy.sh" may be either, so files go first.
    if word.contains('/') && !missing {
        if let Some(url) = link(word) {
            return Action::Open(vec![Item::Link(url)], None);
        }
    }
    let plain = strip_position(&unescape(word)).to_string();
    if missing || files::looks_like_name(&plain) {
        match files::find(&plain, missing) {
            Lookup::One(path) => {
                let note = missing.then(|| format!("Moved, found it in {}", folder(&path)));
                return Action::Open(vec![item_for(&path)], note);
            }
            Lookup::Several(path, n) => {
                let note = format!("{n} files have that name, opened the newest, in {}", folder(&path));
                return Action::Open(vec![item_for(&path)], Some(note));
            }
            Lookup::TooMany(n) => return Action::Say(format!("{n} files have that name, highlight more of the path")),
            Lookup::None => {}
        }
    }
    if missing {
        return Action::Say(format!("File not found: {}", files::name_of(&plain)));
    }
    Action::Open(vec![Item::Link(link(word).unwrap_or_else(|| search(text)))], None)
}

/// [[Note]], [[Note#Heading]], [[Note|label]]
fn note(text: &str) -> Option<Action> {
    let name = text.strip_prefix("[[")?.strip_suffix("]]")?.split(['|', '#']).next()?.trim();
    if name.is_empty() || name.contains('[') {
        return None;
    }
    let file = if name.to_lowercase().ends_with(".md") { name.to_string() } else { format!("{name}.md") };
    Some(match files::find(&file, false) {
        Lookup::One(p) | Lookup::Several(p, _) => Action::Open(vec![item_for(&p)], None),
        _ => Action::Say(format!("No note called {name}")),
    })
}

fn folder(path: &str) -> String {
    let parent = Path::new(path).parent().and_then(|p| p.file_name());
    parent.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn item_for(path: &str) -> Item {
    use std::os::unix::fs::PermissionsExt;
    let p = Path::new(path);
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let runnable = || p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    match ext.as_str() {
        "sh" | "zsh" | "bash" | "command" | "tool" | "py" | "rb" | "pl" => Item::Edit(path.into()),
        "pkg" | "mpkg" | "terminal" | "workflow" | "action" | "scpt" | "jar" => Item::Reveal(path.into()),
        "app" if !path.starts_with("/Applications/") && !path.starts_with("/System/") => Item::Reveal(path.into()),
        // Notes open in Obsidian, not in the text editor.
        "md" | "canvas" | "base" if p.ancestors().any(|a| a.join(".obsidian").is_dir()) => Item::Note(path.into()),
        "" if runnable() => Item::Reveal(path.into()),
        _ => Item::File(path.into()),
    }
}

/// Removes the quotes, brackets and punctuation that get highlighted along with the text.
fn clean(text: &str) -> &str {
    // [label](target) keeps only the target.
    let text = match (text.starts_with('['), text.rfind("](")) {
        (true, Some(i)) if text.ends_with(')') => &text[i + 2..text.len() - 1],
        _ => text,
    };
    text.trim_start_matches(|c: char| c.is_whitespace() || "\"'`<([{“‘«".contains(c))
        .trim_end_matches(|c: char| c.is_whitespace() || "\"'`>)]},.;:!?”’»".contains(c))
}

fn existing_path(text: &str) -> Option<String> {
    let text = text.trim();
    // As written first: a real name can end in ")" or contain a backslash.
    for candidate in [text, clean(text)] {
        let decoded =
            candidate.strip_prefix("file://").map(|p| percent_decode(p.strip_prefix("localhost").unwrap_or(p)));
        let base = decoded.as_deref().unwrap_or(candidate);
        let percent = percent_decode(base);
        for form in [base.to_string(), unescape(base), percent] {
            let Some(full) = expand(&form) else { continue };
            for path in [full.as_str(), strip_position(&full)] {
                if path.len() > 1 && Path::new(path).exists() {
                    return Some(path.to_string());
                }
            }
        }
    }
    // Words after the path were highlighted too: keep the longest part that is a real file.
    let full = expand(&unescape(clean(text)))?;
    full.match_indices(' ')
        .rev()
        .map(|(i, _)| strip_position(clean(&full[..i])))
        .find(|p| Path::new(p).extension().is_some() && Path::new(p).is_file())
        .map(str::to_string)
}

fn expand(text: &str) -> Option<String> {
    let home = settings::home();
    if text.starts_with('/') {
        return Some(text.to_string());
    }
    ["~/", "$HOME/", "${HOME}/"].iter().find_map(|p| text.strip_prefix(p)).map(|rest| format!("{home}/{rest}"))
}

fn looks_like_home_path(text: &str) -> bool {
    ["~/", "$HOME/", "file://", "/Users/", "/Volumes/", "/Applications/", "/private/"]
        .iter()
        .any(|p| text.starts_with(p))
}

/// "main.rs:42:7" and "main.rs#L42" name the file main.rs.
fn strip_position(text: &str) -> &str {
    let mut t = text;
    if let Some((head, tail)) = t.rsplit_once("#L") {
        if tail.starts_with(|c: char| c.is_ascii_digit()) {
            t = head;
        }
    }
    for _ in 0..2 {
        match t.rsplit_once(':') {
            Some((head, tail)) if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit() || c == '-') => t = head,
            _ => break,
        }
    }
    t
}

/// Undoes Terminal escaping: "CAE\ Interactive\ IOS.pdf".
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.push(if c == '\\' { chars.next().unwrap_or('\\') } else { c });
    }
    out
}

fn percent_decode(text: &str) -> String {
    let b = text.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

fn link(word: &str) -> Option<String> {
    if word.is_empty() || word.contains(char::is_whitespace) {
        return None;
    }
    if let Some((scheme, rest)) = word.split_once("://") {
        let ok = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
        return (ok && !rest.is_empty() && scheme != "file").then(|| word.to_string());
    }
    if word.starts_with("mailto:") || word.starts_with("tel:") {
        return Some(word.to_string());
    }
    let host_end = word.find(['/', '?', '#']).unwrap_or(word.len());
    let host = &word[..host_end];
    if let Some((user, domain)) = host.split_once('@') {
        let ok = host_end == word.len()
            && !user.is_empty()
            && user.chars().all(|c| c.is_ascii_alphanumeric() || "._%+-".contains(c))
            && domain.contains('.')
            && labels_ok(domain);
        return ok.then(|| format!("mailto:{word}"));
    }
    let host = match host.split_once(':') {
        Some((h, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => h,
        Some(_) => return None,
        None => host,
    };
    if host == "localhost" && word.len() > host.len() {
        return Some(format!("http://{word}"));
    }
    let tld = host.rsplit_once('.')?.1.to_ascii_lowercase();
    (labels_ok(host) && (host.starts_with("www.") || DOMAINS.contains(&tld.as_str())))
        .then(|| format!("https://{word}"))
}

fn labels_ok(host: &str) -> bool {
    host.split('.').all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

pub fn search(text: &str) -> String {
    let short: String = text.chars().take(1500).collect();
    let words: Vec<&str> = short.split_whitespace().collect();
    format!("{}{}", settings::get().search, percent_encode(&words.join(" ")))
}

pub fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Item {
        match decide(text) {
            Action::Open(mut items, _) if items.len() == 1 => items.remove(0),
            other => panic!("{text:?} gave {other:?}"),
        }
    }
    fn url(text: &str) -> String {
        match one(text) {
            Item::Link(u) => u,
            other => panic!("{text:?} gave {other:?}"),
        }
    }
    /// A folder with awkward names, removed when the test ends.
    struct Dir(String);
    impl Dir {
        fn new(tag: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("option g ~{tag} {}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            Dir(d.canonicalize().unwrap().to_string_lossy().into_owned())
        }
        fn file(&self, name: &str) -> String {
            let p = format!("{}/{name}", self.0);
            std::fs::write(&p, "x").unwrap();
            p
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn paths_in_every_spelling() {
        let d = Dir::new("a");
        let pdf = d.file("CAE Interactive IOS.pdf");
        let want = Item::File(pdf.clone());
        let escaped = pdf.replace(' ', "\\ ").replace('~', "\\~");
        assert_eq!(one(&pdf), want);
        assert_eq!(one(&escaped), want);
        assert_eq!(one(&format!("{escaped} File example")), want);
        assert_eq!(one(&format!("  \"{pdf}\". ")), want);
        assert_eq!(one(&format!("'{pdf}'")), want);
        assert_eq!(one(&format!("`{pdf}:42:7`")), want);
        assert_eq!(one(&format!("{pdf}#L42")), want);
        assert_eq!(one(&format!("file://{}", pdf.replace(' ', "%20"))), want);
        assert_eq!(one(&format!("[the pdf]({})", pdf.replace(' ', "%20"))), want);
        assert_eq!(one(&pdf.replacen("Interactive", "\nInteractive", 1)), want);
        assert_eq!(one(&d.0), Item::File(d.0.clone()));
        let copy = d.file("scan (1)");
        assert_eq!(one(&copy), Item::File(copy.clone()));
    }

    #[test]
    fn several_lines() {
        let d = Dir::new("b");
        let (a, b) = (d.file("a.txt"), d.file("b.txt"));
        let got = decide(&format!("{a}\n{b}\nhttps://x.com/y"));
        assert_eq!(got, Action::Open(vec![Item::File(a), Item::File(b), Item::Link("https://x.com/y".into())], None));
        assert!(url("first line\nsecond line").ends_with("q=first%20line%20second%20line"));
    }

    #[test]
    fn scripts_and_programs_never_run() {
        use std::os::unix::fs::PermissionsExt;
        let d = Dir::new("c");
        let s = d.file("wipe.command");
        assert_eq!(one(&s), Item::Edit(s.clone()));
        let bin = d.file("program");
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(one(&bin), Item::Reveal(bin.clone()));
    }

    #[test]
    fn links() {
        assert_eq!(url("https://a.com/x?y=1"), "https://a.com/x?y=1");
        assert_eq!(url("(https://a.com/x)."), "https://a.com/x");
        assert_eq!(url("www.example.fr"), "https://www.example.fr");
        assert_eq!(url("github.com/a/README.md"), "https://github.com/a/README.md");
        assert_eq!(url("localhost:3000/a"), "http://localhost:3000/a");
        assert_eq!(url("someone@example.com"), "mailto:someone@example.com");
        assert_eq!(url("obsidian://open?vault=x"), "obsidian://open?vault=x");
        assert_eq!(url("[site](https://a.com)"), "https://a.com");
    }

    #[test]
    fn everything_else_is_a_search() {
        for t in [
            "hello world",
            "/r/italy",
            "3.14",
            "e.g",
            "and/or",
            "Next.js",
            "C++ & Rust?",
            "10:30",
            "perché",
            "FR1234",
            "LIMF",
        ] {
            assert!(url(t).starts_with("https://www.google.com/search?q="), "{t}");
        }
        assert!(url("C++ & Rust").ends_with("q=C%2B%2B%20%26%20Rust"));
        assert_eq!(decide("  \n "), Action::Say("Nothing highlighted".into()));
        assert_eq!(decide("\"\""), Action::Say("Nothing highlighted".into()));
    }

    #[test]
    fn odd_input_does_not_crash() {
        for t in ["%", "%2", "/%zz", "\\", "/\\", "[](", "[]()", "~/", "/", "é%C3", "://", "@", ":", "file://"] {
            decide(t);
        }
    }
}
