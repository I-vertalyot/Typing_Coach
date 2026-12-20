//! Saving progress to disk and syncing it through a shared folder (iCloud Drive on the Mac).
//!
//! Every device writes only its own file, `progress-<device>.json`, into the shared folder, and
//! reads the files of the other devices. Because no two devices ever write the same file, iCloud
//! never has to resolve a conflict, and nothing is lost when two Macs practice at the same time.
//! On reading, all files are merged with [`crate::state::merge`].

use crate::state::{merge, State};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const PREFIX: &str = "progress-";

/// Write a file so that a reader never sees half of it: write a temporary file, then rename.
pub fn write_atomic(path: &Path, data: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{name}.tmp"));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)
}

pub fn read_state(path: &Path) -> Option<State> {
    let s = fs::read_to_string(path).ok()?;
    serde_json::from_str(&s).ok()
}

/// A device's file in the shared folder.
pub fn own_file(folder: &Path, device: &str) -> PathBuf {
    folder.join(format!("{PREFIX}{device}.json"))
}

/// iCloud keeps files that are not downloaded yet as hidden placeholders: `.name.json.icloud`.
/// Returns the real names of such files, so the caller can ask macOS to download them.
pub fn placeholders(folder: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(folder) else { return vec![] };
    rd.flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            let real = n.strip_prefix('.')?.strip_suffix(".icloud")?.to_string();
            (real.starts_with(PREFIX) && real.ends_with(".json")).then(|| folder.join(real))
        })
        .collect()
}

/// Files of the other devices: path → last change.
pub fn other_files(folder: &Path, device: &str) -> BTreeMap<PathBuf, SystemTime> {
    let mut out = BTreeMap::new();
    let Ok(rd) = fs::read_dir(folder) else { return out };
    let own = format!("{PREFIX}{device}.json");
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with(PREFIX) && n.ends_with(".json") && n != own {
            if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
                out.insert(e.path(), m);
            }
        }
    }
    out
}

pub struct SyncResult {
    pub state: State,
    /// Something new arrived from another device (the screen should update).
    pub changed_local: bool,
    /// The merged copy has something this device's file lacks (write it).
    pub changed_own: bool,
    pub devices: usize,
}

/// Merge the files of all other devices into `current`.
pub fn merge_folder(folder: &Path, device: &str, current: &State) -> SyncResult {
    let mut st = current.clone();
    let mut changed_local = false;
    let files = other_files(folder, device);
    for path in files.keys() {
        if let Some(remote) = read_state(path) {
            let m = merge(&st, &remote, device);
            if m.changed_vs_local {
                changed_local = true;
            }
            st = m.state;
        }
    }
    let own = read_state(&own_file(folder, device));
    let changed_own = own.as_ref() != Some(&st);
    SyncResult { state: st, changed_local, changed_own, devices: files.len() }
}
