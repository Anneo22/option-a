//! Keyboard shortcuts, found by letter on whatever keyboard layout is in use.

use crate::mac::{self, Owned, Ref};

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: Ref;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> Ref;
    fn TISGetInputSourceProperty(source: Ref, name: Ref) -> Ref;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        max: usize,
        len: *mut usize,
        out: *mut u16,
    ) -> i32;
}

const COMMAND: u32 = 1 << 8;
const SHIFT: u32 = 1 << 9;
const OPTION: u32 = 1 << 11;
const CONTROL: u32 = 1 << 12;

/// The physical key that types `wanted`: Q's place on a French keyboard types A.
pub fn code(wanted: char) -> Option<u16> {
    unsafe {
        let source = Owned::new(TISCopyCurrentASCIICapableKeyboardLayoutInputSource())?;
        let layout = TISGetInputSourceProperty(source.0, kTISPropertyUnicodeKeyLayoutData);
        let layout = (!layout.is_null()).then(|| mac::bytes(layout))?;
        (0..128).find(|key| {
            let (mut dead, mut len, mut out, kind) = (0, 0, [0; 4], LMGetKbdType().into());
            UCKeyTranslate(layout.as_ptr(), *key, 3, 0, kind, 1, &mut dead, 4, &mut len, out.as_mut_ptr());
            len == 1 && char::from_u32(out[0].into()) == Some(wanted)
        })
    }
}

/// "Option+A" becomes a key and its modifiers.
pub fn parse(shortcut: &str) -> Option<(u16, u32)> {
    let shortcut = shortcut.to_lowercase();
    let (modifiers, key) = shortcut.rsplit_once('+')?;
    let modifiers = modifiers.split('+').try_fold(0, |all, part| {
        Some(
            all | match part.trim() {
                "option" | "alt" => OPTION,
                "command" | "cmd" => COMMAND,
                "control" | "ctrl" => CONTROL,
                "shift" => SHIFT,
                _ => return None,
            },
        )
    })?;
    // Shift alone would swallow ordinary typing.
    let key = key.trim().parse().ok().filter(|_| modifiers != SHIFT)?;
    Some((code(key)?, modifiers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts() {
        assert_eq!(parse("Option+A").map(|p| p.1), Some(OPTION));
        assert_eq!(parse("ctrl + shift + j").map(|p| p.1), Some(CONTROL | SHIFT));
        for bad in ["a", "shift+a", "option+", "option+ab", "hyper+a", "+a", ""] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
