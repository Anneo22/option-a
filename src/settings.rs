//! One small text file. Anything missing from it keeps its default.

use crate::mac;
use std::{env, fs, sync::OnceLock};

pub struct Settings {
    pub shortcut: String,
    pub search: String,
    pub currency: String,
    /// Where a bare file name is looked up, as full paths; earlier folders win.
    pub folders: Vec<String>,
}

const TEMPLATE: &str = "\
# Option A settings. Save this file, then open Option A again.

# Any of Option, Command, Control and Shift, then a letter or a digit.
shortcut = Option+A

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

/// Reads them again. A launcher can pass its own in OPTION_A_SETTINGS; tests see the defaults.
pub fn load() -> Settings {
    let text =
        if cfg!(test) { None } else { env::var("OPTION_A_SETTINGS").or_else(|_| fs::read_to_string(path())).ok() };
    parse(&text.unwrap_or_default())
}

pub fn home() -> String {
    env::var("HOME").unwrap_or_default()
}

pub fn path() -> String {
    home() + "/.config/option-a.conf"
}

/// Writes the starting file. True the first time only.
pub fn create() -> bool {
    let _ = fs::create_dir_all(home() + "/.config");
    fs::metadata(path()).is_err() && fs::write(path(), TEMPLATE).is_ok()
}

fn parse(text: &str) -> Settings {
    let find = |name: &str, text: &str| {
        let mut pairs = text.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim(), v.trim()));
        pairs.find(|(k, v)| *k == name && !v.is_empty()).map(|(_, v)| v.to_string())
    };
    let value = |name: &str| find(name, text).or_else(|| find(name, TEMPLATE)).unwrap_or_default();
    Settings {
        shortcut: value("shortcut"),
        search: value("search"),
        currency: find("currency", text).unwrap_or_else(mac::local_currency).to_uppercase(),
        folders: value("folders").split(';').map(str::trim).filter(|f| !f.is_empty()).map(full_path).collect(),
    }
}

fn full_path(folder: &str) -> String {
    match folder.trim_end_matches('/') {
        "iCloud Drive" => home() + "/Library/Mobile Documents/com~apple~CloudDocs",
        f if f.starts_with('/') => f.into(),
        f => format!("{}/{}", home(), f.trim_start_matches("~/")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        let s = parse("# shortcut = control+z\nshortcut = Control+Shift+J\nfolders = ~/Notes/; /Volumes/Disk; iCloud Drive;\nsearch =\ncurrency = gbp");
        assert_eq!(s.shortcut, "Control+Shift+J");
        assert_eq!(s.search, "https://www.google.com/search?q=");
        assert_eq!(s.currency, "GBP");
        assert_eq!(s.folders[..2], [home() + "/Notes", "/Volumes/Disk".into()]);
        assert!(s.folders[2].ends_with("com~apple~CloudDocs"));
        assert_eq!(parse("").folders.len(), 4);
        assert_eq!(parse("").currency.len(), 3);
    }
}
