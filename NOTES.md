# Typing Coach – notes for working on the app

Read this first in a new chat. It holds the rules for working on the app and what was decided so far.
Edit it in your own words; it is the source of truth.

## What the app is

- A 10-finger typing trainer for Mac, written in Rust: logic in `rust/core`, interface in `rust/ui` (Rust compiled to WebAssembly), Mac app in `rust/src-tauri` (Tauri 2).
- Download: release **mac-latest** on GitHub (`Typing-Coach.dmg`). Install and build steps: `rust/README.md`.
- The old web version (`src/`, the GitHub Pages link) stays online but is **not updated** any more.

## How to work with me (rules for Claude)

1. **Don't push to GitHub after small changes.** Save changes locally and push only when I say **"push it"**. Every push to `main` rebuilds the Mac app.
2. Checks and screenshots may run on the test branch **`ui-check`**: it never rebuilds the app or changes the download.
3. **Show before you change the look.** For design changes, show a screenshot or 2–3 variants first, and wait for my choice.
4. After a change, tell me what changed in plain words, what was tested, and what is not pushed yet.
5. Keep the app about typing: no mentions of Claude, no "English lessons".

## Design rules

- Style: the riso look (peach and green), light and dark mode, Options → Theme.
- **No round elements for choices:** choices are pills (the chosen one is filled), not radio circles. Icon buttons (gear, ×) are plain icons, no circles. Checkboxes stay square.
- **No hands** on the typing screen (removed on purpose). The keyboard shows the next key in its finger's color, and the hint names the finger.
- **Options is a popup** in the top-right corner (gear button), the page behind blurred. Closes with Esc, ×, or a click outside. Not a tab.
- **App size** is a small "− 100% +" in the Options header (⌘ + / ⌘ − / ⌘ 0), kept per Mac. Not a card.
- Speed is shown in **keys per minute (KPM)**, not words per minute.
- The app opens on **Practice**.
- Done today: an orange "✓ Done today" mark and a left bar on list rows.
- The top bar has the drill timer (hourglass), the Today stopwatch, sync state and, when there is one, the orange Update button.

## How the app works (rules that must stay)

- **Lessons and texts**: long texts and static lessons are split into parts of about 120 words with "Continue / Stop for today". One part marks it done today. "Reset progress" on a text starts it from part 1.
- **Drill timer**: set from the top bar, applies to drills only, not to lesson exercises or other fixed-length exercises.
- **Esc** leaves every exercise.
- **Weak words**: a word (3+ letters) becomes weak after at least 2 slips in the last 10 times typed, on 2 different days. Slips on weak keys don't count. It becomes "learned" after 7 good times in a row on 5 days within 14 days. Words can be added by hand and removed with ×. The weak-words drill has every weak word 7 times, never twice in a row. One-hand drills (left, right, both hands) never add weak words.
- **Reset today**: removes today's results, today's time and the Done today marks on all Macs. Stars and key/word statistics stay.
- **Reset all**: keeps settings and your texts.

## Sync between Macs (iCloud)

- Folder: `iCloud Drive/Typing Coach/`. Each Mac writes only its own `progress-<device>.json` and merges the others' files. The newest change wins per item, and deletions and resets apply everywhere.
- Kept per Mac, not synced: iCloud on/off, App size.
- Backups from the web version can be restored (Options → Restore a backup).

## Building and checks

- GitHub Actions (`.github/workflows/mac-app.yml`): core tests → WebAssembly build → browser tests and page screenshots → Mac build → release `mac-latest`.
- Before saying something works: `cargo test -p typing-core`, the browser tests (`rust/ui/tests/e2e.js`, they also check that the stylesheet is applied), and a look at the screenshots in the CI log.
- The app checks GitHub for updates (Options → Updates) and can update itself.
- Limits: the app is not notarized by Apple (first open: Control-click → Open). Claude's workspace can't build WebAssembly or the Mac app, so all builds and screenshots come from GitHub.
