//! Reads the highlighted text. Asks the app directly first; if the app does not
//! answer, presses Cmd+C and puts the clipboard back as it was.

use crate::cf::{self, Owned, Ref};
use crate::keys;
use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::{Duration, Instant};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateSystemWide() -> Ref;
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
    fn PasteboardGetItemIdentifier(board: Ref, index: isize, item: *mut Ref) -> i32;
    fn PasteboardCopyItemFlavors(board: Ref, item: Ref, flavors: *mut Ref) -> i32;
    fn PasteboardGetItemFlavorFlags(board: Ref, item: Ref, flavor: Ref, flags: *mut u32) -> i32;
    fn PasteboardCopyItemFlavorData(board: Ref, item: Ref, flavor: Ref, data: *mut Ref) -> i32;
    fn PasteboardPutItemFlavor(board: Ref, item: Ref, flavor: Ref, data: Ref, flags: u32) -> i32;
    fn CFArrayGetCount(a: Ref) -> isize;
    fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
}

const COMMAND: u64 = 1 << 20;
const OTHER_MODIFIERS: u64 = 1 << 17 | 1 << 18 | 1 << 19; // shift, control, option
const MODIFIED: u32 = 1; // set by PasteboardSynchronize when another app wrote to it
const TRANSLATED: u32 = 1 << 8; // a format macOS derives by itself, no need to save it
const TEXT: &str = "public.utf8-plain-text";
const FILE: &str = "public.file-url";

/// Whether macOS lets this program read other apps.
pub fn allowed() -> bool {
    unsafe { AXIsProcessTrusted() }
}

pub fn read() -> String {
    let asked = ask_app().filter(|t| !t.trim().is_empty());
    asked.or_else(|| copy(&Board::clipboard()?)).unwrap_or_default()
}

/// Puts an answer on the clipboard, ready to paste.
pub fn put(text: &str) {
    if let Some(board) = Board::clipboard() {
        board.write(&[vec![(TEXT.into(), cf::data(text.as_bytes()))]]);
    }
}

fn ask_app() -> Option<String> {
    let system = Owned::new(unsafe { AXUIElementCreateSystemWide() })?;
    let focused = attribute(&system, "AXFocusedUIElement")?;
    let selected = attribute(&focused, "AXSelectedText")?;
    unsafe { cf::text(selected.0) }
}

fn attribute(element: &Owned, name: &str) -> Option<Owned> {
    let mut value = null();
    unsafe {
        AXUIElementSetMessagingTimeout(element.0, 0.2);
        AXUIElementCopyAttributeValue(element.0, cf::string(name).0, &mut value);
    }
    Owned::new(value)
}

fn copy(board: &Board) -> Option<String> {
    let saved = board.read();
    board.changed(); // forget earlier changes

    // Option is still held from the shortcut; some apps would see Cmd+Option+C.
    let start = Instant::now();
    while unsafe { CGEventSourceFlagsState(1) } & OTHER_MODIFIERS != 0 && start.elapsed() < Duration::from_millis(400) {
        sleep(Duration::from_millis(2));
    }
    press_command_c();

    let start = Instant::now();
    let (mut text, mut changed) = (None, false);
    while text.is_none() && start.elapsed() < Duration::from_millis(600) {
        sleep(Duration::from_millis(2));
        // Some apps clear the clipboard a moment before filling it, so keep looking.
        changed |= board.changed();
        if changed {
            text = board.text(FILE).or_else(|| board.text(TEXT));
        }
    }
    if changed {
        board.restore(saved);
    }
    text
}

fn press_command_c() {
    let key = keys::code('c').unwrap_or(8);
    unsafe {
        let source = Owned::new(CGEventSourceCreate(-1)); // private: ignores keys physically held
        for down in [true, false] {
            let event = CGEventCreateKeyboardEvent(source.as_ref().map_or(null(), |s| s.0), key, down);
            if let Some(event) = Owned::new(event) {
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
        Board::named(cf::string("com.apple.pasteboard.clipboard").0)
    }

    fn named(name: Ref) -> Option<Board> {
        let mut board = null();
        unsafe { PasteboardCreate(name, &mut board) };
        let board = Board(Owned::new(board)?);
        board.changed();
        Some(board)
    }

    /// Whether another app wrote to it since the last look.
    fn changed(&self) -> bool {
        unsafe { PasteboardSynchronize(self.0 .0) & MODIFIED != 0 }
    }

    fn items(&self) -> Vec<Ref> {
        let mut count = 0;
        unsafe { PasteboardGetItemCount(self.0 .0, &mut count) };
        (1..=count as isize)
            .filter_map(|i| {
                let mut item = null();
                let ok = unsafe { PasteboardGetItemIdentifier(self.0 .0, i, &mut item) } == 0;
                ok.then_some(item)
            })
            .collect()
    }

    fn data(&self, item: Ref, format: Ref) -> Option<Owned> {
        let mut data = null();
        unsafe { PasteboardCopyItemFlavorData(self.0 .0, item, format, &mut data) };
        Owned::new(data)
    }

    fn text(&self, format: &str) -> Option<String> {
        let format = cf::string(format);
        let data = self.items().into_iter().find_map(|item| self.data(item, format.0))?;
        String::from_utf8(unsafe { cf::bytes(data.0) }.to_vec()).ok().filter(|s| !s.is_empty())
    }

    /// Every item in every format, so copied images and formatted text survive too.
    fn read(&self) -> Vec<Item> {
        let formats = |item: Ref| {
            let mut list = null();
            unsafe { PasteboardCopyItemFlavors(self.0 .0, item, &mut list) };
            let Some(list) = Owned::new(list) else { return vec![] };
            (0..unsafe { CFArrayGetCount(list.0) })
                .filter_map(|i| unsafe {
                    let format = CFArrayGetValueAtIndex(list.0, i);
                    let mut flags = 0;
                    PasteboardGetItemFlavorFlags(self.0 .0, item, format, &mut flags);
                    if flags & TRANSLATED != 0 {
                        return None;
                    }
                    Some((cf::text(format)?, self.data(item, format)?))
                })
                .collect()
        };
        self.items().into_iter().map(formats).collect()
    }

    fn write(&self, items: &[Item]) {
        unsafe {
            PasteboardClear(self.0 .0);
            self.changed();
            for (i, item) in items.iter().enumerate() {
                for (format, data) in item {
                    let id = null_mut::<u8>().wrapping_add(i + 1).cast_const().cast();
                    PasteboardPutItemFlavor(self.0 .0, id, cf::string(format).0, data.0, 0);
                }
            }
        }
    }

    fn restore(&self, mut items: Vec<Item>) {
        if let Some(first) = items.first_mut() {
            // Clipboard managers skip anything carrying this marker, so history gets no duplicate.
            first.push(("org.nspasteboard.TransientType".into(), cf::data(b"")));
        }
        self.write(&items);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_comes_back_in_every_format() {
        let board = Board::named(null()).unwrap(); // a private one with a unique name
        let formats = ["public.png", "public.rtf", TEXT];
        let item = |n: u8| -> Item {
            formats.iter().map(|f| (f.to_string(), cf::data(format!("old {n} {f}").as_bytes()))).collect()
        };
        board.write(&[item(1), item(2)]);
        let saved = board.read();
        assert_eq!(saved.len(), 2);

        board.write(&[vec![(TEXT.into(), cf::data("the sélection".as_bytes()))]]);
        assert_eq!(board.text(TEXT).as_deref(), Some("the sélection"));
        assert_eq!(board.text(FILE), None);

        board.restore(saved);
        let back = board.read();
        assert_eq!(back.len(), 2);
        for (n, item) in back.iter().enumerate() {
            for f in formats {
                let data = &item.iter().find(|(name, _)| name == f).unwrap().1;
                assert_eq!(unsafe { cf::bytes(data.0) }, format!("old {} {f}", n + 1).as_bytes());
            }
        }
    }
}
