//! Options: keyboard, typing, metronome, goals, iCloud sync, backup and reset.

use crate::app::{apply_settings, render, save_state, set_layout, set_setting, with};
use crate::dom::*;
use crate::platform;
use crate::typing::kpm;
use crate::widgets::{menu_button, Keyboard};
use std::rc::Rc;
use typing_core::layout::{data, preset_name};
use typing_core::progress::metro_wpm;
use typing_core::state::{backup_json, merge, parse_backup, Settings, State};
use wasm_bindgen::JsCast;
use web_sys::Element;

/// Metronome speeds: value in WPM (0 = off, -1 = your speed + 10%), shown in keys per minute.
pub fn metro_picker(after: Rc<dyn Fn()>, align_left: bool) -> El {
    let (v, cur) = with(|a| (a.state.settings.metronome, metro_wpm(&a.state)));
    let mut opts: Vec<(f64, String)> = vec![(0.0, "Off".into()), (-1.0, if v == -1.0 { format!("My speed + 10% ({} KPM)", kpm(cur)) } else { "My speed + 10%".into() })];
    for w in [15, 20, 25, 30, 35, 40, 50, 60, 70, 80] {
        opts.push((w as f64, format!("{} KPM", w * 5)));
    }
    let m = menu_button("metro", "Metronome", &opts, v, align_left, move |x| {
        set_setting(|s| s.metronome = x);
        let w = with(|a| metro_wpm(&a.state));
        toast(&if x != 0.0 { format!("Metronome: {} keys per minute. Type one key on each beat.", kpm(w)) } else { "Metronome off.".into() });
        after();
    });
    if let Ok(Some(btn)) = m.0.query_selector(".len-btn") {
        add_class(&btn, "metro-btn");
        let _ = btn.prepend_with_node_1(&icon("metro").0);
        let label = btn.query_selector("strong").ok().flatten().and_then(|s| s.text_content()).unwrap_or_default();
        let _ = btn.set_attribute("aria-label", &format!("Metronome: {label}"));
        let _ = btn.set_attribute("title", "Metronome: one beat per key");
    }
    m
}

pub fn radio(name: &str, value: &str, label: &str, cur: &str, on_pick: impl Fn(String) + 'static) -> El {
    let id = format!("opt-{name}-{value}");
    let v = value.to_string();
    let r = h("input").attr("type", "radio").attr("name", name).id(&id).attr("value", value).checked(cur == value).on("change", move |e| {
        if e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()).map(|i| i.checked()).unwrap_or(false) {
            on_pick(v.clone());
        }
    });
    h("label").cls("radio").attr("for", &id).child(r).child(h("span").txt(label))
}

fn check(key: &str, label: &str, cur: bool, set: impl Fn(&mut Settings, bool) + 'static) -> El {
    let id = format!("opt-{key}");
    let c = h("input").attr("type", "checkbox").id(&id).checked(cur).on("change", move |e| {
        let on = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()).map(|i| i.checked()).unwrap_or(false);
        set_setting(|s| set(s, on));
    });
    h("label").cls("radio").attr("for", &id).child(c).child(h("span").txt(label))
}

fn group(title: &str) -> El {
    h("fieldset").cls("panel opt").child(h("legend").txt(title))
}

// ───────────── The Options popup ─────────────
// Options opens over the page you are on, in the top-right corner, and the page behind is blurred.

thread_local! {
    /// Settings when Options opened: if they changed, the page behind is drawn again on close.
    static OPENED_WITH: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn settings_json() -> String {
    with(|a| serde_json::to_string(&a.state.settings).unwrap_or_default()) + &platform::zoom().to_string()
}

pub fn options_open() -> bool {
    by_id("opt-overlay").is_some()
}

pub fn toggle_options() {
    if options_open() {
        close_options();
    } else {
        open_options();
    }
}

pub fn open_options() {
    if options_open() {
        return;
    }
    let body = h("div").cls("opt-body").id("opt-body");
    let pop = h("div")
        .cls("opt-pop")
        .attr("role", "dialog")
        .attr("aria-modal", "true")
        .attr("aria-labelledby", "opt-title")
        .child(
            h("div")
                .cls("opt-pop-head")
                .child(h("h2").id("opt-title").txt("Options"))
                .child(zoom_ctl())
                .child(h("button").cls("opt-close").id("opt-close").attr("type", "button").attr("aria-label", "Close Options").attr("title", "Close (Esc)").child(icon("close")).click(close_options)),
        )
        .child(body);
    let overlay = h("div").cls("opt-overlay").id("opt-overlay").child(pop).on("mousedown", |e| {
        // a click on the blurred page (not inside the popup) closes it
        if closest(e.target(), ".opt-pop").is_none() {
            close_options();
        }
    });
    OPENED_WITH.with(|o| *o.borrow_mut() = settings_json());
    if let Some(b) = document().body() {
        let _ = b.append_child(&overlay.0);
    }
    if let Some(root) = document().document_element() {
        add_class(&root, "opt-open");
    }
    if let Some(b) = by_id("opt-btn") {
        let _ = b.set_attribute("aria-expanded", "true");
    }
    refresh_options();
    // focus the popup itself (keyboard users can Tab from there) without a ring on the × button
    if let Some(p) = document().query_selector(".opt-pop").ok().flatten() {
        let _ = p.set_attribute("tabindex", "-1");
        focus(&p);
    }
}

pub fn close_options() {
    let Some(o) = by_id("opt-overlay") else { return };
    o.remove();
    if let Some(root) = document().document_element() {
        remove_class(&root, "opt-open");
    }
    if let Some(b) = by_id("opt-btn") {
        let _ = b.set_attribute("aria-expanded", "false");
        focus(&b);
    }
    if OPENED_WITH.with(|o| *o.borrow() != settings_json()) {
        render();
    }
}

/// Draw the Options content again (after a setting changed the page).
pub fn refresh_options() {
    let Some(body) = by_id("opt-body") else { return };
    let top = body.scroll_top();
    clear(&body);
    render_options(&body);
    body.set_scroll_top(top);
}

pub fn render_options(view: &Element) {
    let (s, layout) = with(|a| (a.state.settings.clone(), a.layout.clone()));
    let sel = h("select").id("opt-layout").cls("input").kids(data().order.iter().map(|id| h("option").attr("value", id).attr_if(*id == layout.id, "selected", "").txt(&preset_name(id))));
    {
        let el = sel.0.clone();
        let _ = sel.clone().on("change", move |_| {
            let id = input_value(&el);
            set_layout(&id);
            render();
            toast(&format!("Keyboard: {}", preset_name(&id)));
        });
    }
    let kb = Keyboard::new(&layout, None);
    let radios = |name: &'static str, items: &[(&str, &str)], cur: &str, f: fn(&mut Settings, String)| {
        h("div").cls("row-inline").kids(items.iter().map(|(v, l)| radio(name, v, l, cur, move |x| set_setting(|s| f(s, x)))))
    };
    let typing = group("Typing")
        .child(h("p").cls("opt-q").txt("When I press a wrong key"))
        .child(radio("onerr", "stop", "Stop until I press the right key (best for learning)", &s.on_error, |v| set_setting(|s| s.on_error = v)))
        .child(radio("onerr", "continue", "Continue, and I fix mistakes with Backspace", &s.on_error, |v| set_setting(|s| s.on_error = v)))
        .child(h("p").cls("opt-q").txt("Show"))
        .child(check("showKb", "On-screen keyboard", s.show_kb, |s, v| s.show_kb = v))
        .child(check("showToday", "Stopwatch: how long I typed today (top bar)", s.show_today, |s, v| s.show_today = v))
        .child(h("p").cls("opt-q").txt("Theme"))
        .child(radios("theme", &[("auto", "Match system"), ("light", "Light (peach)"), ("dark", "Dark (green)")], &s.theme, |s, v| s.theme = v))
        .child(h("p").cls("opt-q").txt("Typing font"))
        .child(radios("font", &[("sans", "Sans-serif (easy to read)"), ("mono", "Monospace (every letter the same width)")], &s.type_font, |s, v| s.type_font = v))
        .child(h("p").cls("opt-q").txt("Text view"))
        .child(radios("view", &[("line", "One moving line"), ("box", "Whole text in a box")], &s.text_view, |s, v| s.text_view = v))
        .child(h("p").cls("opt-q").txt("Text size"))
        .child(radios("size", &[("s", "Small"), ("m", "Medium"), ("l", "Large")], &s.size, |s, v| s.size = v))
        .child(h("p").cls("opt-q").txt("Metronome"))
        .child(h("div").cls("row-inline").child(metro_picker(Rc::new(render), true)))
        .child(h("p").cls("small muted").txt("A beat for every key, so you type in an even rhythm. It starts with your first key. Every 5th beat is louder: that is one word. You can also change it on every exercise screen."))
        .child(h("p").cls("opt-q").txt("Sounds"))
        .child(radios("sound", &[("off", "Off"), ("errors", "Mistakes only"), ("all", "Every key")], &s.sound, |s, v| s.sound = v));
    let goal = format!("{}", s.goal as i64);
    let speed = if s.speed == 0.75 { "0.75" } else if s.speed == 1.25 { "1.25" } else { "1" };
    let goals = group("Goals")
        .child(h("p").cls("opt-q").txt("Daily practice goal"))
        .child(radios("goal", &[("5", "5 min"), ("10", "10 min"), ("15", "15 min"), ("20", "20 min"), ("30", "30 min")], &goal, |s, v| s.goal = v.parse().unwrap_or(10.0)))
        .child(h("p").cls("opt-q").txt("Speed for 3 stars"))
        .child(radios("speed", &[("0.75", "Relaxed"), ("1", "Normal"), ("1.25", "Fast")], speed, |s, v| s.speed = v.parse().unwrap_or(1.0)));
    let wrap = h("div")
        .cls("wrap options")
        .child(h("header").cls("page-head").child(h("h1").cls("display").txt("Options")))
        .child(
            group("Keyboard")
                .child(h("div").cls("field").child(h("label").attr("for", "opt-layout").txt("Keyboard layout")).child(h("div").cls("row-inline").child(sel)))
                .child(h("p").cls("small muted").txt("Choose the layout your computer uses. The on-screen keyboard and the finger hints follow it."))
                .child(h("div").cls("kb-wrap small-kb").child(kb.el.clone())),
        )
        .child(typing)
        .child(group("Background").id("bg-panel"))
        .child(group("Cards and top bar").id("cards-panel"))
        .child(goals)
        .child(group("iCloud sync").id("sync-panel"))
        .child(group("Updates").id("update-panel"))
        .child(
            group("Your data")
                .child(h("p").cls("small muted").txt("Make a backup copy, or move your progress by hand. A backup from the web version of Typing Coach works here too."))
                .child(
                    h("div")
                        .cls("cta-row")
                        .child(h("button").cls("btn ghost").attr("type", "button").child(icon("copy")).txt("Copy a backup").click(copy_backup))
                        .child(h("button").cls("btn ghost").attr("type", "button").txt("Restore a backup").click(restore_backup))
                        .child(h("button").cls("btn ghost").attr("type", "button").child(icon("undo")).txt("Reset today").click(reset_today))
                        .child(h("button").cls("btn danger-ghost").attr("type", "button").child(icon("trash")).txt("Reset progress").click(reset_all)),
                ),
        );
    let _ = view.append_child(&wrap.0);
    refresh_sync_panel();
    refresh_update_panel();
    crate::background::refresh_panel();
    crate::cards::refresh_panel();
}

/// The iCloud sync group in Options.
fn fmt_date(iso: &str) -> String {
    if iso.is_empty() {
        return String::new();
    }
    let d = js_sys::Date::new(&iso.into());
    if d.get_time().is_nan() {
        return String::new();
    }
    let opts = js_sys::Object::new();
    for (k, v) in [("day", "numeric"), ("month", "long"), ("year", "numeric"), ("hour", "numeric"), ("minute", "2-digit")] {
        let _ = js_sys::Reflect::set(&opts, &k.into(), &v.into());
    }
    d.to_locale_string("en-GB", &opts).as_string().unwrap_or_default()
}

/// The "Updates" group in Options: this version, the check button, and the update when there is one.
pub fn refresh_update_panel() {
    let Some(p) = by_id("update-panel") else { return };
    while p.children().length() > 1 {
        if let Some(c) = p.last_element_child() {
            c.remove();
        }
    }
    let add = |e: El| {
        let _ = p.append_child(&e.0);
    };
    if !platform::is_app() {
        add(h("p").cls("small muted").txt("Updates are for the Typing Coach app for Mac. A web page always opens in its newest version."));
        return;
    }
    let status = platform::update_status();
    let info = platform::update_info();
    let this = info.clone().unwrap_or_default();
    let mut line = format!("This version: {}", if this.version.is_empty() { "2.0.0".into() } else { this.version.clone() });
    if !this.built.is_empty() {
        line.push_str(&format!(", built {}", fmt_date(&this.built)));
    }
    add(h("p").txt(&line));
    let check_btn = h("button").cls("btn").attr("type", "button").id("update-check").disabled(status == "checking" || status == "installing").txt(if status == "checking" { "Checking…" } else { "Check for updates" }).click(platform::check_update);
    if status == "installing" {
        add(h("p").cls("update-msg").attr("role", "status").txt("Downloading the new version… Typing Coach will close and open again by itself. Your progress is saved."));
        return;
    }
    if let Some(why) = status.strip_prefix("manual:") {
        let where_ = if why == "not-installed" {
            "Typing Coach isn’t in your Applications folder, so it can’t replace itself. "
        } else if why == "no-permission" {
            "Typing Coach isn’t allowed to replace itself in this folder. "
        } else {
            ""
        };
        add(h("p").cls("update-msg").attr("role", "status").txt(&format!("{where_}The new version is open in Finder (and saved in Downloads). Quit Typing Coach, drag the new Typing Coach onto the Applications folder, and choose Replace. Your progress stays.")));
        add(h("div").cls("cta-row").child(check_btn));
        return;
    }
    if let Some(err) = status.strip_prefix("error:") {
        add(h("p").cls("update-msg bad").attr("role", "alert").txt(err));
    }
    match &info {
        None => add(h("p").cls("small muted").txt("Typing Coach can look on GitHub for a newer version and install it for you.")),
        Some(u) if !u.error.is_empty() => add(h("p").cls("update-msg bad").attr("role", "alert").txt(&u.error)),
        Some(u) if u.current.is_empty() => add(h("p").cls("small muted").txt("This copy was built by hand, so it can’t compare itself with the versions on GitHub.")),
        Some(u) if u.newer => {
            let when = fmt_date(&u.published);
            add(h("p").cls("update-msg good").attr("role", "status").txt(&if when.is_empty() { "A new version is ready.".to_string() } else { format!("A new version is ready (built {when}).") }));
            add(h("div").cls("cta-row").child(h("button").cls("btn primary").attr("type", "button").id("update-install").child(icon("download")).child(h("span").txt("Update and restart")).click(platform::install_update)).child(check_btn));
            add(h("p").cls("small muted").txt("Typing Coach downloads the new version, replaces itself, and opens again. Your progress is saved first."));
            add_auto(&p);
            return;
        }
        Some(_) => add(h("p").cls("update-msg").attr("role", "status").txt("You have the newest version.")),
    }
    add(h("div").cls("cta-row").child(check_btn));
    add_auto(&p);
}

fn add_auto(p: &web_sys::Element) {
    let on = with(|a| a.state.settings.check_updates);
    let _ = p.append_child(&check("checkUpdates", "Check for updates when the app opens", on, |s, v| s.check_updates = v).0);
}

pub fn refresh_sync_panel() {
    let Some(p) = by_id("sync-panel") else { return };
    // keep the legend, rebuild the rest
    while p.children().length() > 1 {
        if let Some(c) = p.last_element_child() {
            c.remove();
        }
    }
    let info = platform::sync_info();
    if !info.app {
        let _ = p.append_child(&h("p").txt("This copy runs in a browser, so your progress is saved in this browser only. In the Typing Coach app for Mac, your progress syncs between your Macs through iCloud Drive.").0);
        return;
    }
    let cb = h("input").attr("type", "checkbox").id("opt-icloud").checked(info.enabled).on("change", |e| {
        let on = e.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()).map(|i| i.checked()).unwrap_or(false);
        platform::set_icloud(on);
        toast(if on { "iCloud sync is on." } else { "iCloud sync is off. Your progress stays on this Mac." });
    });
    let _ = p.append_child(&h("label").cls("radio").attr("for", "opt-icloud").child(cb).child(h("span").txt("Sync my progress, texts and settings through iCloud Drive")).0);
    let status = if !info.enabled {
        "Sync is off. Your progress is saved on this Mac only.".to_string()
    } else if !info.available {
        "iCloud Drive is off on this Mac. Turn it on in System Settings → your name → iCloud → iCloud Drive. Your progress is kept on this Mac until then.".to_string()
    } else if !info.error.is_empty() {
        info.error.clone()
    } else {
        let last = if info.last_sync > 0.0 {
            let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(info.last_sync));
            format!(" Last sync: {:02}:{:02}.", d.get_hours(), d.get_minutes())
        } else {
            String::new()
        };
        let others = match info.devices {
            0 => "No other Mac has synced yet.".to_string(),
            1 => "1 other Mac syncs with this one.".to_string(),
            n => format!("{n} other Macs sync with this one."),
        };
        format!("Synced with iCloud. {others}{last}")
    };
    let _ = p.append_child(&h("p").cls("small muted").id("sync-status").txt(&status).0);
    if info.enabled && info.available {
        let _ = p.append_child(&h("p").cls("small muted").txt(&format!("Folder: {}", info.folder)).0);
        let _ = p.append_child(
            &h("div")
                .cls("cta-row")
                .child(h("button").cls("btn ghost small").attr("type", "button").child(icon("retry")).txt("Sync now").click(|| {
                    platform::sync_now();
                    toast("Syncing with iCloud…");
                }))
                .child(h("button").cls("btn ghost small").attr("type", "button").child(icon("cloud")).txt("Show the folder").click(platform::open_folder))
                .0,
        );
    }
    let _ = p.append_child(&h("p").cls("small muted").txt("Every Mac signed in to the same Apple Account gets your lessons, texts and settings. Each Mac writes its own file, so nothing is lost when two Macs practice at the same time.").0);
}

fn copy_backup() {
    let data = with(|a| backup_json(&a.state));
    let ta = h("textarea").cls("input area").attr("rows", "6").attr("readonly", "").value(&data);
    if let Some(c) = Some(window().navigator().clipboard()) {
        let p = c.write_text(&data);
        wasm_bindgen_futures::spawn_local(async move {
            match wasm_bindgen_futures::JsFuture::from(p).await {
                Ok(_) => toast("Backup copied. Paste it into a note or an email to keep it."),
                Err(_) => {
                    let mut o = DialogOpts::new("Copy your backup", "", "Done").body(h("div").child(h("p").cls("muted").txt("Select all the text below and copy it.")).child(ta));
                    o.cancel = "Close".into();
                    dialog(o, || {});
                }
            }
        });
    }
}

fn restore_backup() {
    let ta = h("textarea").cls("input area").attr("rows", "6").attr("placeholder", "Paste your backup here");
    let el = ta.0.clone();
    dialog(
        DialogOpts::new("Restore a backup", "", "Restore").body(h("div").child(h("p").cls("muted").txt("Paste a backup from “Copy a backup” (from this app or the web version). It is combined with your current progress.")).child(ta)),
        move || {
            let val = input_value(&el);
            match parse_backup(&val) {
                Some(st) => {
                    with(|a| {
                        let m = merge(&a.state, &st, &a.dev);
                        a.state = m.state;
                        typing_core::progress::drop_old_lessons(&mut a.state);
                    });
                    apply_settings();
                    save_state();
                    toast("Backup restored.");
                    render();
                }
                None => toast("This is not a Typing Coach backup. Copy it again and paste all of it."),
            }
        },
    );
}

/// App size, small, in the Options header: − 100% +   (click the number for 100%)
fn zoom_ctl() -> El {
    let el = h("div")
        .cls("zoom-ctl")
        .attr("role", "group")
        .attr("aria-label", "App size")
        .attr("title", "App size. Shortcuts: ⌘ + bigger, ⌘ − smaller, ⌘ 0 normal. Each Mac keeps its own size.")
        .child(h("button").attr("type", "button").id("zoom-out").attr("aria-label", "Smaller").txt("−").click(|| {
            platform::zoom_step(-1);
            refresh_zoom_ctl();
        }))
        .child(h("button").attr("type", "button").id("zoom-val").attr("aria-label", "App size, click for 100%").click(|| {
            platform::set_zoom(1.0);
            refresh_zoom_ctl();
        }))
        .child(h("button").attr("type", "button").id("zoom-in").attr("aria-label", "Bigger").txt("+").click(|| {
            platform::zoom_step(1);
            refresh_zoom_ctl();
        }));
    crate::dom::set_timeout(0, refresh_zoom_ctl);
    el
}

/// Keep the App size control in step (also after ⌘+ / ⌘−).
pub fn refresh_zoom_ctl() {
    let z = platform::zoom();
    if let Some(v) = by_id("zoom-val") {
        set_text(&v, &platform::zoom_label(z));
    }
    let min = platform::ZOOMS[0];
    let max = platform::ZOOMS[platform::ZOOMS.len() - 1];
    for (id, off) in [("zoom-out", z <= min + 1e-9), ("zoom-in", z >= max - 1e-9)] {
        if let Some(b) = by_id(id) {
            if off {
                let _ = b.set_attribute("disabled", "");
            } else {
                let _ = b.remove_attribute("disabled");
            }
        }
    }
}

/// "Reset today": today's results, time and Done today marks go, on all your Macs.
pub fn reset_today() {
    let t = now();
    let today = day_key(t);
    let any = with(|a| a.state.history.iter().any(|x| day_key(x.t) == today) || typing_core::state::daily_totals(&a.state).get(&today).copied().unwrap_or(0.0) > 0.0);
    if !any {
        toast("Nothing to reset: you haven’t typed today yet.");
        return;
    }
    dialog(
        DialogOpts::new(
            "Reset today’s progress?",
            "Today’s results, your time today and the “Done today” marks are removed on all your devices. Lesson stars, weak keys and words, and your place in long texts stay.",
            "Reset today",
        )
        .danger(),
        move || {
            with(|a| typing_core::state::reset_day(&mut a.state, &today, crate::dom::start_of_day(t), now()));
            save_state();
            toast("Today’s progress is reset.");
            render();
            crate::app::render_today_chip();
        },
    );
}

fn reset_all() {
    dialog(
        DialogOpts::new("Reset all progress?", "Lessons, stars, history and key statistics are deleted on all your devices. Your texts and settings stay.", "Reset progress").danger(),
        || {
            with(|a| {
                let keep = a.state.settings.clone();
                let keep_at = a.state.settings_at;
                let texts = std::mem::take(&mut a.state.texts);
                let deleted = std::mem::take(&mut a.state.texts_deleted);
                a.state = State { settings: keep, settings_at: keep_at, texts, texts_deleted: deleted, reset_at: now(), ..State::default() };
            });
            save_state();
            toast("Progress reset.");
            render();
        },
    );
}
