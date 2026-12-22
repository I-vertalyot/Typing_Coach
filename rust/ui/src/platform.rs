//! Where progress is kept. In the Mac app (Tauri) the Rust backend saves it and syncs it through
//! iCloud Drive; in a plain browser (tests, previews) it stays in local storage.

use crate::dom::{clear_timeout, document, set_timeout, window};
use serde::Deserialize;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

const LS_STATE: &str = "tt.rust.state";
const LS_DEV: &str = "tt.rust.dev";

/// What the Mac app reports about iCloud sync.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncInfo {
    /// The app runs as the Mac app (not in a browser).
    pub app: bool,
    /// Sync is switched on in Options.
    pub enabled: bool,
    /// iCloud Drive exists on this Mac.
    pub available: bool,
    pub folder: String,
    /// Other Macs that have written to the folder.
    pub devices: u32,
    /// Last time this Mac read or wrote the iCloud folder (ms).
    pub last_sync: f64,
    pub error: String,
}

thread_local! {
    static SYNC: RefCell<SyncInfo> = RefCell::new(SyncInfo::default());
    static SAVE_T: RefCell<i32> = const { RefCell::new(0) };
    static PENDING: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn sync_info() -> SyncInfo {
    SYNC.with(|s| s.borrow().clone())
}
fn set_sync(info: SyncInfo) {
    SYNC.with(|s| *s.borrow_mut() = info);
}

fn tauri() -> Option<JsValue> {
    let t = js_sys::Reflect::get(&window(), &"__TAURI__".into()).ok()?;
    if t.is_undefined() || t.is_null() {
        None
    } else {
        Some(t)
    }
}
pub fn is_app() -> bool {
    tauri().is_some()
}

async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue> {
    let t = tauri().ok_or_else(|| JsValue::from_str("not in the app"))?;
    let core = js_sys::Reflect::get(&t, &"core".into())?;
    let f: js_sys::Function = js_sys::Reflect::get(&core, &"invoke".into())?.dyn_into()?;
    let p: js_sys::Promise = f.call2(&core, &cmd.into(), &args)?.dyn_into()?;
    JsFuture::from(p).await
}

fn args(pairs: &[(&str, JsValue)]) -> JsValue {
    let o = js_sys::Object::new();
    for (k, v) in pairs {
        let _ = js_sys::Reflect::set(&o, &(*k).into(), v);
    }
    o.into()
}

// ───────────── App size (zoom) ─────────────
// Kept on this device only: each Mac has its own screen.

/// The sizes in Options; ⌘+ and ⌘− step through them.
pub const ZOOMS: [f64; 7] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.4, 1.6];

pub fn zoom() -> f64 {
    ls().and_then(|s| s.get_item("tt.zoom").ok().flatten()).and_then(|v| v.parse::<f64>().ok()).filter(|z| (0.5..=2.0).contains(z)).unwrap_or(1.0)
}

pub fn set_zoom(z: f64) {
    let z = z.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
    if let Some(s) = ls() {
        let _ = s.set_item("tt.zoom", &z.to_string());
    }
    apply_zoom();
}

/// Scale the whole app: text, buttons, keyboard, charts.
pub fn apply_zoom() {
    if let Some(root) = document().document_element().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
        let z = zoom();
        let v = if (z - 1.0).abs() < 1e-9 { String::new() } else { format!("{z}") };
        let _ = root.style().set_property("zoom", &v);
    }
}

/// One step bigger (+1) or smaller (−1).
pub fn zoom_step(dir: i32) -> f64 {
    let z = zoom();
    let i = ZOOMS.iter().position(|v| (v - z).abs() < 1e-9).map(|i| i as i32).unwrap_or_else(|| ZOOMS.iter().position(|v| *v > z).unwrap_or(ZOOMS.len()) as i32 - if dir > 0 { 1 } else { 0 });
    let n = (i + dir).clamp(0, ZOOMS.len() as i32 - 1) as usize;
    set_zoom(ZOOMS[n]);
    ZOOMS[n]
}

pub fn zoom_label(z: f64) -> String {
    format!("{}%", (z * 100.0).round())
}

fn ls() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

/// Load the saved progress: (state JSON or empty, device id).
pub async fn load() -> (String, String) {
    if is_app() {
        if let Ok(v) = invoke("load", JsValue::UNDEFINED).await {
            let o: serde_json::Value = serde_wasm(&v);
            if let Some(s) = o.get("sync") {
                if let Ok(info) = serde_json::from_value::<SyncInfo>(s.clone()) {
                    set_sync(info);
                }
            }
            let st = o.get("state").and_then(|s| s.as_str()).unwrap_or("").to_string();
            let dev = o.get("device").and_then(|s| s.as_str()).unwrap_or("mac").to_string();
            return (st, dev);
        }
    }
    let st = ls().and_then(|s| s.get_item(LS_STATE).ok().flatten()).unwrap_or_default();
    let dev = match ls().and_then(|s| s.get_item(LS_DEV).ok().flatten()) {
        Some(d) => d,
        None => {
            let d = format!("d{}", (js_sys::Math::random() * 1e12) as u64);
            if let Some(s) = ls() {
                let _ = s.set_item(LS_DEV, &d);
            }
            d
        }
    };
    (st, dev)
}

fn serde_wasm(v: &JsValue) -> serde_json::Value {
    js_sys::JSON::stringify(v).ok().and_then(|s| s.as_string()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(serde_json::Value::Null)
}

/// Save soon (several changes in a row are written once).
pub fn save(json: String) {
    if let Some(s) = ls() {
        let _ = s.set_item(LS_STATE, &json);
    }
    if !is_app() {
        return;
    }
    PENDING.with(|p| *p.borrow_mut() = Some(json));
    SAVE_T.with(|t| {
        clear_timeout(*t.borrow());
        *t.borrow_mut() = set_timeout(600, flush);
    });
}

fn flush() {
    let Some(json) = PENDING.with(|p| p.borrow_mut().take()) else { return };
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok(v) = invoke("save", args(&[("json", json.into())])).await {
            if let Ok(info) = serde_json::from_value::<SyncInfo>(serde_wasm(&v)) {
                set_sync(info);
                crate::app::sync_changed();
            }
        }
    });
}

/// Turn iCloud sync on or off (Mac app).
pub fn set_icloud(on: bool) {
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok(v) = invoke("set_icloud", args(&[("enabled", on.into())])).await {
            if let Ok(info) = serde_json::from_value::<SyncInfo>(serde_wasm(&v)) {
                set_sync(info);
            }
        }
        crate::app::sync_changed();
    });
}

/// Ask the Mac app to read the iCloud folder now.
pub fn sync_now() {
    wasm_bindgen_futures::spawn_local(async move {
        let _ = invoke("sync_now", JsValue::UNDEFINED).await;
    });
}

pub fn open_folder() {
    wasm_bindgen_futures::spawn_local(async move {
        let _ = invoke("open_folder", JsValue::UNDEFINED).await;
    });
}

/// The Mac app sends `remote-state` when another Mac changed the progress in iCloud Drive,
/// and `sync-status` when the sync status changes.
pub fn listen_remote() {
    let Some(t) = tauri() else { return };
    let Ok(event) = js_sys::Reflect::get(&t, &"event".into()) else { return };
    let Ok(listen) = js_sys::Reflect::get(&event, &"listen".into()).and_then(|f| f.dyn_into::<js_sys::Function>()) else { return };
    let on_state = Closure::<dyn FnMut(JsValue)>::new(|e: JsValue| {
        if let Ok(p) = js_sys::Reflect::get(&e, &"payload".into()) {
            if let Some(s) = p.as_string() {
                crate::app::remote_state(&s);
            }
        }
    });
    let _ = listen.call2(&event, &"remote-state".into(), on_state.as_ref());
    on_state.forget();
    let on_status = Closure::<dyn FnMut(JsValue)>::new(|e: JsValue| {
        if let Ok(p) = js_sys::Reflect::get(&e, &"payload".into()) {
            if let Ok(info) = serde_json::from_value::<SyncInfo>(serde_wasm(&p)) {
                set_sync(info);
                crate::app::sync_changed();
            }
        }
    });
    let _ = listen.call2(&event, &"sync-status".into(), on_status.as_ref());
    on_status.forget();
}

// ───────────── Updates (Mac app) ─────────────

/// What the Mac app found on GitHub.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateInfo {
    pub version: String,
    /// Commit this app was built from (empty for a build made by hand).
    pub current: String,
    pub built: String,
    pub latest: String,
    pub published: String,
    pub url: String,
    pub newer: bool,
    pub error: String,
}

thread_local! {
    static UPDATE: RefCell<Option<UpdateInfo>> = const { RefCell::new(None) };
    /// "", "checking", "installing", "manual:<why>" or "error:<message>"
    static UPD_STATUS: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn update_info() -> Option<UpdateInfo> {
    UPDATE.with(|u| u.borrow().clone())
}
pub fn update_status() -> String {
    UPD_STATUS.with(|s| s.borrow().clone())
}
fn set_update_status(s: &str) {
    UPD_STATUS.with(|x| *x.borrow_mut() = s.to_string());
    crate::app::update_changed();
}

/// Ask GitHub (through the Mac app) whether a newer build exists.
pub fn check_update() {
    if !is_app() || update_status() == "checking" || update_status() == "installing" {
        return;
    }
    set_update_status("checking");
    wasm_bindgen_futures::spawn_local(async move {
        let info = match invoke("check_update", JsValue::UNDEFINED).await {
            Ok(v) => serde_json::from_value::<UpdateInfo>(serde_wasm(&v)).unwrap_or_default(),
            Err(_) => UpdateInfo { error: "Can’t check for updates right now.".into(), ..Default::default() },
        };
        UPDATE.with(|u| *u.borrow_mut() = Some(info));
        set_update_status("");
    });
}

/// Save now, then download the update and restart into it.
pub fn install_update() {
    let Some(info) = update_info() else { return };
    if !info.newer || update_status() == "installing" {
        return;
    }
    set_update_status("installing");
    wasm_bindgen_futures::spawn_local(async move {
        if let Some(json) = PENDING.with(|p| p.borrow_mut().take()) {
            let _ = invoke("save", args(&[("json", json.into())])).await;
        }
        match invoke("install_update", args(&[("url", info.url.clone().into())])).await {
            Ok(v) => {
                let r = v.as_string().unwrap_or_default();
                // "restart": the app quits and the new version opens
                set_update_status(if r.starts_with("manual") { &r } else { "installing" });
            }
            Err(e) => set_update_status(&format!("error:{}", e.as_string().unwrap_or_else(|| "The update didn’t install.".into()))),
        }
    });
}
