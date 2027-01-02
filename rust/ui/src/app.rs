//! App state, saving, the shell (top bar), the router and global keys.

use crate::dom::*;
use crate::platform;
use crate::typing;
use crate::widgets::{menu_button_step, Step};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use typing_core::content::Lesson;
use typing_core::course::resolve_course;
use typing_core::layout::{script_of, Layout, Script};
use typing_core::progress::Ctx;
use typing_core::state::{merge, State};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Event, KeyboardEvent};

#[derive(Clone, Default)]
pub struct Editing {
    pub id: Option<String>,
    pub title: String,
    pub group: String,
    pub note: String,
    pub body: String,
}

pub struct App {
    pub state: State,
    pub dev: String,
    pub layout: Layout,
    pub course: Vec<Lesson>,
    pub view: String,
    pub key_handler: Option<Rc<dyn Fn(&KeyboardEvent)>>,
    pub lib_editing: Option<Editing>,
    pub text_editing: Option<Editing>,
    pub ww_show_all: bool,
    pub needs_render: bool,
    pub obs: BTreeMap<String, String>,
    pub newly_learned: Vec<String>,
    pub loaded: bool,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

/// Use the app state. Never call `render()` (or anything that uses the app again) inside.
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> R {
    APP.with(|a| f(a.borrow_mut().as_mut().expect("app")))
}

/// Run core logic with the state and its context (course, layout, time, device).
pub fn with_cx<R>(f: impl FnOnce(&mut State, &Ctx) -> R) -> R {
    with(|a| {
        let App { state, course, layout, dev, .. } = a;
        let cx = Ctx { course, layout, now: now(), day: &day_key, dev };
        f(state, &cx)
    })
}

pub fn rnd() -> f64 {
    js_sys::Math::random()
}

pub fn save_state() {
    let json = with(|a| serde_json::to_string(&a.state).unwrap_or_default());
    platform::save(json);
}

pub fn set_setting(f: impl FnOnce(&mut typing_core::state::Settings)) {
    with(|a| {
        f(&mut a.state.settings);
        a.state.settings_at = now();
    });
    apply_settings();
    save_state();
}

/// Progress from another Mac (through iCloud) arrived: merge it in.
pub fn remote_state(json: &str) {
    let Ok(remote) = serde_json::from_str::<State>(json) else { return };
    let (vs_local, vs_remote) = with(|a| {
        let m = merge(&a.state, &remote, &a.dev);
        a.state = m.state;
        typing_core::progress::drop_old_lessons(&mut a.state);
        (m.changed_vs_local, m.changed_vs_remote)
    });
    if vs_remote {
        save_state();
    }
    if vs_local {
        apply_settings();
        data_changed();
    }
}

pub fn sync_changed() {
    render_sync_chip();
    if crate::options::options_open() {
        crate::options::refresh_sync_panel();
    }
}

fn data_changed() {
    if typing::active() {
        with(|a| a.needs_render = true);
        return;
    }
    if let Some(el) = document().active_element() {
        if matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT") {
            with(|a| a.needs_render = true);
            return;
        }
    }
    render();
}

// ───────────── Layout and settings ─────────────

fn guess_layout() -> String {
    let lang = window().navigator().language().unwrap_or_default().to_lowercase();
    if lang.starts_with("cs") {
        "cz".into()
    } else if lang.starts_with("de") {
        "de".into()
    } else if lang == "en-gb" || lang == "en-ie" {
        "uk".into()
    } else {
        "us".into()
    }
}

pub fn apply_layout() {
    with(|a| {
        let id = if a.state.settings.layout.is_empty() { guess_layout() } else { a.state.settings.layout.clone() };
        if a.layout.id != id || a.course.is_empty() {
            a.layout = Layout::build(&id);
            let latin = &a.state.settings.latin_layout;
            if a.layout.script() == Script::Ukrainian && !latin.is_empty() {
                a.layout.latin = latin.clone();
            }
            a.course = resolve_course(&a.layout);
        }
    });
}

pub fn set_layout(id: &str) {
    let id = id.to_string();
    let before = with(|a| a.layout.id.clone());
    set_setting(move |s| {
        // remember the Latin layout: English texts keep using it
        if script_of(&id) == Script::Ukrainian && script_of(&before) == Script::Latin {
            s.latin_layout = before;
        }
        s.layout = id;
    });
}

pub fn apply_settings() {
    apply_layout();
    platform::apply_zoom();
    let (size, theme) = with(|a| (a.state.settings.size.clone(), a.state.settings.theme.clone()));
    if let Some(root) = document().document_element() {
        let _ = root.set_attribute("data-size", if size.is_empty() { "m" } else { &size });
        toggle_class(&root, "force-light", theme == "light");
        toggle_class(&root, "force-dark", theme == "dark");
    }
    crate::cards::apply();
}

// ───────────── Shell ─────────────

const NAV: [(&str, &str); 3] = [("learn", "Learn"), ("practice", "Practice"), ("progress", "Progress")];

fn render_shell() {
    let Some(app) = by_id("app") else { return };
    clear(&app);
    let nav = h("nav").cls("nav").attr("aria-label", "Main").kids(NAV.iter().map(|(id, label)| h("a").attr("href", &format!("#{id}")).cls("nav-link").attr("data-nav", id).txt(label)));
    let header = h("header").cls("top").child(
        h("div")
            .cls("top-in")
            .child(
                h("a")
                    .cls("brand")
                    .attr("href", "#practice")
                    .attr("aria-label", "Typing Coach, home")
                    .child(h("span").cls("kc brand-kc").attr("aria-hidden", "true").txt("T"))
                    .child(h("span").cls("brand-w").attr("aria-hidden", "true").txt("yping Coach")),
            )
            .child(h("div").cls("timer-wrap").id("timer-wrap"))
            .child(h("div").cls("today-wrap").id("today-wrap"))
            .child(
                h("div")
                    .cls("sync-wrap")
                    .id("sync-wrap")
                    .child(h("button").cls("sync").id("sync-btn").attr("type", "button").attr("aria-expanded", "false").attr("aria-controls", "sync-pop").click(toggle_sync_pop))
                    .child(h("div").cls("sync-pop").id("sync-pop").hidden(true)),
            )
            .child(h("div").cls("update-wrap").id("update-wrap"))
            .child(
                h("button")
                    .cls("opt-btn")
                    .id("opt-btn")
                    .attr("type", "button")
                    .attr("aria-label", "Options")
                    .attr("title", "Options")
                    .attr("aria-haspopup", "dialog")
                    .attr("aria-expanded", "false")
                    .child(icon("gear"))
                    .click(crate::options::toggle_options),
            )
            .child(nav),
    );
    let _ = app.append_child(&header.0);
    let _ = app.append_child(&h("main").id("view").cls("view").attr("tabindex", "-1").0);
    render_sync_chip();
    render_update_chip();
    render_timer_chip();
    render_today_chip();
    set_interval(1000, render_today_chip);
}

fn fmt_long(ms: f64) -> String {
    let s = (ms / 1000.0).floor() as u64;
    let (hh, mm, ss) = (s / 3600, (s / 60) % 60, s % 60);
    if hh > 0 {
        format!("{hh}:{mm:02}:{ss:02}")
    } else {
        format!("{mm}:{ss:02}")
    }
}

pub fn today_seconds() -> f64 {
    with(|a| typing_core::state::daily_totals(&a.state).get(&day_key(now())).copied().unwrap_or(0.0))
}

thread_local! {
    /// The training day the page was drawn for.
    static SHOWN_DAY: RefCell<String> = const { RefCell::new(String::new()) };
}

/// You are writing in a text field, so the page must not be drawn again now.
fn editing_now() -> bool {
    document().active_element().is_some_and(|e| matches!(e.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT"))
}

/// Stopwatch: how long you typed today, on all your devices, plus the exercise you are typing now.
pub fn render_today_chip() {
    // a new training day began while the app was open: "Done today" marks and today's numbers start again
    let day = day_key(now());
    if SHOWN_DAY.with(|d| !d.borrow().is_empty() && *d.borrow() != day) && !typing::active() && !dialog_open() && !crate::options::options_open() && !editing_now() {
        SHOWN_DAY.with(|d| *d.borrow_mut() = day);
        render();
    } else if SHOWN_DAY.with(|d| d.borrow().is_empty()) {
        SHOWN_DAY.with(|d| *d.borrow_mut() = day);
    }
    let Some(w) = by_id("today-wrap") else { return };
    let on = with(|a| a.state.settings.show_today);
    set_hidden(&w, !on);
    if !on {
        return;
    }
    let chip = match w.first_element_child() {
        Some(c) => c,
        None => {
            let c = h("span")
                .cls("today-chip")
                .attr("role", "timer")
                .attr("title", "Time you typed today, on all your devices. It runs while you type.")
                .child(icon("clock"))
                .child(h("span").cls("today-lbl").txt("Today"))
                .child(h("strong").cls("today-time").txt("0:00"));
            let _ = w.append_child(&c.0);
            c.0
        }
    };
    let live = typing::live_ms();
    toggle_class(&chip, "running", live > 0.0);
    let t = fmt_long(today_seconds() * 1000.0 + live);
    if let Ok(Some(el)) = chip.query_selector(".today-time") {
        set_text(&el, &t);
    }
    let _ = chip.set_attribute("aria-label", &format!("Typed today: {t}{}", if live > 0.0 { ", running" } else { "" }));
}

fn set_active_nav(id: &str) {
    if let Ok(list) = document().query_selector_all(".nav-link") {
        for i in 0..list.length() {
            let Some(a) = list.item(i).and_then(|n| n.dyn_into::<web_sys::Element>().ok()) else { continue };
            let on = a.get_attribute("data-nav").as_deref() == Some(id);
            toggle_class(&a, "on", on);
            if on {
                let _ = a.set_attribute("aria-current", "page");
            } else {
                let _ = a.remove_attribute("aria-current");
            }
        }
    }
}

/// A small button in the top bar when a newer version of the Mac app is ready.
pub fn render_update_chip() {
    let Some(w) = by_id("update-wrap") else { return };
    clear(&w);
    let ready = platform::update_info().is_some_and(|u| u.newer);
    if ready {
        let b = h("button").cls("update-chip").attr("type", "button").attr("title", "A new version of Typing Coach is ready").child(icon("download")).child(h("span").txt("Update")).click(|| {
            crate::options::open_options();
            crate::dom::set_timeout(60, || {
                if let Some(p) = by_id("update-panel") {
                    crate::dom::scroll_into_view_center(&p);
                }
            });
        });
        let _ = w.append_child(&b.0);
    }
}

/// Called when an update check or install changes something.
pub fn update_changed() {
    render_update_chip();
    crate::options::refresh_update_panel();
}

pub fn render_sync_chip() {
    let Some(b) = by_id("sync-btn") else { return };
    let info = platform::sync_info();
    let (state, label) = sync_label(&info);
    clear(&b);
    let _ = b.set_attribute("data-state", state);
    // Only iCloud news is shown here; "saved on this device" is not worth a place in the top bar.
    if let Some(w) = by_id("sync-wrap") {
        set_hidden(&w, state == "local");
    }
    let _ = b.append_child(&h("span").cls("dot").0);
    let _ = b.append_child(&h("span").cls("sync-label").txt(label).0);
    if let Some(pop) = by_id("sync-pop") {
        if !is_hidden(&pop) {
            fill_sync_pop(&pop);
        }
    }
}

fn sync_label(info: &platform::SyncInfo) -> (&'static str, &'static str) {
    if !info.app {
        ("local", "Saved on this device")
    } else if !info.enabled {
        ("local", "Saved on this Mac")
    } else if !info.available {
        ("paused", "iCloud Drive is off")
    } else if !info.error.is_empty() {
        ("paused", "Sync paused")
    } else {
        ("synced", "Synced with iCloud")
    }
}

fn fill_sync_pop(pop: &web_sys::Element) {
    clear(pop);
    let info = platform::sync_info();
    let (title, body): (String, String) = if !info.app {
        ("Saved in this browser".into(), "Open the Typing Coach app on your Mac to sync your progress through iCloud.".into())
    } else if !info.enabled {
        ("iCloud sync is off".into(), "Your progress is saved on this Mac only. Turn on iCloud sync in Options.".into())
    } else if !info.available {
        ("iCloud Drive is off".into(), "Turn on iCloud Drive in System Settings → your name → iCloud. Your progress is kept on this Mac until then.".into())
    } else if !info.error.is_empty() {
        ("Sync paused".into(), info.error.clone())
    } else {
        let others = match info.devices {
            0 => "No other Mac has synced yet.".to_string(),
            1 => "1 other Mac syncs with this one.".to_string(),
            n => format!("{n} other Macs sync with this one."),
        };
        ("Synced with iCloud".into(), format!("Your lessons, texts and settings sync to every Mac signed in to your iCloud. {others}"))
    };
    let _ = pop.append_child(&h("strong").txt(&title).0);
    let _ = pop.append_child(&h("p").txt(&body).0);
}

fn toggle_sync_pop() {
    let (Some(pop), Some(b)) = (by_id("sync-pop"), by_id("sync-btn")) else { return };
    let open = is_hidden(&pop);
    set_hidden(&pop, !open);
    let _ = b.set_attribute("aria-expanded", if open { "true" } else { "false" });
    if open {
        fill_sync_pop(&pop);
    }
}

// ───────────── Drill timer in the top bar ─────────────

pub const DRILL_TIMES: [(f64, &str); 6] = [(0.0, "Off"), (60.0, "1 min"), (120.0, "2 min"), (180.0, "3 min"), (300.0, "5 min"), (600.0, "10 min")];

/// − and + in the timer menu: half a minute, from Off to 30 minutes.
pub const DRILL_STEP: Step = Step { by: 30.0, max: 1800.0, label: drill_time_label };

/// "Off", "2 min", "1:30 min".
pub fn drill_time_label(v: f64) -> String {
    let s = v.max(0.0) as u64;
    match (s / 60, s % 60) {
        (0, 0) => "Off".into(),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m}:{s:02} min"),
    }
}

/// The timer choices with the − / + row.
pub fn timer_menu(id: &str, align_left: bool) -> El {
    let v = with(|a| a.state.settings.drill_time);
    let opts: Vec<(f64, String)> = DRILL_TIMES.iter().map(|(v, l)| (*v, l.to_string())).collect();
    menu_button_step(id, "Timer", &opts, v, align_left, Some(DRILL_STEP), pick_timer)
}

pub fn render_timer_chip() {
    let Some(w) = by_id("timer-wrap") else { return };
    clear(&w);
    let v = with(|a| a.state.settings.drill_time);
    let m = timer_menu("timer", false);
    if let Ok(Some(btn)) = m.0.query_selector(".len-btn") {
        add_class(&btn, "timer-btn");
        if let Some(first) = btn.first_child() {
            first.set_text_content(Some(""));
        }
        let _ = btn.prepend_with_node_1(&icon("hourglass").0);
        let fixed = typing::fixed_here();
        let _ = btn.set_attribute(
            "aria-label",
            &format!("Timer for drills: {}{}", drill_time_label(v), if fixed { ". This exercise has a fixed length, so the timer does not apply here." } else { "" }),
        );
        if fixed {
            add_class(&btn, "not-here");
            let _ = btn.set_attribute("title", "This exercise has a fixed length. The timer applies to Quick drills.");
        } else {
            let _ = btn.set_attribute("title", "Timer for Quick drills");
        }
    }
    let _ = w.append_child(&m.0);
}

pub fn pick_timer(v: f64) {
    with(|a| {
        a.state.settings.drill_time = v;
        a.state.settings_at = now();
    });
    save_state();
    let label = drill_time_label(v);
    if let Some(kind) = typing::drill_kind() {
        crate::sessions::start_drill(&kind);
        toast(&format!("Timer: {label}. The drill starts again."));
        return;
    }
    if typing::fixed_here() {
        render_timer_chip();
        toast(&format!("Timer: {label}. This exercise has a fixed length, so the timer starts with your next drill."));
        return;
    }
    render();
    toast(&format!("Timer: {label}."));
}

// ───────────── Router ─────────────

pub enum Route {
    Learn,
    Lesson(usize),
    Practice { scroll_to: Option<&'static str> },
    Progress,
    Keys,
}

pub fn route() -> Route {
    let hash = window().location().hash().unwrap_or_default();
    let hash = hash.trim_start_matches('#');
    if let Some(n) = hash.strip_prefix("lesson-").and_then(|n| n.parse::<usize>().ok()) {
        let len = with(|a| a.course.len());
        return Route::Lesson(n.clamp(1, len) - 1);
    }
    match hash {
        "learn" => Route::Learn,
        "progress" => Route::Progress,
        "keys" => Route::Keys,
        "library" => Route::Practice { scroll_to: Some("static-lessons") },
        _ => Route::Practice { scroll_to: None },
    }
}

pub fn go(hash: &str) {
    let cur = window().location().hash().unwrap_or_default();
    if cur == hash {
        render();
    } else {
        let _ = window().location().set_hash(hash);
    }
}

pub fn render() {
    with(|a| a.needs_render = false);
    if typing::active() {
        typing::stop();
    }
    let r = route();
    let (view_name, nav) = match &r {
        Route::Learn => ("learn", "learn"),
        Route::Lesson(_) => ("lesson", "learn"),
        Route::Practice { .. } => ("practice", "practice"),
        Route::Progress => ("progress", "progress"),
        Route::Keys => ("keys", "practice"),
    };
    with(|a| {
        a.view = view_name.into();
        a.key_handler = None;
    });
    render_timer_chip();
    set_active_nav(nav);
    let Some(view) = by_id("view") else { return };
    clear(&view);
    let _ = view.set_attribute("class", &format!("view view-{view_name}"));
    match r {
        Route::Learn => crate::learn::render_learn(&view),
        Route::Lesson(i) => crate::learn::render_lesson(&view, i),
        Route::Practice { scroll_to } => {
            crate::practice::render_practice(&view);
            if let Some(id) = scroll_to {
                set_timeout(0, move || {
                    if let Some(e) = by_id(id) {
                        e.scroll_into_view();
                    }
                });
            }
        }
        Route::Progress => crate::progress_view::render_progress(&view),
        Route::Keys => crate::keys::render_pick_keys(&view),
    }
    // Options stays open over the page and shows the new settings
    if crate::options::options_open() {
        crate::options::refresh_options();
    }
}

/// `#options` (old links, the layout note) opens the Options popup over the page you were on.
fn options_hash() -> bool {
    let hash = window().location().hash().unwrap_or_default();
    if hash != "#options" {
        return false;
    }
    let back = LAST_HASH.with(|l| l.borrow().clone());
    let back = if back.is_empty() { "#practice".to_string() } else { back };
    if let Ok(hist) = window().history() {
        let _ = hist.replace_state_with_url(&JsValue::NULL, "", Some(&back));
    }
    true
}

thread_local! {
    static LAST_HASH: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

// ───────────── Global events ─────────────

fn install_listeners() {
    let w = window();
    // the typing row stays in the middle when the window changes its size
    // the top bar is clear at the top of the page, and blurs what goes under it after that
    let on_scroll = Closure::<dyn FnMut(Event)>::new(|_| {
        if let Some(root) = document().document_element() {
            toggle_class(&root, "scrolled", window().scroll_y().unwrap_or(0.0) > 4.0);
        }
    });
    let _ = w.add_event_listener_with_callback("scroll", on_scroll.as_ref().unchecked_ref());
    on_scroll.forget();
    let on_size = Closure::<dyn FnMut(Event)>::new(|_| typing::place());
    let _ = w.add_event_listener_with_callback("resize", on_size.as_ref().unchecked_ref());
    on_size.forget();
    // "Match system" theme: the card letters follow when the Mac turns dark or light
    if let Ok(Some(m)) = w.match_media("(prefers-color-scheme: dark)") {
        let f = Closure::<dyn FnMut(Event)>::new(|_| crate::cards::apply());
        let _ = m.add_event_listener_with_callback("change", f.as_ref().unchecked_ref());
        f.forget();
        std::mem::forget(m);
    }
    let on_hash = Closure::<dyn FnMut(Event)>::new(|_| {
        if options_hash() {
            crate::options::open_options();
            return;
        }
        LAST_HASH.with(|l| *l.borrow_mut() = window().location().hash().unwrap_or_default());
        crate::options::close_options();
        render();
        scroll_top();
    });
    let _ = w.add_event_listener_with_callback("hashchange", on_hash.as_ref().unchecked_ref());
    on_hash.forget();

    // A link to the page we are already on still re-renders it; clicks outside close the sync pop.
    let on_click = Closure::<dyn FnMut(Event)>::new(|e: Event| {
        if let Some(pop) = by_id("sync-pop") {
            if !is_hidden(&pop) && closest(e.target(), ".sync-wrap").is_none() {
                set_hidden(&pop, true);
                if let Some(b) = by_id("sync-btn") {
                    let _ = b.set_attribute("aria-expanded", "false");
                }
            }
        }
        if e.default_prevented() {
            return;
        }
        let Some(a) = closest(e.target(), "a[href^=\"#\"]") else { return };
        let href = a.get_attribute("href").unwrap_or_default();
        let cur = window().location().hash().unwrap_or_default();
        if href == cur || (href == "#practice" && cur.is_empty()) {
            e.prevent_default();
            render();
            scroll_top();
        }
    });
    let _ = document().add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref());
    on_click.forget();

    let on_key = Closure::<dyn FnMut(KeyboardEvent)>::new(|e: KeyboardEvent| {
        // ⌘+ / ⌘− / ⌘0 (Ctrl on other systems): app size
        if (e.meta_key() || e.ctrl_key()) && !e.alt_key() {
            let dir = match e.key().as_str() {
                "=" | "+" => Some(1),
                "-" | "_" => Some(-1),
                "0" => Some(0),
                _ => None,
            };
            if let Some(d) = dir {
                e.prevent_default();
                let z = if d == 0 {
                    platform::set_zoom(1.0);
                    1.0
                } else {
                    platform::zoom_step(d)
                };
                toast(&format!("App size {}", platform::zoom_label(z)));
                crate::options::refresh_zoom_ctl();
                return;
            }
        }
        if dialog_open() {
            return;
        }
        // while Options is open, keys belong to it: Esc closes it, typing never reaches an exercise
        if crate::options::options_open() {
            if e.key() == "Escape" {
                e.prevent_default();
                crate::options::close_options();
            }
            return;
        }
        if closest(e.target(), "input, textarea:not(.sink), select, [contenteditable=\"true\"]").is_some() {
            return;
        }
        let handler = with(|a| a.key_handler.clone());
        if let Some(hd) = handler {
            hd(&e);
        } else if e.key() == "Escape" && with(|a| a.view == "lesson") {
            e.prevent_default();
            go("#learn");
        }
    });
    let _ = w.add_event_listener_with_callback("keydown", on_key.as_ref().unchecked_ref());
    on_key.forget();
}

// ───────────── Boot ─────────────

pub fn start() {
    console_error_hook();
    let st = State::default();
    let lay = Layout::build("us");
    APP.with(|a| {
        *a.borrow_mut() = Some(App {
            state: st,
            dev: String::new(),
            course: vec![],
            layout: lay,
            view: String::new(),
            key_handler: None,
            lib_editing: None,
            text_editing: None,
            ww_show_all: false,
            needs_render: false,
            obs: BTreeMap::new(),
            newly_learned: vec![],
            loaded: false,
        })
    });
    wasm_bindgen_futures::spawn_local(async {
        let (json, dev) = platform::load().await;
        let st: State = serde_json::from_str(&json).unwrap_or_default();
        with(|a| {
            a.state = st;
            a.dev = dev;
            a.loaded = true;
        });
        // the old course was replaced: its results go away
        if with(|a| typing_core::progress::drop_old_lessons(&mut a.state)) {
            save_state();
        }
        apply_settings();
        crate::background::load();
        render_shell();
        install_listeners();
        platform::listen_remote();
        let open_opts = options_hash();
        LAST_HASH.with(|l| *l.borrow_mut() = window().location().hash().unwrap_or_default());
        render();
        if open_opts {
            crate::options::open_options();
        }
        let _ = js_sys::Reflect::set(&window(), &"__ttReady".into(), &true.into());
        // look for a newer version a few seconds after the Mac app opens
        if platform::is_app() && with(|a| a.state.settings.check_updates) {
            crate::dom::set_timeout(4000, platform::check_update);
        }
    });
}

fn console_error_hook() {
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&format!("Typing Coach: {info}").into());
    }));
}

/// For the browser tests: the raw state and a few internals.
#[wasm_bindgen(js_name = ttDebug)]
pub fn tt_debug(what: &str) -> JsValue {
    match what {
        "state" => with(|a| serde_json::to_string(&a.state).unwrap_or_default()).into(),
        "metroRunning" => crate::audio::metro_running().into(),
        "metroWpm" => crate::audio::metro_current_wpm().into(),
        "metroBeats" => (crate::audio::metro_beats() as f64).into(),
        "dev" => with(|a| a.dev.clone()).into(),
        "layout" => with(|a| a.layout.id.clone()).into(),
        _ => JsValue::NULL,
    }
}

/// For the browser tests: replace the state (as if it came from another Mac) and render.
#[wasm_bindgen(js_name = ttSetState)]
pub fn tt_set_state(json: &str) {
    if let Ok(st) = serde_json::from_str::<State>(json) {
        with(|a| a.state = st);
        apply_settings();
        save_state();
        render();
    }
}

pub fn ctx_now<R>(f: impl FnOnce(&State, &Ctx) -> R) -> R {
    with(|a| {
        let cx = Ctx { course: &a.course, layout: &a.layout, now: now(), day: &day_key, dev: &a.dev };
        f(&a.state, &cx)
    })
}
