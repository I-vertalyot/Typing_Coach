//! Small helpers to build the page from Rust: elements, icons, keycaps, stars, toast and dialog.

use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, Event, HtmlElement, HtmlInputElement, HtmlTextAreaElement, KeyboardEvent, Window};

pub fn window() -> Window {
    web_sys::window().expect("window")
}
pub fn document() -> Document {
    window().document().expect("document")
}
pub fn by_id(id: &str) -> Option<Element> {
    document().get_element_by_id(id)
}
pub fn now() -> f64 {
    js_sys::Date::now()
}
pub fn perf_now() -> f64 {
    window().performance().map(|p| p.now()).unwrap_or_else(now)
}

/// A training day runs from 6:00:00 to 5:59:59 the next morning, local time.
pub const DAY_START_HOUR: u32 = 6;

/// The calendar date a training day belongs to: at 1:30 at night it is still yesterday.
fn training_date(ms: f64) -> js_sys::Date {
    let d = js_sys::Date::new(&JsValue::from_f64(ms));
    if d.get_hours() < DAY_START_HOUR {
        // the date first, at noon, so that a clock change at night cannot move it
        d.set_hours(12);
        d.set_date(d.get_date() - 1);
    }
    d
}

/// Training day key "YYYY-MM-DD" of a time in ms.
pub fn day_key(ms: f64) -> String {
    let d = training_date(ms);
    format!("{:04}-{:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date())
}

/// When the training day of `ms` began (6:00 local time).
pub fn start_of_day(ms: f64) -> f64 {
    let d = training_date(ms);
    d.set_hours(DAY_START_HOUR);
    d.set_minutes(0);
    d.set_seconds(0);
    d.set_milliseconds(0);
    d.get_time()
}

pub fn set_timeout(ms: i32, f: impl FnOnce() + 'static) -> i32 {
    let cb = Closure::once_into_js(f);
    window().set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms).unwrap_or(0)
}
pub fn clear_timeout(id: i32) {
    window().clear_timeout_with_handle(id);
}
pub fn set_interval(ms: i32, f: impl FnMut() + 'static) -> i32 {
    let cb = Closure::<dyn FnMut()>::new(f);
    let id = window().set_interval_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), ms).unwrap_or(0);
    cb.forget();
    id
}
pub fn clear_interval(id: i32) {
    window().clear_interval_with_handle(id);
}
pub fn raf(f: impl FnOnce() + 'static) {
    let cb = Closure::once_into_js(f);
    let _ = window().request_animation_frame(cb.unchecked_ref());
}

/// An element being built.
#[derive(Clone)]
pub struct El(pub Element);

pub fn h(tag: &str) -> El {
    El(document().create_element(tag).expect("element"))
}
pub fn svg(tag: &str) -> El {
    El(document().create_element_ns(Some("http://www.w3.org/2000/svg"), tag).expect("svg"))
}

impl El {
    pub fn cls(self, c: &str) -> Self {
        if !c.is_empty() {
            let _ = self.0.set_attribute("class", c);
        }
        self
    }
    pub fn attr(self, k: &str, v: &str) -> Self {
        let _ = self.0.set_attribute(k, v);
        self
    }
    pub fn attr_if(self, cond: bool, k: &str, v: &str) -> Self {
        if cond {
            let _ = self.0.set_attribute(k, v);
        }
        self
    }
    pub fn id(self, v: &str) -> Self {
        self.attr("id", v)
    }
    pub fn hidden(self, on: bool) -> Self {
        self.attr_if(on, "hidden", "")
    }
    pub fn txt(self, t: &str) -> Self {
        let _ = self.0.append_with_str_1(t);
        self
    }
    pub fn child(self, c: El) -> Self {
        let _ = self.0.append_child(&c.0);
        self
    }
    pub fn opt(self, c: Option<El>) -> Self {
        if let Some(c) = c {
            let _ = self.0.append_child(&c.0);
        }
        self
    }
    pub fn kids(self, it: impl IntoIterator<Item = El>) -> Self {
        for c in it {
            let _ = self.0.append_child(&c.0);
        }
        self
    }
    pub fn style(self, k: &str, v: &str) -> Self {
        if let Some(e) = self.0.dyn_ref::<HtmlElement>() {
            let _ = e.style().set_property(k, v);
        }
        self
    }
    pub fn on(self, ev: &str, f: impl FnMut(Event) + 'static) -> Self {
        let cb = Closure::<dyn FnMut(Event)>::new(f);
        let _ = self.0.add_event_listener_with_callback(ev, cb.as_ref().unchecked_ref());
        cb.forget();
        self
    }
    pub fn click(self, mut f: impl FnMut() + 'static) -> Self {
        self.on("click", move |_| f())
    }
    pub fn html(self, s: &str) -> Self {
        self.0.set_inner_html(s);
        self
    }
    pub fn value(self, v: &str) -> Self {
        if let Some(i) = self.0.dyn_ref::<HtmlInputElement>() {
            i.set_value(v);
        } else if let Some(t) = self.0.dyn_ref::<HtmlTextAreaElement>() {
            t.set_value(v);
        } else {
            let _ = self.0.set_attribute("value", v);
        }
        self
    }
    pub fn checked(self, on: bool) -> Self {
        if let Some(i) = self.0.dyn_ref::<HtmlInputElement>() {
            i.set_checked(on);
        }
        self
    }
    pub fn disabled(self, on: bool) -> Self {
        self.attr_if(on, "disabled", "")
    }
}

pub fn set_text(e: &Element, t: &str) {
    if e.text_content().as_deref() != Some(t) {
        e.set_text_content(Some(t));
    }
}
pub fn clear(e: &Element) {
    e.set_text_content(None);
}
pub fn toggle_class(e: &Element, c: &str, on: bool) {
    let _ = e.class_list().toggle_with_force(c, on);
}
pub fn add_class(e: &Element, c: &str) {
    let _ = e.class_list().add_1(c);
}
pub fn remove_class(e: &Element, c: &str) {
    let _ = e.class_list().remove_1(c);
}
pub fn set_hidden(e: &Element, on: bool) {
    if on {
        let _ = e.set_attribute("hidden", "");
    } else {
        let _ = e.remove_attribute("hidden");
    }
}
pub fn is_hidden(e: &Element) -> bool {
    e.has_attribute("hidden")
}
pub fn input_value(e: &Element) -> String {
    if let Some(i) = e.dyn_ref::<HtmlInputElement>() {
        i.value()
    } else if let Some(t) = e.dyn_ref::<HtmlTextAreaElement>() {
        t.value()
    } else if let Some(s) = e.dyn_ref::<web_sys::HtmlSelectElement>() {
        s.value()
    } else {
        String::new()
    }
}
pub fn focus(e: &Element) {
    if let Some(h) = e.dyn_ref::<HtmlElement>() {
        let _ = h.focus();
    }
}
pub fn scroll_top() {
    window().scroll_to_with_x_and_y(0.0, 0.0);
}
pub fn scroll_into_view_center(e: &Element) {
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Center);
    e.scroll_into_view_with_scroll_into_view_options(&o);
}

// ── Icons (stroke icons, 20px) ──
pub fn icon(name: &str) -> El {
    let path = match name {
        "back" => r#"<path d="M12.5 4.5 7 10l5.5 5.5"/>"#,
        "play" => r#"<path d="M7 4.8v10.4L15.5 10z" fill="currentColor" stroke="none"/>"#,
        "speaker" => r#"<path d="M4 8h3l4-3.2v10.4L7 12H4z"/><path d="M14 7.5a3.5 3.5 0 0 1 0 5M16.2 5.4a6.5 6.5 0 0 1 0 9.2"/>"#,
        "check" => r#"<path d="m4.5 10.5 3.5 3.5 7.5-8"/>"#,
        "hourglass" => r#"<path d="M6 3h8M6 17h8"/><path d="M7 3c0 4 6 4 6 7s-6 3-6 7"/><path d="M13 3c0 4-6 4-6 7s6 3 6 7"/>"#,
        "metro" => r#"<path d="M7.5 3.5h5l3 13h-11z"/><path d="M10 13 14 5.5"/>"#,
        "retry" => r#"<path d="M4.5 10a5.5 5.5 0 1 0 1.7-4"/><path d="M4.5 3.5v3h3"/>"#,
        "clock" => r#"<circle cx="10" cy="11" r="6.5"/><path d="M10 7.5V11l2.5 1.5"/><path d="M8 2.5h4"/>"#,
        "plus" => r#"<path d="M10 4.5v11M4.5 10h11"/>"#,
        "edit" => r#"<path d="M4 16h3l8.5-8.5-3-3L4 13z"/>"#,
        "gear" => r#"<circle cx="10" cy="10" r="2.6"/><path d="M10 2.5v2.2M10 15.3v2.2M2.5 10h2.2M15.3 10h2.2M4.7 4.7l1.6 1.6M13.7 13.7l1.6 1.6M4.7 15.3l1.6-1.6M13.7 6.3l1.6-1.6"/><circle cx="10" cy="10" r="5.4"/>"#,
        "close" => r#"<path d="M5 5l10 10M15 5 5 15"/>"#,
        "undo" => r#"<path d="M7.5 5.5 4 9l3.5 3.5"/><path d="M4.5 9h7a4 4 0 0 1 0 8H9"/>"#,
        "trash" => r#"<path d="M5 6h10M8 6V4.5h4V6M6.5 6l.7 9.5h5.6l.7-9.5"/>"#,
        "copy" => r#"<rect x="7" y="7" width="9" height="9" rx="1.5"/><path d="M13 7V5.5A1.5 1.5 0 0 0 11.5 4h-6A1.5 1.5 0 0 0 4 5.5v6A1.5 1.5 0 0 0 5.5 13H7"/>"#,
        "arrow" => r#"<path d="M4.5 10h11M11 5.5 15.5 10 11 14.5"/>"#,
        "cloud" => r#"<path d="M6 15.5h8.5a3.5 3.5 0 0 0 .4-7A5 5 0 0 0 5.2 9.6 3 3 0 0 0 6 15.5z"/>"#,
        "download" => r#"<path d="M10 3.5v9M6.5 9 10 12.5 13.5 9M4 15.5h12"/>"#,
        "keyboard" => r#"<rect x="2.5" y="5.5" width="15" height="9" rx="1.5"/><path d="M5.5 8.5h1M8.5 8.5h1M11.5 8.5h1M14 8.5h.5M6.5 11.5h7"/>"#,
        _ => "",
    };
    h("span").cls("ico").attr("aria-hidden", "true").html(&format!(
        r#"<svg viewBox="0 0 20 20" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{path}</svg>"#
    ))
}

pub fn star_row(n: u8, max: u8) -> El {
    let mut w = h("span").cls("stars").attr("role", "img").attr("aria-label", &format!("{n} of {max} stars"));
    for i in 0..max {
        w = w.child(h("span").cls(if i < n { "star on" } else { "star" }).html(
            r#"<svg viewBox="0 0 20 20" width="16" height="16"><path d="M10 2.6l2.2 4.6 5 .7-3.6 3.5.9 5-4.5-2.4-4.5 2.4.9-5L2.8 7.9l5-.7z" stroke-linejoin="round"/></svg>"#,
        ));
    }
    w
}

pub fn keycap(label: &str, extra: &str) -> El {
    h("span").cls(&if extra.is_empty() { "kc".to_string() } else { format!("kc {extra}") }).txt(label)
}

// ── Toast ──
thread_local! { static TOAST_T: RefCell<i32> = const { RefCell::new(0) }; }
pub fn toast(msg: &str) {
    let Some(el) = by_id("toast") else { return };
    el.set_text_content(Some(msg));
    add_class(&el, "show");
    TOAST_T.with(|t| {
        clear_timeout(*t.borrow());
        let el2 = el.clone();
        *t.borrow_mut() = set_timeout(3200, move || remove_class(&el2, "show"));
    });
}

// ── Dialog (in-page) ──
pub struct DialogOpts {
    pub title: String,
    pub body: Option<El>,
    pub text: Option<String>,
    pub ok: String,
    pub cancel: String,
    pub danger: bool,
}
impl DialogOpts {
    pub fn new(title: &str, text: &str, ok: &str) -> Self {
        DialogOpts { title: title.into(), body: None, text: Some(text.into()), ok: ok.into(), cancel: "Cancel".into(), danger: false }
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn body(mut self, b: El) -> Self {
        self.body = Some(b);
        self.text = None;
        self
    }
}

thread_local! { static DLG_KEY: RefCell<Option<Closure<dyn FnMut(KeyboardEvent)>>> = const { RefCell::new(None) }; }

/// Show a dialog; `on_ok` runs when the person confirms.
pub fn dialog(o: DialogOpts, on_ok: impl FnOnce() + 'static) {
    let Some(root) = by_id("dialog-root") else { return };
    let prev = document().active_element();
    let on_ok: Rc<RefCell<Option<Box<dyn FnOnce()>>>> = Rc::new(RefCell::new(Some(Box::new(on_ok))));
    let close = {
        let root = root.clone();
        Rc::new(move |ok: bool, cb: Rc<RefCell<Option<Box<dyn FnOnce()>>>>| {
            clear(&root);
            set_hidden(&root, true);
            DLG_KEY.with(|k| {
                if let Some(c) = k.borrow_mut().take() {
                    let _ = document().remove_event_listener_with_callback_and_bool(
                        "keydown",
                        c.as_ref().unchecked_ref(),
                        true,
                    );
                }
            });
            if let Some(p) = &prev {
                focus(p);
            }
            if ok {
                if let Some(f) = cb.borrow_mut().take() {
                    f();
                }
            }
        })
    };
    let ok_btn = {
        let (close, cb) = (close.clone(), on_ok.clone());
        h("button").cls(if o.danger { "btn danger" } else { "btn primary" }).attr("type", "button").txt(&o.ok).click(move || close(true, cb.clone()))
    };
    let cancel = {
        let (close, cb) = (close.clone(), on_ok.clone());
        h("button").cls("btn ghost").attr("type", "button").txt(&o.cancel).click(move || close(false, cb.clone()))
    };
    let mut bx = h("div").cls("dialog").attr("role", "dialog").attr("aria-modal", "true").attr("aria-labelledby", "dlg-title").child(h("h2").id("dlg-title").cls("dlg-title").txt(&o.title));
    if let Some(b) = o.body {
        bx = bx.child(b);
    } else if let Some(t) = &o.text {
        bx = bx.child(h("p").cls("muted").txt(t));
    }
    let bx = bx.child(h("div").cls("dlg-actions").child(cancel).child(ok_btn.clone()));
    clear(&root);
    set_hidden(&root, false);
    let scrim = {
        let (close, cb) = (close.clone(), on_ok.clone());
        h("div").cls("scrim").click(move || close(false, cb.clone()))
    };
    let _ = root.append_child(&scrim.0);
    let _ = root.append_child(&bx.0);
    let key = {
        let (close, cb) = (close.clone(), on_ok.clone());
        Closure::<dyn FnMut(KeyboardEvent)>::new(move |e: KeyboardEvent| {
            if e.key() == "Escape" {
                e.prevent_default();
                e.stop_propagation();
                close(false, cb.clone());
            }
        })
    };
    let _ = document().add_event_listener_with_callback_and_bool("keydown", key.as_ref().unchecked_ref(), true);
    DLG_KEY.with(|k| *k.borrow_mut() = Some(key));
    let bx2 = bx.0.clone();
    let okb = ok_btn.0.clone();
    set_timeout(0, move || match bx2.query_selector("textarea, input").ok().flatten() {
        Some(i) => focus(&i),
        None => focus(&okb),
    });
}

pub fn dialog_open() -> bool {
    by_id("dialog-root").map(|d| !is_hidden(&d)).unwrap_or(false)
}

pub fn closest(target: Option<web_sys::EventTarget>, sel: &str) -> Option<Element> {
    target.and_then(|t| t.dyn_into::<Element>().ok()).and_then(|e| e.closest(sel).ok().flatten())
}

/// Label of a key for a keycap ("Space" for the space bar).
pub fn key_label(c: char) -> String {
    if c == ' ' { "Space".into() } else { c.to_string() }
}
