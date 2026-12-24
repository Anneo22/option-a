//! Finds a file from its name alone, with Spotlight.

use crate::mac::{self, Owned, Ref};
use crate::settings;
use std::ptr::null;
use std::sync::mpsc;
use std::time::{Duration, Instant};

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
const TIMEOUT: Duration = Duration::from_millis(1500);

/// Bare names count as files only with one of these endings. "js" is left out: Next.js, Node.js.
const TYPES: &str = "pdf md txt rtf doc docx xls xlsx csv tsv ppt pptx pages numbers key epub html htm png jpg jpeg \
    heic gif webp svg tiff psd ai mp3 m4a wav flac mp4 mov mkv zip gz dmg json jsonl yaml yml toml xml plist log sql \
    sqlite rs py ts tsx jsx swift sh css ipynb gpx fit ics eml canvas base excalidraw app";
const GENERATED: [&str; 4] = ["/node_modules/", "/target/", "/.build/", "/.git/"];

pub fn name_of(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

pub fn looks_like_name(text: &str) -> bool {
    let Some((stem, ending)) = name_of(text).rsplit_once('.') else { return false };
    let ending = ending.to_lowercase();
    let known = TYPES.split(' ').any(|t| t == ending) || (ending == "js" && text.contains('/'));
    known && !stem.is_empty() && text.len() < 400 && !text.contains("://")
}

/// Files called `text`, or whose path ends with it, newest first. The first folder that has any wins.
pub fn find(text: &str) -> Vec<String> {
    let name = name_of(text);
    let ending = format!("/{}", text.trim_start_matches("./").trim_matches('/')).to_lowercase();
    let applications = name.to_lowercase().ends_with(".app").then(|| "/Applications".into());
    let started = Instant::now();
    // All folders at once, so the first one never waits for the others, or for a stuck Spotlight.
    let answers: Vec<_> = settings::get().folders.iter().cloned().chain(applications).map(|f| ask(name, f)).collect();
    let mut found = answers.into_iter().map(|answer| {
        let mut hits = answer.recv_timeout(TIMEOUT.saturating_sub(started.elapsed())).unwrap_or_default();
        hits.retain(|p| p.to_lowercase().ends_with(&ending) && !GENERATED.iter().any(|g| p.contains(g)));
        hits
    });
    let mut hits = found.find(|hits| !hits.is_empty()).unwrap_or_default();
    if hits.len() > 1 {
        hits.sort_by_cached_key(|p| std::cmp::Reverse(std::fs::metadata(p).and_then(|m| m.modified()).ok()));
    }
    hits
}

fn ask(name: &str, folder: String) -> mpsc::Receiver<Vec<String>> {
    let literal: String =
        name.chars().flat_map(|c| "\\\"*?".contains(c).then_some('\\').into_iter().chain([c])).collect();
    let (answer, receiver) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        let (path, folder) = (mac::string("kMDItemPath"), mac::list(&mac::string(&folder)));
        let question = mac::string(&format!("kMDItemFSName == \"{literal}\"c"));
        let query = Owned::new(MDQueryCreate(null(), question.0, null(), null()))?;
        MDQuerySetSearchScope(query.0, folder.0, 0);
        MDQueryExecute(query.0, SYNCHRONOUS);
        let item = |i| mac::text(Owned::new(MDItemCopyAttribute(MDQueryGetResultAtIndex(query.0, i), path.0))?.0);
        answer.send((0..MDQueryGetResultCount(query.0)).filter_map(item).collect()).ok()
    });
    receiver
}
