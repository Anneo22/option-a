//! Keyboard shortcuts, found by letter on whatever keyboard layout is in use.

use crate::cf::{self, Owned, Ref};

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
const F_KEYS: [u16; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];

/// The physical key that types `wanted`: Q's place on a French keyboard types A.
pub fn code(wanted: char) -> Option<u16> {
    unsafe {
        let source = Owned::new(TISCopyCurrentASCIICapableKeyboardLayoutInputSource())?;
        let data = TISGetInputSourceProperty(source.0, kTISPropertyUnicodeKeyLayoutData);
        if data.is_null() {
            return None;
        }
        let layout = cf::bytes(data).as_ptr();
        (0..128).find(|key| {
            let (mut dead, mut len, mut out) = (0, 0, [0u16; 4]);
            UCKeyTranslate(layout, *key, 3, 0, LMGetKbdType() as u32, 1, &mut dead, 4, &mut len, out.as_mut_ptr());
            len == 1 && char::from_u32(out[0] as u32) == Some(wanted)
        })
    }
}

/// "option+a" becomes a key and its modifiers.
pub fn parse(shortcut: &str) -> Option<(u16, u32)> {
    let mut parts: Vec<&str> = shortcut.split('+').map(str::trim).collect();
    let key = parts.pop()?;
    let mut modifiers = 0;
    for part in parts {
        modifiers |= match part {
            "option" | "opt" | "alt" => OPTION,
            "command" | "cmd" => COMMAND,
            "control" | "ctrl" => CONTROL,
            "shift" => SHIFT,
            _ => return None,
        };
    }
    if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()) {
        return F_KEYS.get(n.checked_sub(1)?).map(|k| (*k, modifiers));
    }
    let mut letters = key.chars();
    let letter = letters.next()?;
    // A bare letter, or one with only Shift, would swallow ordinary typing.
    if letters.next().is_some() || modifiers & !SHIFT == 0 {
        return None;
    }
    Some((code(letter)?, modifiers))
}

/// "option+a" becomes "Option+A".
pub fn pretty(shortcut: &str) -> String {
    let part = |p: &str| {
        let mut c = p.trim().chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    };
    shortcut.split('+').map(part).collect::<Vec<_>>().join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts() {
        assert_eq!(parse("option+a").map(|p| p.1), Some(OPTION));
        assert_eq!(parse("ctrl + shift + j").map(|p| p.1), Some(CONTROL | SHIFT));
        assert_eq!(parse("f5"), Some((96, 0)));
        for bad in ["a", "shift+a", "option+", "option+ab", "f13", "f0", "hyper+a", ""] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(pretty("option+a"), "Option+A");
    }
}
