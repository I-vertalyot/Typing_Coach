# Typing Coach for Mac (Rust + Tauri)

This is the current version of Typing Coach. Everything is written in Rust: the logic (`core`), the interface (`ui`, compiled to WebAssembly) and the Mac app (`src-tauri`, Tauri 2). It has the same lessons, drills, weak keys and words, static lessons, texts, metronome, timer and stopwatch as the web version, which stays online but is no longer updated.

## Install

1. Download **Typing-Coach.dmg** from the release [mac-latest](https://github.com/I-vertalyot/Typing_Coach/releases/tag/mac-latest). The release is rebuilt after every change.
2. Open the DMG and drag **Typing Coach** to Applications.
3. The app is not notarized by Apple (that needs a paid Apple Developer account). The first time, Control-click the app and choose **Open**, then **Open** again. If macOS still blocks it, go to System Settings → Privacy & Security and click **Open Anyway**.

It runs on macOS 11 or later, on Apple silicon and Intel.

## Sync between Macs with iCloud

Sync uses your iCloud Drive; there is no account or sign-in in the app.

- Turn on iCloud Drive on each Mac (System Settings → your name → iCloud → iCloud Drive).
- In the app, **Options → iCloud sync** is on by default. The top bar shows the sync state.
- Progress is saved in `iCloud Drive/Typing Coach/`. Each Mac writes only its own file, `progress-<this Mac>.json`, and reads the other Macs' files, so two Macs never overwrite each other. The app merges everything: history, daily minutes, key and word statistics, lesson stars, text positions, your texts and static lessons. Deleting a text deletes it on every Mac; resets (weak keys, weak words, Reset all) apply everywhere.
- The app checks for changes from other Macs about every 8 seconds, and right away with **Sync now**. iCloud itself can take from seconds to a few minutes to move a file between Macs.
- **Show the folder** opens the folder in Finder. Turning sync off keeps your progress on this Mac only (in `~/Library/Application Support/io.github.ivertalyot.typingcoach/`).

## Move your progress from the web version

1. In the web version: **Options → Copy a backup**.
2. In the Mac app: **Options → Restore a backup**, paste, and confirm. The backup is merged with what is already in the app.

## Build it yourself

GitHub Actions (`.github/workflows/mac-app.yml`) does all of this on every push to `rust/`: core tests, the WebAssembly build, browser tests of the interface, then the Mac build and the release.

```sh
# tests of the logic and the iCloud merge
cd rust && cargo test -p typing-core

# the interface in a browser (needs the wasm32 target and Trunk)
rustup target add wasm32-unknown-unknown
cargo install trunk
cd rust/ui && trunk serve        # http://localhost:8080, progress saved in the browser
trunk build --release && node tests/e2e.js dist   # browser tests (needs Playwright)

# the Mac app (on a Mac)
cargo install tauri-cli --version "^2"
cd rust/ui && trunk build --release
cd ../src-tauri && cargo tauri icon icons/app-icon.png && cargo tauri build
```

## Where things are

| Folder | What it holds |
|---|---|
| `core/` | All rules: lessons and layouts (`data/*.json`), drills, weak keys and words, stars, parts of long texts, the progress state and how two states merge, the iCloud folder files (`files.rs`). Tests in `core/tests/`. |
| `ui/` | The interface in Rust (web-sys), one module per page: `learn.rs`, `practice.rs`, `progress_view.rs`, `options.rs`, `keys.rs`; the typing engine in `typing.rs`; `platform.rs` talks to the Mac app. |
| `src-tauri/` | The Mac app: saving, the device id, and iCloud sync (`src/main.rs`). |
| `export-content.js` | Copies the lesson texts from the web version's `src/` into `core/data/`. |

To add a static lesson, add it to `core/data/content.json` under `library`, or use **Add a lesson** in the app.
