//! One small text file. Anything missing from it keeps its default.

use crate::cf;
use std::sync::OnceLock;

pub struct Settings {
    pub shortcut: String,
    pub search: String,
    pub currency: String,
    /// Where a bare file name is looked up, as full paths; earlier folders win.
    pub folders: Vec<String>,
}

const TEMPLATE: &str = "\
# Option A settings. Save this file, then open Option A again.

# Modifiers: option, command, control, shift. Then a letter, a digit, or f1 to f12.
shortcut = option+a

# The highlighted text goes on the end of this address.
search = https://www.google.com/search?q=

# Prices are converted into this currency. Remove the # to choose one.
# currency = EUR

# Where to look for a file by its name. Earlier folders win.
folders = Desktop; Documents; Downloads; iCloud Drive
";

pub fn get() -> &'static Settings {
    static SETTINGS: OnceLock<Settings> = OnceLock::new();
    SETTINGS.get_or_init(load)
}

/// Reads the file again. Tests always see the defaults.
pub fn load() -> Settings {
    let file = if cfg!(test) { None } else { std::fs::read_to_string(path()).ok() };
    parse(file.as_deref().unwrap_or(TEMPLATE))
}

pub fn path() -> String {
    format!("{}/.config/option-a.conf", home())
}

/// Writes the starting file. True the first time only.
pub fn create() -> bool {
    let path = path();
    if std::path::Path::new(&path).exists() {
        return false;
    }
    let _ = std::fs::create_dir_all(format!("{}/.config", home()));
    std::fs::write(path, TEMPLATE).is_ok()
}

pub fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn parse(text: &str) -> Settings {
    let find = |name: &str, text: &str| {
        text.lines()
            .filter_map(|l| l.trim().split_once('='))
            .find(|(k, v)| k.trim() == name && !v.trim().is_empty())
            .map(|(_, v)| v.trim().to_string())
    };
    let value = |name: &str| find(name, text).or_else(|| find(name, TEMPLATE)).unwrap_or_default();
    Settings {
        shortcut: value("shortcut").to_lowercase(),
        search: value("search"),
        currency: find("currency", text).unwrap_or_else(cf::local_currency).to_uppercase(),
        folders: value("folders").split(';').map(str::trim).filter(|f| !f.is_empty()).map(full_path).collect(),
    }
}

fn full_path(folder: &str) -> String {
    let folder = folder.trim_end_matches('/');
    match folder {
        "iCloud Drive" => format!("{}/Library/Mobile Documents/com~apple~CloudDocs", home()),
        f if f.starts_with('/') => f.to_string(),
        f => format!("{}/{}", home(), f.trim_start_matches("~/")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        let s = parse("# shortcut = control+z\nshortcut = Control+Shift+J\nfolders = ~/Notes/; /Volumes/Disk; iCloud Drive;\nsearch =\ncurrency = gbp");
        assert_eq!(s.shortcut, "control+shift+j");
        assert_eq!(s.search, "https://www.google.com/search?q=");
        assert_eq!(s.currency, "GBP");
        assert_eq!(s.folders[..2], [format!("{}/Notes", home()), "/Volumes/Disk".into()]);
        assert!(s.folders[2].ends_with("com~apple~CloudDocs"));
        assert_eq!(parse("").folders.len(), 4);
        assert_eq!(parse("").currency.len(), 3);
    }
}
