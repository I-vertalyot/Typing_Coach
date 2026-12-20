//! Typing Coach for Mac. The interface is the Rust/WebAssembly crate in `../ui`; this backend saves
//! progress in the app's data folder and syncs it through iCloud Drive
//! (`iCloud Drive/Typing Coach/progress-<this Mac>.json`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{Emitter, Manager};
use typing_core::files::{merge_folder, other_files, own_file, placeholders, read_state, write_atomic};
use typing_core::state::State;

#[derive(Default)]
struct Inner {
    data_dir: PathBuf,
    device: String,
    icloud: bool,
    state: State,
    last_sync: f64,
    devices: usize,
    error: String,
    seen: BTreeMap<PathBuf, SystemTime>,
}

type Shared = Arc<Mutex<Inner>>;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct SyncInfo {
    app: bool,
    enabled: bool,
    available: bool,
    folder: String,
    devices: usize,
    last_sync: f64,
    error: String,
}

fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

/// `~/Library/Mobile Documents/com~apple~CloudDocs` exists when iCloud Drive is on.
fn icloud_root() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let p = PathBuf::from(home).join("Library/Mobile Documents/com~apple~CloudDocs");
    p.is_dir().then_some(p)
}

fn folder() -> Option<PathBuf> {
    icloud_root().map(|r| r.join("Typing Coach"))
}

fn info(i: &Inner) -> SyncInfo {
    SyncInfo {
        app: true,
        enabled: i.icloud,
        available: icloud_root().is_some(),
        folder: folder().map(|f| f.display().to_string().replace(&std::env::var("HOME").unwrap_or_default(), "~")).unwrap_or_default(),
        devices: i.devices,
        last_sync: i.last_sync,
        error: i.error.clone(),
    }
}

fn prefs_path(i: &Inner) -> PathBuf {
    i.data_dir.join("prefs.json")
}

fn save_local(i: &Inner) {
    let _ = write_atomic(&i.data_dir.join("state.json"), &serde_json::to_string(&i.state).unwrap_or_default());
}

/// Read the other Macs' files and merge them in. Returns true when something new arrived.
fn sync_pass(i: &mut Inner) -> bool {
    if !i.icloud {
        return false;
    }
    let Some(dir) = folder() else { return false };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        i.error = format!("Can’t open the iCloud folder: {e}");
        return false;
    }
    // ask macOS to download files that are still only in iCloud
    for p in placeholders(&dir) {
        let _ = std::process::Command::new("brctl").arg("download").arg(&p).status();
    }
    let r = merge_folder(&dir, &i.device, &i.state);
    i.devices = r.devices;
    i.seen = other_files(&dir, &i.device);
    let changed = r.changed_local;
    i.state = r.state;
    if changed {
        save_local(i);
    }
    if r.changed_own {
        match write_atomic(&own_file(&dir, &i.device), &serde_json::to_string(&i.state).unwrap_or_default()) {
            Ok(_) => i.error.clear(),
            Err(e) => i.error = format!("Can’t write to iCloud Drive: {e}"),
        }
    }
    i.last_sync = now_ms();
    changed
}

#[tauri::command]
fn load(shared: tauri::State<'_, Shared>) -> serde_json::Value {
    let mut i = shared.lock().unwrap();
    sync_pass(&mut i);
    serde_json::json!({
        "state": serde_json::to_string(&i.state).unwrap_or_default(),
        "device": i.device,
        "sync": info(&i),
    })
}

#[tauri::command]
fn save(shared: tauri::State<'_, Shared>, json: String) -> SyncInfo {
    let mut i = shared.lock().unwrap();
    if let Ok(st) = serde_json::from_str::<State>(&json) {
        i.state = st;
        save_local(&i);
        if i.icloud {
            if let Some(dir) = folder() {
                let _ = std::fs::create_dir_all(&dir);
                match write_atomic(&own_file(&dir, &i.device), &json) {
                    Ok(_) => {
                        i.error.clear();
                        i.last_sync = now_ms();
                    }
                    Err(e) => i.error = format!("Can’t write to iCloud Drive: {e}"),
                }
            }
        }
    }
    info(&i)
}

#[tauri::command]
fn set_icloud(app: tauri::AppHandle, shared: tauri::State<'_, Shared>, enabled: bool) -> SyncInfo {
    let mut i = shared.lock().unwrap();
    i.icloud = enabled;
    let _ = write_atomic(&prefs_path(&i), &serde_json::json!({ "icloud": enabled }).to_string());
    if enabled && sync_pass(&mut i) {
        let _ = app.emit("remote-state", serde_json::to_string(&i.state).unwrap_or_default());
    }
    info(&i)
}

#[tauri::command]
fn sync_now(app: tauri::AppHandle, shared: tauri::State<'_, Shared>) -> SyncInfo {
    let mut i = shared.lock().unwrap();
    if sync_pass(&mut i) {
        let _ = app.emit("remote-state", serde_json::to_string(&i.state).unwrap_or_default());
    }
    let inf = info(&i);
    let _ = app.emit("sync-status", &inf);
    inf
}

#[tauri::command]
fn open_folder() {
    if let Some(dir) = folder() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::process::Command::new("open").arg(dir).status();
    }
}

fn new_device_id() -> String {
    let t = now_ms() as u64;
    let host = std::process::Command::new("scutil").args(["--get", "ComputerName"]).output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default();
    let host: String = host.trim().chars().filter(|c| c.is_ascii_alphanumeric()).take(16).collect();
    format!("{}{:x}{:x}", if host.is_empty() { "mac".to_string() } else { host }, t, std::process::id())
}

fn main() {
    let shared: Shared = Arc::new(Mutex::new(Inner::default()));
    tauri::Builder::default()
        .manage(shared.clone())
        .setup(move |app| {
            let dir = app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from("."));
            let _ = std::fs::create_dir_all(&dir);
            {
                let mut i = shared.lock().unwrap();
                i.data_dir = dir.clone();
                let dev_path = dir.join("device.txt");
                i.device = match std::fs::read_to_string(&dev_path) {
                    Ok(d) if !d.trim().is_empty() => d.trim().to_string(),
                    _ => {
                        let d = new_device_id();
                        let _ = std::fs::write(&dev_path, &d);
                        d
                    }
                };
                i.icloud = std::fs::read_to_string(prefs_path(&i))
                    .ok()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                    .and_then(|v| v.get("icloud").and_then(|b| b.as_bool()))
                    .unwrap_or(true);
                i.state = read_state(&dir.join("state.json")).unwrap_or_default();
            }
            // Watch the iCloud folder: when another Mac changed its file, merge it in and tell the window.
            let handle = app.handle().clone();
            let shared2 = shared.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(8));
                let mut i = shared2.lock().unwrap();
                if !i.icloud {
                    continue;
                }
                let Some(dir) = folder() else { continue };
                let now_files = other_files(&dir, &i.device);
                let has_placeholders = !placeholders(&dir).is_empty();
                if now_files == i.seen && !has_placeholders {
                    continue;
                }
                if sync_pass(&mut i) {
                    let _ = handle.emit("remote-state", serde_json::to_string(&i.state).unwrap_or_default());
                }
                let _ = handle.emit("sync-status", info(&i));
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![load, save, set_icloud, sync_now, open_folder])
        .run(tauri::generate_context!())
        .expect("Typing Coach could not start");
}
