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

// ───────────── Updates ─────────────
// Every build of the Mac app is published on GitHub as the release "mac-latest". The app knows the
// commit it was built from (GITHUB_SHA, set by GitHub Actions) and compares it with the release.

const RELEASE_API: &str = "https://api.github.com/repos/I-vertalyot/Typing_Coach/releases/tags/mac-latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/I-vertalyot/Typing_Coach/releases/download/";

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    version: String,
    /// Commit this app was built from; empty for a build made by hand.
    current: String,
    built: String,
    latest: String,
    published: String,
    url: String,
    newer: bool,
    error: String,
}

fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new(cmd).args(args).output().map_err(|e| format!("{cmd}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn check_update_blocking() -> UpdateInfo {
    let mut u = UpdateInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        current: option_env!("GITHUB_SHA").unwrap_or("").to_string(),
        built: option_env!("TT_BUILT").unwrap_or("").to_string(),
        ..Default::default()
    };
    let body = match run("curl", &["-fsSL", "--max-time", "20", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: TypingCoach", RELEASE_API]) {
        Ok(b) => b,
        Err(_) => {
            u.error = "Can’t reach GitHub. Check your internet connection and try again.".into();
            return u;
        }
    };
    let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
    u.latest = v["target_commitish"].as_str().unwrap_or("").to_string();
    u.published = v["published_at"].as_str().unwrap_or("").to_string();
    u.url = v["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["name"].as_str().is_some_and(|n| n.ends_with(".dmg"))))
        .and_then(|x| x["browser_download_url"].as_str())
        .unwrap_or("")
        .to_string();
    if u.latest.is_empty() || u.url.is_empty() {
        u.error = "No download found on GitHub right now. Try again later.".into();
        return u;
    }
    u.newer = !u.current.is_empty() && u.current != u.latest;
    u
}

#[tauri::command]
async fn check_update() -> UpdateInfo {
    tauri::async_runtime::spawn_blocking(check_update_blocking).await.unwrap_or_default()
}

/// The running app's bundle, e.g. /Applications/Typing Coach.app
fn app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let b = exe.parent()?.parent()?.parent()?.to_path_buf();
    (b.extension().is_some_and(|e| e == "app")).then_some(b)
}

/// Download the update, put it in place of this app, and start it. Returns "restart" when the new
/// version is in place, or "manual" when the download was opened in Finder for the user to install.
fn install_update_blocking(url: &str) -> Result<String, String> {
    if !url.starts_with(DOWNLOAD_PREFIX) {
        return Err("This download is not from Typing Coach’s GitHub page.".into());
    }
    let tmp = std::env::temp_dir().join(format!("typing-coach-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let dmg = tmp.join("Typing-Coach.dmg");
    run("curl", &["-fL", "--retry", "2", "--max-time", "600", "-o", &dmg.to_string_lossy(), url]).map_err(|_| "The download didn’t finish. Check your internet connection and try again.".to_string())?;
    let manual = |why: &str| -> Result<String, String> {
        // keep a copy in Downloads and open it in Finder
        let home = std::env::var("HOME").unwrap_or_default();
        let keep = PathBuf::from(home).join("Downloads/Typing-Coach.dmg");
        let target = if std::fs::copy(&dmg, &keep).is_ok() { keep } else { dmg.clone() };
        let _ = run("open", &[&target.to_string_lossy()]);
        Ok(format!("manual:{why}"))
    };
    let Some(bundle) = app_bundle() else { return manual("not-bundle") };
    let parent = bundle.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let bs = bundle.to_string_lossy().to_string();
    if bs.contains("/AppTranslocation/") || bs.starts_with("/Volumes/") {
        return manual("not-installed");
    }
    // can we write next to the app?
    let probe = parent.join(".typing-coach-write-test");
    if std::fs::write(&probe, b"").is_err() {
        return manual("no-permission");
    }
    let _ = std::fs::remove_file(&probe);
    let mnt = tmp.join("mnt");
    run("hdiutil", &["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint", &mnt.to_string_lossy(), &dmg.to_string_lossy()]).map_err(|e| format!("Can’t open the download: {e}"))?;
    let detach = || {
        let _ = run("hdiutil", &["detach", "-force", &mnt.to_string_lossy()]);
    };
    let new_app = std::fs::read_dir(&mnt).ok().and_then(|d| d.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "app")));
    let Some(new_app) = new_app else {
        detach();
        return Err("The download has no app in it.".into());
    };
    let staged = parent.join(".Typing Coach.app.new");
    let old = parent.join(".Typing Coach.app.old");
    let _ = std::fs::remove_dir_all(&staged);
    let _ = std::fs::remove_dir_all(&old);
    let copied = run("ditto", &[&new_app.to_string_lossy(), &staged.to_string_lossy()]);
    detach();
    copied.map_err(|e| format!("Can’t copy the new version: {e}"))?;
    std::fs::rename(&bundle, &old).map_err(|e| format!("Can’t replace the app: {e}"))?;
    if let Err(e) = std::fs::rename(&staged, &bundle) {
        let _ = std::fs::rename(&old, &bundle);
        return Err(format!("Can’t replace the app: {e}"));
    }
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::remove_dir_all(&tmp);
    Ok("restart".into())
}

#[tauri::command]
async fn install_update(app: tauri::AppHandle, url: String) -> Result<String, String> {
    let r = tauri::async_runtime::spawn_blocking(move || install_update_blocking(&url)).await.map_err(|e| e.to_string())??;
    if r == "restart" {
        if let Some(bundle) = app_bundle() {
            // start the new version a moment after this one has quit
            let _ = std::process::Command::new("sh").arg("-c").arg("sleep 1; open \"$0\"").arg(&bundle).spawn();
            app.exit(0);
        }
    }
    Ok(r)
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
        .invoke_handler(tauri::generate_handler![load, save, set_icloud, sync_now, open_folder, check_update, install_update])
        .run(tauri::generate_context!())
        .expect("Typing Coach could not start");
}
