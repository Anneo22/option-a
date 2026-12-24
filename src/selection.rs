//! Reads the highlighted text. Asks the app directly first; if the app does not
//! answer, presses Cmd+C and puts the clipboard back as it was.

use crate::mac::{self, Owned, Ref};
use crate::{keys, permission};
use std::ptr::null;
use std::thread::sleep;
use std::time::{Duration, Instant};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> Ref;
    fn AXUIElementSetMessagingTimeout(element: Ref, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: Ref, name: Ref, value: *mut Ref) -> i32;
    fn CGEventSourceCreate(state: i32) -> Ref;
    fn CGEventSourceFlagsState(state: i32) -> u64;
    fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
    fn CGEventSetFlags(event: Ref, flags: u64);
    fn CGEventPost(tap: u32, event: Ref);
    fn PasteboardCreate(name: Ref, board: *mut Ref) -> i32;
    fn PasteboardSynchronize(board: Ref) -> u32;
    fn PasteboardClear(board: Ref) -> i32;
    fn PasteboardGetItemCount(board: Ref, count: *mut usize) -> i32;
    fn PasteboardGetItemIdentifier(board: Ref, index: usize, item: *mut Ref) -> i32;
    fn PasteboardCopyItemFlavors(board: Ref, item: Ref, formats: *mut Ref) -> i32;
    fn PasteboardGetItemFlavorFlags(board: Ref, item: Ref, format: Ref, flags: *mut u32) -> i32;
    fn PasteboardCopyItemFlavorData(board: Ref, item: Ref, format: Ref, data: *mut Ref) -> i32;
    fn PasteboardPutItemFlavor(board: Ref, item: Ref, format: Ref, data: Ref, flags: u32) -> i32;
    fn CFArrayGetCount(a: Ref) -> isize;
    fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
}

const COMMAND: u64 = 1 << 20;
const OTHER_MODIFIERS: u64 = 1 << 17 | 1 << 18 | 1 << 19; // shift, control, option
const MODIFIED: u32 = 1; // another app wrote to the clipboard since the last look
const TRANSLATED: u32 = 1 << 8; // a format macOS derives by itself, no need to save it
const TEXT: &str = "public.utf8-plain-text";
const FILE: &str = "public.file-url";

/// `None` when macOS does not let this program read that app.
pub fn read(app: i32) -> Option<String> {
    if !permission::granted() {
        return None;
    }
    if let Some(text) = ask(app).filter(|t| !t.trim().is_empty()) {
        return Some(text);
    }
    permission::covers_front_app().then(|| copy().unwrap_or_default())
}

/// Puts an answer on the clipboard, ready to paste.
pub fn put(text: &str) {
    if let Some(board) = Board::clipboard() {
        board.write(&[vec![(TEXT.into(), mac::data(text.as_bytes()))]]);
    }
}

fn ask(app: i32) -> Option<String> {
    let mut element = Owned::new(unsafe { AXUIElementCreateApplication(app) })?;
    for name in ["AXFocusedUIElement", "AXSelectedText"] {
        element = fetch(|value| unsafe {
            AXUIElementSetMessagingTimeout(element.0, 0.2);
            AXUIElementCopyAttributeValue(element.0, mac::string(name).0, value)
        })?;
    }
    unsafe { mac::text(element.0) }
}

/// Calls an Apple function that hands its result back through a pointer.
fn fetch(call: impl FnOnce(*mut Ref) -> i32) -> Option<Owned> {
    let mut value = null();
    call(&mut value);
    Owned::new(value)
}

fn copy() -> Option<String> {
    let board = Board::clipboard()?;
    let saved = board.items();
    // Option is still held from the shortcut; some apps would see Cmd+Option+C.
    wait(400, || (unsafe { CGEventSourceFlagsState(1) } & OTHER_MODIFIERS == 0).then_some(()));
    press_command_c();
    let mut changed = false;
    let text = wait(600, || {
        // Some apps clear the clipboard a moment before filling it, so keep looking.
        changed |= board.changed();
        changed.then(|| board.text(FILE).and_then(|url| mac::path(&url)).or_else(|| board.text(TEXT))).flatten()
    });
    if changed {
        board.put_back(saved);
    }
    text
}

fn wait<T>(milliseconds: u64, mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + Duration::from_millis(milliseconds);
    loop {
        match ready() {
            None if Instant::now() < end => sleep(Duration::from_millis(2)),
            result => return result,
        }
    }
}

fn press_command_c() {
    let key = keys::code('c').unwrap_or(8);
    unsafe {
        let source = Owned::new(CGEventSourceCreate(-1)); // private: ignores keys physically held
        for down in [true, false] {
            let source = source.as_ref().map_or(null(), |s| s.0);
            if let Some(event) = Owned::new(CGEventCreateKeyboardEvent(source, key, down)) {
                CGEventSetFlags(event.0, COMMAND);
                CGEventPost(1, event.0);
            }
        }
    }
}

/// One copied thing in all its formats.
type Item = Vec<(String, Owned)>;

struct Board(Owned);

impl Board {
    fn clipboard() -> Option<Board> {
        Board::open(mac::string("com.apple.pasteboard.clipboard").0)
    }

    fn open(name: Ref) -> Option<Board> {
        let board = Board(fetch(|board| unsafe { PasteboardCreate(name, board) })?);
        board.changed(); // forget earlier changes
        Some(board)
    }

    fn changed(&self) -> bool {
        unsafe { PasteboardSynchronize(self.0 .0) & MODIFIED != 0 }
    }

    fn ids(&self) -> Vec<Ref> {
        let (mut count, mut id) = (0, null());
        unsafe { PasteboardGetItemCount(self.0 .0, &mut count) };
        let mut id_at = |i| (unsafe { PasteboardGetItemIdentifier(self.0 .0, i, &mut id) } == 0).then_some(id);
        (1..=count).filter_map(&mut id_at).collect()
    }

    fn data(&self, id: Ref, format: Ref) -> Option<Owned> {
        fetch(|data| unsafe { PasteboardCopyItemFlavorData(self.0 .0, id, format, data) })
    }

    fn text(&self, format: &str) -> Option<String> {
        let format = mac::string(format);
        let data = self.ids().into_iter().find_map(|id| self.data(id, format.0))?;
        String::from_utf8(unsafe { mac::bytes(data.0) }).ok().filter(|s| !s.is_empty())
    }

    /// Every item in every format, so copied images and formatted text survive too.
    fn items(&self) -> Vec<Item> {
        let formats = |id: Ref| {
            let list = fetch(|list| unsafe { PasteboardCopyItemFlavors(self.0 .0, id, list) })?;
            let item = |i| unsafe {
                let (format, mut flags) = (CFArrayGetValueAtIndex(list.0, i), 0);
                PasteboardGetItemFlavorFlags(self.0 .0, id, format, &mut flags);
                let original = flags & TRANSLATED == 0;
                original.then(|| Some((mac::text(format)?, self.data(id, format)?))).flatten()
            };
            Some((0..unsafe { CFArrayGetCount(list.0) }).filter_map(item).collect())
        };
        self.ids().into_iter().filter_map(formats).collect()
    }

    fn write(&self, items: &[Item]) {
        unsafe { PasteboardClear(self.0 .0) };
        self.changed();
        for (i, item) in items.iter().enumerate() {
            for (format, data) in item {
                let id = std::ptr::without_provenance(i + 1);
                unsafe { PasteboardPutItemFlavor(self.0 .0, id, mac::string(format).0, data.0, 0) };
            }
        }
    }

    fn put_back(&self, mut items: Vec<Item>) {
        if let Some(first) = items.first_mut() {
            // Clipboard managers skip anything carrying this marker, so history gets no duplicate.
            first.push(("org.nspasteboard.TransientType".into(), mac::data(b"")));
        }
        self.write(&items);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_comes_back_in_every_format() {
        let board = Board::open(null()).unwrap(); // a private one with a unique name
        let formats = ["public.png", "public.rtf", TEXT];
        let item = |n: u8| -> Item {
            formats.iter().map(|f| (f.to_string(), mac::data(format!("old {n} {f}").as_bytes()))).collect()
        };
        board.write(&[item(1), item(2)]);
        let saved = board.items();
        assert_eq!(saved.len(), 2);

        board.write(&[vec![(TEXT.into(), mac::data("the sélection".as_bytes()))]]);
        assert_eq!(board.text(TEXT).as_deref(), Some("the sélection"));
        assert_eq!(board.text(FILE), None);

        board.put_back(saved);
        let back = board.items();
        assert_eq!(back.len(), 2);
        for (n, item) in back.iter().enumerate() {
            for f in formats {
                let data = &item.iter().find(|(name, _)| name == f).unwrap().1;
                assert_eq!(unsafe { mac::bytes(data.0) }, format!("old {} {f}", n + 1).into_bytes());
            }
        }
    }
}
