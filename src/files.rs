//! Finds a file from its name alone, with Spotlight.

use crate::cf::{self, Owned, Ref};
use crate::settings;
use std::ptr::null;
use std::sync::mpsc;
use std::time::Duration;

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn MDQueryCreate(a: Ref, question: Ref, columns: Ref, sorting: Ref) -> Ref;
    fn MDQuerySetSearchScope(query: Ref, folders: Ref, options: u32);
    fn MDQueryExecute(query: Ref, options: usize) -> bool;
    fn MDQueryGetResultCount(query: Ref) -> isize;
    fn MDQueryGetResultAtIndex(query: Ref, index: isize) -> Ref;
    fn MDItemCopyAttribute(item: Ref, name: Ref) -> Ref;
}
const SYNCHRONOUS: usize = 1;

/// Bare names count as files only with one of these endings. "js" is left out: Next.js, Node.js.
const TYPES: &[&str] = &[
    "pdf",
    "md",
    "txt",
    "rtf",
    "doc",
    "docx",
    "xls",
    "xlsx",
    "csv",
    "tsv",
    "ppt",
    "pptx",
    "pages",
    "numbers",
    "key",
    "epub",
    "html",
    "htm",
    "png",
    "jpg",
    "jpeg",
    "heic",
    "gif",
    "webp",
    "svg",
    "tiff",
    "psd",
    "ai",
    "mp3",
    "m4a",
    "wav",
    "flac",
    "mp4",
    "mov",
    "mkv",
    "zip",
    "gz",
    "dmg",
    "json",
    "jsonl",
    "yaml",
    "yml",
    "toml",
    "xml",
    "plist",
    "log",
    "sql",
    "sqlite",
    "rs",
    "py",
    "ts",
    "tsx",
    "jsx",
    "swift",
    "sh",
    "css",
    "ipynb",
    "gpx",
    "fit",
    "ics",
    "eml",
    "canvas",
    "base",
    "excalidraw",
    "app",
];
const TIMEOUT: Duration = Duration::from_millis(1500);
const TOO_MANY: usize = 10;

pub enum Lookup {
    None,
    One(String),
    /// The newest match, and how many there were.
    Several(String, usize),
    TooMany(usize),
}

pub fn name_of(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

pub fn looks_like_name(text: &str) -> bool {
    let Some((stem, ext)) = name_of(text).rsplit_once('.') else { return false };
    let ext = ext.to_ascii_lowercase();
    !stem.is_empty()
        && text.len() < 400
        && !text.contains("://")
        && (TYPES.contains(&ext.as_str()) || (text.contains('/') && ext == "js"))
}

/// `moved`: the full path no longer exists, so match on the name only.
pub fn find(text: &str, moved: bool) -> Lookup {
    let name = name_of(text);
    if name.is_empty() {
        return Lookup::None;
    }
    let tail = match !moved && text.contains('/') {
        true => format!("/{}", text.trim_start_matches("./").trim_start_matches('/')).to_lowercase(),
        false => String::new(),
    };
    let mut folders = settings::get().folders.clone();
    if name.to_lowercase().ends_with(".app") {
        folders.push("/Applications".into());
    }
    let all: Vec<String> = spotlight(name, &folders)
        .into_iter()
        .filter(|p| p.to_lowercase().ends_with(&tail))
        .filter(|p| !["/node_modules/", "/target/", "/.build/", "/.git/"].iter().any(|x| p.contains(x)))
        .collect();
    let within = |folder: &String| -> Vec<String> {
        all.iter().filter(|p| p.starts_with(&format!("{folder}/"))).cloned().collect()
    };
    let mut hits = folders.iter().map(within).find(|h| !h.is_empty()).unwrap_or_default();
    match hits.len() {
        0 => Lookup::None,
        1 => Lookup::One(hits.remove(0)),
        n if n > TOO_MANY => Lookup::TooMany(n),
        n => {
            let changed = |p: &String| std::fs::metadata(p).and_then(|m| m.modified()).ok();
            Lookup::Several(hits.into_iter().max_by_key(changed).unwrap_or_default(), n)
        }
    }
}

/// One question to Spotlight for all folders, asked from inside this program.
fn spotlight(name: &str, folders: &[String]) -> Vec<String> {
    let mut literal = String::new();
    for c in name.chars() {
        if "\\\"*?".contains(c) {
            literal.push('\\');
        }
        literal.push(c);
    }
    let question = format!("kMDItemFSName == \"{literal}\"c");
    let folders = folders.to_vec();
    let (tx, rx) = mpsc::channel();
    // On its own thread: if Spotlight is stuck, give up on it and carry on.
    std::thread::spawn(move || tx.send(ask(&question, &folders)));
    rx.recv_timeout(TIMEOUT).unwrap_or_default()
}

fn ask(question: &str, folders: &[String]) -> Vec<String> {
    let path = cf::string("kMDItemPath");
    let scope = cf::array(&folders.iter().map(|f| cf::string(f)).collect::<Vec<_>>());
    unsafe {
        let Some(query) = Owned::new(MDQueryCreate(null(), cf::string(question).0, null(), null())) else {
            return vec![];
        };
        MDQuerySetSearchScope(query.0, scope.0, 0);
        if !MDQueryExecute(query.0, SYNCHRONOUS) {
            return vec![];
        }
        (0..MDQueryGetResultCount(query.0))
            .filter_map(|i| cf::text(Owned::new(MDItemCopyAttribute(MDQueryGetResultAtIndex(query.0, i), path.0))?.0))
            .collect()
    }
}
