<img src="icon/icon.png" width="128" alt="Option A icon: a highlighted letter A">

# Option A

[![checks](https://github.com/Anneo22/option-a/actions/workflows/checks.yml/badge.svg?branch=main)](https://github.com/Anneo22/option-a/actions/workflows/checks.yml)

Option A is a small macOS app with one shortcut: highlight text in any app, press **Option+A**, and it opens as what it is. A file path opens the file, a link opens the page, a sum shows its answer, and anything else becomes a web search.

## Why Option A

**Because it picks for you.** PopClip and the apps like it answer a highlight with a bar of buttons, and wait. Option A looks at the text, does the obvious thing and gets out of the way: no buttons, no menu bar icon, no Option B.

| | Option A | [PopClip](https://www.popclip.app) | [OpenClip](https://github.com/ganeshmshetty/openclip) |
|---|---|---|---|
| You highlight text, then | press one shortcut | pick a button from a bar | pick a button from a bar |
| Price | Free | One-time purchase, or Setapp | Free |
| Open source | Yes | No | Yes |
| Download | 1.3 MB | 5.6 MB | 16.6 MB |
| Extensions | None | 250+ | 100+ |

It is also quick. In an app that hands over its selection, reading the text and deciding what it is takes less than a tenth of a second on an M4 Pro.

If you want to *change* text, by translating it, rewriting it or fixing its case, get PopClip. Option A opens things and answers sums, and that is all it does.

And yes, the shortcut is the name. If Option+A is taken, or you are more of an Option+B person, [pick another one](#settings).

## Install

Download [Option-A.dmg](https://github.com/Anneo22/option-a/releases/latest/download/Option-A.dmg), drag Option A to Applications and open it. It is signed and notarised by Apple, and needs macOS 13 or later.

The first time, it needs your permission to read the text you highlight. Its window has a button that opens the right page of **System Settings > Privacy & Security**. What you do there depends on your macOS:

| macOS | Page | What to do |
|---|---|---|
| 27.3 or later | System & App Protection Override | Press **+**, pick Option A, then allow every app or choose the ones it may read |
| 27.0 to 27.2 | Device Control and Data Access | Switch Option A on |
| 26 or earlier | Accessibility | Switch Option A on |

## What it recognises

| Highlighted | What happens |
|---|---|
| `~/Documents/plan.pdf`, `/tmp/My\ File.txt:42`, `file://…` | The file or folder opens. Quotes, escapes, line numbers and stray words after the path are handled |
| `plan.pdf`, `src/main.rs` | The file is found by name with Spotlight and opens |
| `example.com/page`, `localhost:3000/x`, `zoommtg://…` | The link opens |
| `[[Meeting notes]]`, or any file in an [Obsidian](https://obsidian.md) vault | The note opens in Obsidian |
| An email address | A new message starts |
| `12% of 340`, `(3 + 4) * 2`, `80 - 15%` | The answer appears for a moment and is copied |
| `35,000 ft`, `72 °F`, `5 km to mi` | Same, converted |
| `$50`, `50 usd to gbp`, `€1.2M` | Same, at the day's rate |
| Up to 10 lines, each a path or a link | They all open |
| Anything else | A web search |

A name such as `plan.pdf` opens a file only if one with exactly that name exists. If up to ten do, the most recently changed one opens and a message says so. If none does, the text is treated as a link or a search.

**A download or a script never runs.** Scripts open in your text editor, and programs and installers are shown in Finder. Only apps already in your Applications folder open.

## Settings

Open Option A again while it is running to get its one window: open at login, settings, quit. Settings is a text file, `~/.config/option-a.conf`:

```ini
shortcut = Option+A
search = https://www.google.com/search?q=
currency = EUR
folders = Desktop; Documents; Downloads; iCloud Drive
```

A shortcut is any of Option, Command, Control and Shift, plus a letter or a digit. `folders` is where bare file names are looked up, and earlier folders win. After saving, open Option A again to apply a new shortcut.

## How it stays small

The app that stays open does nothing but wait for the shortcut, which macOS delivers to it, so it does not watch your typing. Each press starts a second, short-lived copy that reads the selection, acts and quits. It is written in Rust with no third-party packages, talking to macOS directly.

It asks the app in front for the selected text. Apps that do not answer get a Cmd+C instead, and your clipboard is put back afterwards in every format it held.

## Privacy

Nothing you highlight is stored or sent anywhere, apart from the web search you asked for. Currency rates come from [Frankfurter](https://frankfurter.dev): the request contains two currency codes, never the text or the amount, and the rate is kept for 12 hours.

## Limits

- **Option+A no longer types its character** (`å` on most layouts). If you write in a Nordic language, pick another shortcut in the settings.
- **Clipboard managers** may record the text copied by the Cmd+C route. The copy that is put back carries the [standard marker](http://nspasteboard.org) asking them to skip it, but not all of them do.
- **It is not on the Mac App Store.** Apple does not let apps sold there read the text you highlight in other apps.
- **No automatic updates.** Watch the repository's releases to hear about new versions.
- Developed on Apple silicon with macOS 27. The Intel build is untested.

## With Raycast instead of the app

If you use [Raycast](https://raycast.com), the extension in [`raycast`](raycast) does the same without a second app open or a second permission. With [Node](https://nodejs.org) installed:

```sh
cd raycast && npm install && npm run dev
```

Then give its command, Open Selection, the shortcut Option+A in Raycast's settings.

## From a terminal or another launcher

```sh
OPTION_A="/Applications/Option A.app/Contents/MacOS/option-a"
"$OPTION_A" --selection            # act on what is highlighted
"$OPTION_A" "12% of 340"           # act on this text: prints = 40.8 (copied)
"$OPTION_A" --print "plan.pdf"     # say what would happen, open nothing
```

With `--selection`, the launcher is what needs the permission instead of Option A.

## Build it yourself

With [Rust](https://rustup.rs) and the Xcode command line tools:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo test
scripts/build-app.sh
```

This leaves `Option A.app` in `dist`. What it recognises lives in `src/target.rs`, units and currencies in `src/answer.rs`.

## License

[Apache 2.0](LICENSE). The Raycast extension is [MIT](raycast/LICENSE), as its store requires.
