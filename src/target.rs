//! Decides what the highlighted text is.

use crate::{answer, files, settings};
use std::path::Path;

#[derive(Debug, PartialEq)]
pub enum Item {
    /// A link, or the path of a file or folder.
    Open(String),
    /// Scripts open in the text editor: opening one normally could run it.
    Edit(String),
    /// Installers, and programs outside Applications, are shown in Finder, never started.
    Reveal(String),
}

#[derive(Debug, PartialEq)]
pub enum Action {
    /// What to open, and a line to show when the choice is not obvious.
    Open(Vec<Item>, Option<String>),
    /// A result: the line to show, and the value to put on the clipboard.
    Answer(String, String),
    Say(String),
}

const DOMAINS: &str = "com org net io it co uk dev app ai eu me gov edu info xyz so sh tv ly fm gg de fr es nl be ch \
    at se no dk fi pl pt ie ca au nz jp br in us cc page blog site cloud tech news shop store online wiki";
const HOME: [&str; 3] = ["~/", "$HOME/", "${HOME}/"];
const MAX: usize = 10;

pub fn decide(text: &str) -> Action {
    let text = text.trim();
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.len() > 1 {
        // Every line a path or a link, or one path that the window wrapped.
        let item = |l: &&str| existing_path(l).map(item_for).or_else(|| link(clean(l)).map(Item::Open));
        let list = (lines.len() <= MAX).then(|| lines.iter().map(item).collect()).flatten();
        let wrapped = || existing_path(&lines.concat()).or_else(|| existing_path(&lines.join(" ")));
        let items = list.or_else(|| wrapped().map(|p| vec![item_for(p)]));
        return Action::Open(items.unwrap_or_else(|| vec![search(text)]), None);
    }
    if let Some(path) = existing_path(text) {
        return Action::Open(vec![item_for(path)], None);
    }
    if let Some(name) = note_name(text) {
        return match files::find(&format!("{}.md", name.trim_end_matches(".md"))).into_iter().next() {
            Some(path) => Action::Open(vec![item_for(path)], None),
            None => Action::Say(format!("No note called {name}")),
        };
    }
    if let Some((shown, value)) = answer::answer(text, !cfg!(test)) {
        return Action::Answer(shown, value);
    }
    let word = clean(text);
    if word.is_empty() {
        return Action::Say("Nothing highlighted".into());
    }
    let full = HOME.iter().chain(&["file://", "/Users/", "/Volumes/", "/Applications/", "/private/"]);
    let missing = full.into_iter().any(|p| word.starts_with(p));
    let url = link(word).map(Item::Open);
    // "github.com/x/README.md" is a link; "deploy.sh" may be either, so files go first.
    if url.is_none() || missing || !word.contains('/') {
        let plain = unescape(word);
        let mut name = strip_position(&plain);
        if missing {
            name = files::name_of(name); // it may have moved
        }
        let mut hits = if missing || files::looks_like_name(name) { files::find(name) } else { vec![] };
        let count = hits.len();
        if count > MAX {
            return Action::Say(format!("{count} files have that name, highlight more of the path"));
        }
        if count > 0 {
            let path = hits.swap_remove(0);
            let folder = files::name_of(path.rsplit_once('/').map_or("", |p| p.0));
            let note = match count {
                1 if missing => Some(format!("Moved, found it in {folder}")),
                1 => None,
                _ => Some(format!("{count} files have that name, opened the newest, in {folder}")),
            };
            return Action::Open(vec![item_for(path)], note);
        }
        if missing {
            return Action::Say(format!("File not found: {name}"));
        }
    }
    Action::Open(vec![url.unwrap_or_else(|| search(text))], None)
}

/// [[Note]], [[Note#Heading]], [[Note|label]]
fn note_name(text: &str) -> Option<&str> {
    let name = text.strip_prefix("[[")?.strip_suffix("]]")?.split(['|', '#']).next()?.trim();
    (!name.is_empty() && !name.contains('[')).then_some(name)
}

fn item_for(path: String) -> Item {
    use std::os::unix::fs::PermissionsExt;
    let p = Path::new(&path);
    let ending = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ending.as_str() {
        "sh" | "zsh" | "bash" | "command" | "tool" | "py" | "rb" | "pl" => Item::Edit(path),
        "pkg" | "mpkg" | "terminal" | "workflow" | "action" | "scpt" | "jar" => Item::Reveal(path),
        "app" if !path.starts_with("/Applications/") && !path.starts_with("/System/") => Item::Reveal(path),
        // Notes open in Obsidian, not in the text editor.
        "md" | "canvas" | "base" if p.ancestors().any(|a| a.join(".obsidian").is_dir()) => {
            Item::Open(format!("obsidian://open?path={}", percent_encode(&path)))
        }
        "" if p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) => Item::Reveal(path),
        _ => Item::Open(path),
    }
}

/// Removes the quotes, brackets and punctuation that get highlighted along with the text.
fn clean(text: &str) -> &str {
    // [label](target) keeps only the target.
    let target =
        text.strip_prefix('[').and_then(|t| t.strip_suffix(')')).and_then(|t| t.rsplit_once("](")).map(|t| t.1);
    let mut rest = target.unwrap_or(text).trim_start_matches(|c: char| c.is_whitespace() || "\"'`<([{“‘«".contains(c));
    while let Some(last) = rest.chars().next_back().filter(|&c| c.is_whitespace() || "\"'`>)]},.;:!?”’»".contains(c))
    {
        // A bracket that also opens inside belongs to the text: wiki/Example_(film)
        let pair = ["()", "[]", "{}"].into_iter().find(|p| p.ends_with(last));
        if pair.is_some_and(|p| rest.matches(&p[..1]).count() >= rest.matches(last).count()) {
            break;
        }
        rest = &rest[..rest.len() - last.len_utf8()];
    }
    rest
}

fn existing_path(text: &str) -> Option<String> {
    // As written first: a real name can end in ")" or contain a backslash.
    for base in [text.trim(), clean(text)] {
        let base = base.strip_prefix("file://").map_or(base, |p| p.strip_prefix("localhost").unwrap_or(p));
        for full in [base.to_string(), unescape(base), percent_decode(base)].iter().filter_map(|t| expand(t)) {
            for path in [full.as_str(), strip_position(&full)] {
                if path.len() > 1 && Path::new(path).exists() {
                    return Some(path.into());
                }
            }
        }
    }
    // Words after the path were highlighted too: keep the longest part that is a real file.
    let full = expand(&unescape(clean(text)))?;
    let mut parts = full.rmatch_indices(' ').map(|(i, _)| strip_position(clean(&full[..i])));
    parts.find(|p| Path::new(p).extension().is_some() && Path::new(p).is_file()).map(String::from)
}

fn expand(text: &str) -> Option<String> {
    let in_home = || HOME.iter().find_map(|p| text.strip_prefix(p)).map(|rest| format!("{}/{rest}", settings::home()));
    if text.starts_with('/') {
        Some(text.into())
    } else {
        in_home()
    }
}

/// "main.rs:42:7" and "main.rs#L42" name the file main.rs.
fn strip_position(text: &str) -> &str {
    let number = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == '-');
    let head = |t| match str::rsplit_once(t, ':') {
        Some((head, tail)) if number(tail) => head,
        _ => t,
    };
    let text = text.rsplit_once("#L").filter(|t| t.1.starts_with(|c: char| c.is_ascii_digit())).map_or(text, |t| t.0);
    head(head(text))
}

/// Undoes Terminal escaping: "CAE\ Interactive\ IOS.pdf".
fn unescape(text: &str) -> String {
    let mut chars = text.chars();
    std::iter::from_fn(|| chars.next().map(|c| if c == '\\' { chars.next().unwrap_or(c) } else { c })).collect()
}

fn percent_decode(text: &str) -> String {
    let mut parts = text.split('%');
    let mut out = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        match part.get(..2).and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            Some(byte) => out.extend([&[byte], &part.as_bytes()[2..]].concat()),
            None => out.extend([b"%", part.as_bytes()].concat()),
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.into())
}

pub fn percent_encode(text: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.~".contains(&b);
    text.bytes().map(|b| if plain(b) { (b as char).into() } else { format!("%{b:02X}") }).collect()
}

fn link(word: &str) -> Option<String> {
    let all = |t: &str, extra: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c));
    let domain = |t: &str| t.contains('.') && t.split('.').all(|label| all(label, "-"));
    if word.contains(char::is_whitespace) {
        return None;
    }
    if let Some((scheme, rest)) = word.split_once("://") {
        let ok = all(scheme, "+-.") && scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme != "file";
        return (ok && !rest.is_empty()).then(|| word.into());
    }
    if word.starts_with("mailto:") || word.starts_with("tel:") {
        return Some(word.into());
    }
    let host = word.split(['/', '?', '#']).next()?;
    if let Some((user, at)) = host.split_once('@') {
        return (host == word && all(user, "._%+-") && domain(at)).then(|| format!("mailto:{word}"));
    }
    let (host, port) = host.split_once(':').unwrap_or((host, "0"));
    if port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if host == "localhost" && word != host {
        return Some(format!("http://{word}"));
    }
    let known = |end: &str| DOMAINS.split(' ').any(|d| d == end);
    let ok = domain(host) && (host.starts_with("www.") || known(&host.rsplit('.').next()?.to_lowercase()));
    ok.then(|| format!("https://{word}"))
}

fn search(text: &str) -> Item {
    let short: String = text.chars().take(1500).collect();
    let words: Vec<&str> = short.split_whitespace().collect();
    Item::Open(settings::get().search.clone() + &percent_encode(&words.join(" ")))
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
            Item::Open(u) => u,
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
        let want = Item::Open(pdf.clone());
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
        assert_eq!(one(&d.0), Item::Open(d.0.clone()));
        let copy = d.file("scan (1)");
        assert_eq!(one(&copy), Item::Open(copy.clone()));
    }

    #[test]
    fn several_lines() {
        let d = Dir::new("b");
        let (a, b) = (d.file("a.txt"), d.file("b.txt"));
        let got = decide(&format!("{a}\n{b}\nhttps://x.com/y"));
        assert_eq!(got, Action::Open(vec![Item::Open(a), Item::Open(b), Item::Open("https://x.com/y".into())], None));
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
        assert_eq!(url("https://a.com/b_(c)"), "https://a.com/b_(c)");
        assert_eq!(url("(https://a.com/b_(c))."), "https://a.com/b_(c)");
        assert_eq!(url("[film](https://a.com/b_(c))"), "https://a.com/b_(c)");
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
