//! Your own background images. They are kept on this device only (IndexedDB), next to the choice and
//! how strong the image is (localStorage), so they never make the synced progress file big.

use crate::dom::*;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, File, HtmlCanvasElement, HtmlElement, HtmlImageElement, HtmlInputElement, IdbDatabase, IdbOpenDbRequest, IdbRequest, IdbTransactionMode};

const DB: &str = "typing-coach";
const STORE: &str = "backgrounds";
pub const MAX_IMAGES: usize = 12;
/// Longest side in pixels: sharp on a big screen, and still a small file.
const MAX_SIDE: f64 = 2560.0;
/// How much of the page color lies over the image, in percent.
const STRENGTHS: [(&str, &str, u32); 3] = [("soft", "Soft", 82), ("medium", "Medium", 65), ("strong", "Strong", 42)];

thread_local! {
    /// (id, picture as a data: address), oldest first.
    static IMAGES: RefCell<Vec<(String, String)>> = const { RefCell::new(vec![]) };
}

fn ls_get(k: &str) -> String {
    window().local_storage().ok().flatten().and_then(|s| s.get_item(k).ok().flatten()).unwrap_or_default()
}
fn ls_set(k: &str, v: &str) {
    if let Ok(Some(s)) = window().local_storage() {
        let _ = s.set_item(k, v);
    }
}
fn chosen() -> String {
    ls_get("tt.bg")
}
fn strength() -> String {
    let v = ls_get("tt.bgStrength");
    if STRENGTHS.iter().any(|s| s.0 == v) { v } else { "medium".into() }
}

/// Listen once for an event of a database request, an image, …
fn once(target: &web_sys::EventTarget, ev: &str, f: impl FnOnce() + 'static) {
    let _ = target.add_event_listener_with_callback(ev, Closure::once_into_js(f).unchecked_ref());
}

fn with_db(f: impl FnOnce(Option<IdbDatabase>) + 'static) {
    let req: IdbOpenDbRequest = match window().indexed_db() {
        Ok(Some(idb)) => match idb.open_with_u32(DB, 1) {
            Ok(r) => r,
            Err(_) => return f(None),
        },
        _ => return f(None),
    };
    {
        let r = req.clone();
        once(&req, "upgradeneeded", move || {
            if let Some(db) = r.result().ok().and_then(|v| v.dyn_into::<IdbDatabase>().ok()) {
                let _ = db.create_object_store(STORE);
            }
        });
    }
    let f = std::rc::Rc::new(RefCell::new(Some(f)));
    let (f2, r) = (f.clone(), req.clone());
    once(&req, "success", move || {
        if let Some(f) = f.borrow_mut().take() {
            f(r.result().ok().and_then(|v| v.dyn_into::<IdbDatabase>().ok()));
        }
    });
    once(&req, "error", move || {
        if let Some(f) = f2.borrow_mut().take() {
            f(None);
        }
    });
}

/// Show the chosen image (or the dots) behind the page.
pub fn apply() {
    let Some(root) = document().document_element() else { return };
    let url = IMAGES.with(|v| v.borrow().iter().find(|i| i.0 == chosen()).map(|i| i.1.clone()));
    toggle_class(&root, "has-bg", url.is_some());
    let layer = match by_id("page-bg") {
        Some(l) => l,
        None => {
            let l = h("div").id("page-bg").attr("aria-hidden", "true");
            if let Some(b) = document().body() {
                let _ = b.append_child(&l.0);
            }
            l.0
        }
    };
    if let Some(r) = root.dyn_ref::<HtmlElement>() {
        let _ = r.style().set_property("--bg-sample", &url.as_ref().map(|u| format!("url(\"{u}\")")).unwrap_or_else(|| "none".into()));
    }
    if let Some(l) = layer.dyn_ref::<HtmlElement>() {
        let _ = l.style().set_property("background-image", &url.map(|u| format!("url(\"{u}\")")).unwrap_or_default());
        let cover = STRENGTHS.iter().find(|s| s.0 == strength()).map(|s| s.2).unwrap_or(65);
        let _ = l.style().set_property("--cover", &format!("{cover}%"));
    }
}

/// Read the saved images when the app opens.
pub fn load() {
    with_db(|db| {
        let Some(db) = db else { return };
        let Ok(store) = db.transaction_with_str(STORE).and_then(|t| t.object_store(STORE)) else { return };
        let (Ok(keys), Ok(vals)) = (store.get_all_keys(), store.get_all()) else { return };
        let v2: IdbRequest = vals.clone();
        // both requests are in one transaction: the second one ends last
        once(&vals, "success", move || {
            let list = |r: &IdbRequest| r.result().map(|v| js_sys::Array::from(&v).iter().map(|x| x.as_string().unwrap_or_default()).collect::<Vec<_>>()).unwrap_or_default();
            IMAGES.with(|i| *i.borrow_mut() = list(&keys).into_iter().zip(list(&v2)).filter(|x| !x.1.is_empty()).collect());
            apply();
        });
    });
}

fn choose(id: &str) {
    ls_set("tt.bg", id);
    apply();
    refresh_panel();
}

fn cant_read(name: &str) {
    toast(&format!("Can’t open “{name}”. Use a photo or picture: JPG, PNG or WebP."));
}

/// Make the picture a sensible size, keep it, and show it.
fn add(file: File) {
    if IMAGES.with(|i| i.borrow().len()) >= MAX_IMAGES {
        toast(&format!("You have {MAX_IMAGES} images. Remove one first."));
        return;
    }
    let name = file.name();
    let (Ok(url), Ok(img)) = (web_sys::Url::create_object_url_with_blob(&file), HtmlImageElement::new()) else { return cant_read(&name) };
    {
        let (url, name) = (url.clone(), name.clone());
        once(&img, "error", move || {
            let _ = web_sys::Url::revoke_object_url(&url);
            cant_read(&name);
        });
    }
    {
        let (img2, url2) = (img.clone(), url.clone());
        once(&img, "load", move || {
            let data = shrink(&img2);
            let _ = web_sys::Url::revoke_object_url(&url2);
            match data {
                Some(d) => keep(d),
                None => cant_read(&name),
            }
        });
    }
    img.set_src(&url);
}

fn shrink(img: &HtmlImageElement) -> Option<String> {
    let (w, h) = (img.natural_width() as f64, img.natural_height() as f64);
    if w < 1.0 || h < 1.0 {
        return None;
    }
    let k = (MAX_SIDE / w.max(h)).min(1.0);
    let (w, h) = ((w * k).round().max(1.0), (h * k).round().max(1.0));
    let c: HtmlCanvasElement = document().create_element("canvas").ok()?.dyn_into().ok()?;
    c.set_width(w as u32);
    c.set_height(h as u32);
    let g: CanvasRenderingContext2d = c.get_context("2d").ok()??.dyn_into().ok()?;
    g.draw_image_with_html_image_element_and_dw_and_dh(img, 0.0, 0.0, w, h).ok()?;
    c.to_data_url_with_type_and_encoder_options("image/jpeg", &JsValue::from_f64(0.86)).ok().filter(|d| d.starts_with("data:image/"))
}

fn keep(data: String) {
    // ids sort by time, so the images stay in the order you added them
    let id = format!("b{:013}-{:04}", now() as u64, (js_sys::Math::random() * 1e4) as u64);
    IMAGES.with(|i| i.borrow_mut().push((id.clone(), data.clone())));
    choose(&id);
    with_db(move |db| {
        let fail = || toast("The image is shown, but it can’t be saved here. It will be gone next time.");
        let Some(db) = db else { return fail() };
        let Ok(t) = db.transaction_with_str_and_mode(STORE, IdbTransactionMode::Readwrite) else { return fail() };
        match t.object_store(STORE).and_then(|s| s.put_with_key(&data.into(), &id.into())) {
            Ok(_) => once(&t, "abort", fail),
            Err(_) => fail(),
        }
    });
}

fn remove(id: String) {
    IMAGES.with(|i| i.borrow_mut().retain(|x| x.0 != id));
    let key = id.clone();
    with_db(move |db| {
        if let Some(s) = db.and_then(|d| d.transaction_with_str_and_mode(STORE, IdbTransactionMode::Readwrite).ok()).and_then(|t| t.object_store(STORE).ok()) {
            let _ = s.delete(&key.into());
        }
    });
    if chosen() == id { choose("") } else { refresh_panel() }
}

/// The "Background" group in Options.
pub fn refresh_panel() {
    let Some(p) = by_id("bg-panel") else { return };
    while let Some(c) = p.last_element_child().filter(|c| c.tag_name() != "LEGEND") {
        c.remove();
    }
    let cur = chosen();
    let images = IMAGES.with(|i| i.borrow().clone());
    let on = images.iter().any(|i| i.0 == cur);
    let tile = |label: &str, active: bool| h("button").attr("type", "button").cls(if active { "bg-tile on" } else { "bg-tile" }).attr("aria-pressed", if active { "true" } else { "false" }).attr("aria-label", label).attr("title", label);
    let mut row = h("div").cls("bg-tiles").child(tile("Dots (standard)", !on).id("bg-dots").child(h("span").cls("bg-dots")).click(|| choose("")));
    for (n, (id, url)) in images.iter().enumerate() {
        let (a, b) = (id.clone(), id.clone());
        row = row.child(
            h("div")
                .cls("bg-item")
                .child(tile(&format!("Image {}", n + 1), *id == cur).style("background-image", &format!("url(\"{url}\")")).click(move || choose(&a)))
                .child(h("button").attr("type", "button").cls("bg-x").attr("aria-label", &format!("Remove image {}", n + 1)).attr("title", "Remove").child(icon("close")).click(move || remove(b.clone()))),
        );
    }
    let input = h("input").attr("type", "file").attr("accept", "image/*").attr("multiple", "").id("bg-file").hidden(true).on("change", |e| {
        let Some(i) = e.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) else { return };
        if let Some(files) = i.files() {
            for n in 0..files.length() {
                if let Some(f) = files.get(n) {
                    add(f);
                }
            }
        }
        i.set_value("");
    });
    let el = input.0.clone();
    let _ = p.append_child(&h("p").cls("small muted").txt("Add your own images and choose one. They stay on this device.").0);
    let _ = p.append_child(&row.0);
    let _ = p.append_child(
        &h("div").cls("cta-row").child(h("button").cls("btn ghost").attr("type", "button").id("bg-add").child(icon("plus")).txt("Add image").click(move || {
            if let Some(i) = el.dyn_ref::<HtmlElement>() {
                i.click();
            }
        })).child(input).0,
    );
    if on {
        let s = strength();
        let _ = p.append_child(&h("p").cls("opt-q").txt("Image strength").0);
        let _ = p.append_child(&h("div").cls("row-inline").kids(STRENGTHS.iter().map(|(v, l, _)| crate::options::radio("bgstrength", v, l, &s, |x| {
            ls_set("tt.bgStrength", &x);
            apply();
        }))).0);
    }
}
