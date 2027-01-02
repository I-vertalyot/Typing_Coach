//! The typing screen: one moving line (or a box), cursor, live stats, keyboard, result.

use crate::app::{self, with};
use crate::audio;
use crate::dom::*;
use crate::widgets::{finger_chip, Keyboard};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use typing_core::layout::{is_cyrillic, match_presets, plain_char, preset_name, script_of, Layout, Script};
use typing_core::progress::{self as pg, metro_wpm, SessionStats, WordStat};
use typing_core::text::{clean_text, stars, wpm};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, KeyboardEvent};

#[derive(Clone)]
pub struct Action {
    pub label: String,
    pub act: Rc<dyn Fn()>,
}
impl Action {
    pub fn new(label: &str, act: impl Fn() + 'static) -> Action {
        Action { label: label.into(), act: Rc::new(act) }
    }
}

#[derive(Default)]
pub struct Outcome {
    pub primary: Option<Action>,
    pub secondary: Option<Action>,
    /// One more choice, left of the others.
    pub third: Option<Action>,
    pub message: Option<String>,
    /// Your record and how you did compared with last time; true: a new record.
    pub record: Option<(bool, String)>,
    /// The English tip of a lesson that was just completed.
    pub lesson_done: Option<String>,
}

pub struct Sess {
    pub kind: String,
    pub drill_kind: Option<String>,
    pub title: String,
    pub sub: String,
    pub dots: Option<Vec<i32>>,
    pub dot: usize,
    pub text: String,
    pub note: Option<String>,
    pub target: f64,
    /// Seconds; 0 = not timed.
    pub time_limit: f64,
    pub back_label: String,
    pub back_href: String,
    pub back_act: Option<Rc<dyn Fn()>>,
    pub extra: Option<Action>,
    pub complete: Rc<dyn Fn(&SessionStats, u8) -> Outcome>,
}

impl Sess {
    pub fn new(kind: &str, title: &str, text: String, complete: impl Fn(&SessionStats, u8) -> Outcome + 'static) -> Sess {
        Sess {
            kind: kind.into(),
            drill_kind: None,
            title: title.into(),
            sub: String::new(),
            dots: None,
            dot: 0,
            text,
            note: None,
            target: 20.0,
            time_limit: 0.0,
            back_label: "Practice".into(),
            back_href: "#practice".into(),
            back_act: None,
            extra: None,
            complete: Rc::new(complete),
        }
    }
}

struct Active {
    sess: Rc<Sess>,
    timer: i32,
    end_timer: i32,
    live: Rc<dyn Fn() -> f64>,
}

thread_local! { static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) }; }

pub fn active() -> bool {
    ACTIVE.with(|a| a.borrow().is_some())
}
pub fn drill_kind() -> Option<String> {
    ACTIVE.with(|a| a.borrow().as_ref().and_then(|x| x.sess.drill_kind.clone()))
}
/// A fixed-length exercise is on screen (the drill timer does not apply).
pub fn fixed_here() -> bool {
    active() && drill_kind().is_none()
}
pub fn live_ms() -> f64 {
    let f = ACTIVE.with(|a| a.borrow().as_ref().map(|x| x.live.clone()));
    f.map(|f| f()).unwrap_or(0.0)
}

pub fn stop() {
    let a = ACTIVE.with(|a| a.borrow_mut().take());
    if let Some(a) = a {
        clear_interval(a.timer);
        clear_timeout(a.end_timer);
    }
    audio::metro_stop();
    audio::stop_speaking();
    with(|a| a.key_handler = None);
    set_focus_mode(false);
}

/// While an exercise is open, the background and the top bar are blurred and 50% darker.
fn set_focus_mode(on: bool) {
    if let Some(root) = document().document_element() {
        toggle_class(&root, "focus-typing", on);
        crate::cards::apply();
    }
}

/// Put the row you type in the middle of the window, and fit the keyboard below it.
pub fn place() {
    let q = |s: &str| document().query_selector(s).ok().flatten().and_then(|e| e.dyn_into::<HtmlElement>().ok());
    let (Some(tw), Some(row), Some(area)) = (q(".typing"), q(".tt-text"), q(".kb-area")) else { return };
    // the window height in the page's own pixels: app size (zoom) changes both the same way
    let probe = h("div").cls("vh-probe");
    let _ = tw.append_child(&probe.0);
    let height = probe.0.dyn_ref::<HtmlElement>().map(|p| p.offset_height()).unwrap_or(0) as f64;
    probe.0.remove();
    let top_of = |e: &HtmlElement| {
        let (mut y, mut cur) = (e.offset_top(), e.offset_parent());
        while let Some(p) = cur.and_then(|p| p.dyn_into::<HtmlElement>().ok()) {
            y += p.offset_top();
            cur = p.offset_parent();
        }
        y as f64
    };
    let style = tw.style();
    let _ = style.set_property("--mid", "0px");
    let _ = style.remove_property("--kb-w");
    let middle = top_of(&row) + row.offset_height() as f64 / 2.0;
    let _ = style.set_property("--mid", &format!("{}px", (height / 2.0 - middle).max(0.0).round()));
    if let Some(kb) = q(".kb-area .kb") {
        let (w, hh) = (kb.offset_width() as f64, kb.offset_height() as f64);
        let room = height - top_of(&area) - (area.offset_height() as f64 - hh) - 14.0;
        if hh > 0.0 && room < hh {
            let _ = style.set_property("--kb-w", &format!("{}px", (w * room / hh).max(440.0).round()));
        }
    }
}

pub fn fmt_kpm(w: f64) -> String {
    format!("{}", (w * 5.0).round() as i64)
}
pub fn kpm(w: f64) -> i64 {
    (w * 5.0).round() as i64
}
pub fn fmt_acc(a: f64) -> String {
    if a >= 99.95 {
        "100%".into()
    } else {
        format!("{:.1}%", (a * 10.0).round() / 10.0)
    }
}
pub fn fmt_clock(ms: f64) -> String {
    let s = (ms / 1000.0).round() as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn start(sess: Sess) {
    stop();
    let sess = Rc::new(sess);
    with(|a| a.view = "typing".into());
    let Some(view) = by_id("view") else { return };
    clear(&view);
    let _ = view.set_attribute("class", "view view-typing");
    set_focus_mode(true);
    build(&view, sess);
    place();
    set_timeout(400, place); // again when the fonts are there
    app::render_timer_chip();
    scroll_top();
}

struct Run {
    chars: Vec<char>,
    pos: usize,
    strokes: u32,
    errors: u32,
    start: f64,
    last: f64,
    active: f64,
    done: bool,
    final_ms: f64,
    typed: Vec<char>,
    hits: BTreeMap<char, u32>,
    misses: BTreeMap<char, u32>,
    miss_at: BTreeSet<usize>,
    err_t: i32,
}

/// Letters and the apostrophe make words; everything else separates them.
fn word_char(c: char) -> bool {
    c.is_ascii_alphabetic() || is_cyrillic(c) || c == '\''
}

fn build(view: &Element, sess: Rc<Sess>) {
    // an English text while the layout is Ukrainian (or the other way round) gets its own keyboard
    let (settings, layout) = with(|a| (a.state.settings.clone(), a.layout.for_text(&sess.text)));
    let mut chars: Vec<char> = clean_text(&sess.text, Some(&layout)).chars().collect();
    if chars.is_empty() {
        chars.push('.');
    }
    let text: String = chars.iter().collect();
    let stop_mode = settings.on_error != "continue";
    let limit = sess.time_limit * 1000.0;
    let run = Rc::new(RefCell::new(Run {
        chars: chars.clone(),
        pos: 0,
        strokes: 0,
        errors: 0,
        start: 0.0,
        last: 0.0,
        active: 0.0,
        done: false,
        final_ms: 0.0,
        typed: vec![],
        hits: BTreeMap::new(),
        misses: BTreeMap::new(),
        miss_at: BTreeSet::new(),
        err_t: 0,
    }));

    // header
    let dots = sess.dots.as_ref().map(|d| {
        h("span").cls("ex-dots").attr("aria-hidden", "true").kids(d.iter().enumerate().map(|(i, s)| {
            let mut c = "xd".to_string();
            if i == sess.dot {
                c.push_str(" cur");
            }
            if *s >= 1 {
                c.push_str(" ok");
            }
            h("span").cls(&c)
        }))
    });
    let back = {
        let act = sess.back_act.clone();
        h("a").cls("back").attr("href", &sess.back_href).child(icon("back")).txt(&sess.back_label).on("click", move |e| {
            if let Some(a) = &act {
                e.prevent_default();
                a();
            }
        })
    };
    let head = h("div").cls("ty-head").child(back.clone()).child(h("div").cls("ty-title").child(h("strong").txt(&sess.title)).opt((!sess.sub.is_empty()).then(|| h("span").cls("muted").txt(&sess.sub))).opt(dots));

    let listen = {
        let t = text.clone();
        h("button").cls("btn ghost small").attr("type", "button").attr("data-listen", "1").child(icon("speaker")).txt("Listen").click(move || audio::speak(&t))
    };
    let extra = sess.extra.clone().map(|x| {
        let act = x.act.clone();
        h("button").cls("btn danger-ghost small").attr("type", "button").child(icon("retry")).txt(&x.label).click(move || act())
    });
    let metro_dot = h("span").cls("metro-dot").attr("aria-hidden", "true");
    let metro_slot = h("span").cls("metro-slot");
    let on_beat: Rc<dyn Fn(bool)> = {
        let d = metro_dot.0.clone();
        Rc::new(move |accent: bool| {
            remove_class(&d, "on");
            remove_class(&d, "acc");
            let _ = d.dyn_ref::<web_sys::HtmlElement>().map(|h| h.offset_width());
            add_class(&d, "on");
            if accent {
                add_class(&d, "acc");
            }
        })
    };
    fn paint_metro(slot: Element, dot: Element, run: Rc<RefCell<Run>>, on_beat: Rc<dyn Fn(bool)>) {
        clear(&slot);
        let (s2, d2, r2, b2) = (slot.clone(), dot.clone(), run.clone(), on_beat.clone());
        let m = crate::options::metro_picker(
            Rc::new(move || {
                let w = with(|a| metro_wpm(&a.state));
                let (started, done) = {
                    let r = r2.borrow();
                    (r.start > 0.0, r.done)
                };
                if audio::metro_running() {
                    audio::metro_set_wpm(w);
                } else if started && !done && w > 0.0 {
                    audio::metro_start(w, b2.clone());
                }
                paint_metro(s2.clone(), d2.clone(), r2.clone(), b2.clone());
            }),
            false,
        );
        let _ = slot.append_child(&m.0);
        let _ = slot.append_child(&dot);
    }
    paint_metro(metro_slot.0.clone(), metro_dot.0.clone(), run.clone(), on_beat.clone());
    let note_row = h("div")
        .cls("ty-note")
        .child(match &sess.note {
            Some(n) => h("p").txt(n),
            None => h("p").cls("muted").txt("Type the text below. Keep your eyes on the screen."),
        })
        .child(h("div").cls("cta-row").child(metro_slot).child(listen).opt(extra));

    let inner = h("div").cls("tt-inner");
    let spans: Vec<Element> = chars
        .iter()
        .map(|c| {
            let s = h("span").cls(if *c == ' ' { "ch sp" } else { "ch" }).txt(&c.to_string());
            inner.0.append_child(&s.0).ok();
            s.0
        })
        .collect();
    let spans = Rc::new(spans);
    let one_line = settings.text_view != "box";
    let mut tcls = "tt-text".to_string();
    if one_line {
        tcls.push_str(" one-line");
    }
    if settings.type_font == "mono" {
        tcls.push_str(" font-mono");
    }
    let text_el = h("div").cls(&tcls).attr("role", "textbox").attr("aria-readonly", "true").attr("aria-label", &format!("Text to type: {text}")).attr("tabindex", "0").child(inner.clone());
    let stat_w = h("strong").txt("–");
    let stat_a = h("strong").txt("100%");
    let stat_t = h("strong").txt(&if limit > 0.0 { fmt_clock(limit) } else { "0:00".into() });
    let bar = h("span");
    let stats = h("div")
        .cls("tt-stats")
        .child(h("span").cls("stat").child(stat_w.clone()).child(h("span").txt("keys per minute")))
        .child(h("span").cls("stat").child(stat_a.clone()).child(h("span").txt("accuracy")))
        .child(h("span").cls("stat").child(stat_t.clone()).child(h("span").txt(if limit > 0.0 { "left" } else { "time" })))
        .child(h("span").cls("tt-prog").attr("aria-hidden", "true").child(bar.clone()));
    let bx = h("div").cls("tt-box").child(text_el.clone()).child(stats);
    let hint = h("p").cls("ty-hint").attr("aria-live", "off");
    let caps = h("span").cls("caps-chip").hidden(true).txt("Caps Lock is on");
    let banner = h("div").cls("layout-banner").hidden(true);
    let sink = h("textarea").cls("sink").attr("autocapitalize", "off").attr("autocomplete", "off").attr("autocorrect", "off").attr("spellcheck", "false").attr("aria-label", "Typing input");
    let touch = {
        let s = sink.0.clone();
        h("button").cls("btn ghost small touch-btn").attr("type", "button").child(icon("keyboard")).txt("Tap to type").click(move || focus(&s))
    };
    let kb = settings.show_kb.then(|| Keyboard::new(&layout, None));
    let layout_note = h("p").cls("small muted layout-note").txt(&format!("Keyboard: {} · ", layout.name)).child(h("a").attr("href", "#options").txt("change"));
    let result = h("div").cls("result").hidden(true).attr("aria-live", "polite");
    let kb_area = h("div").cls(if kb.is_some() { "kb-area" } else { "kb-area no-kb" }).opt(kb.as_ref().map(|k| k.el.clone())).child(layout_note);
    let tw = h("div").cls("wrap typing").child(head).child(note_row).child(banner.clone()).child(bx.clone()).child(h("div").cls("hint-row").child(hint.clone()).child(caps.clone()).child(touch.clone())).child(result.clone()).child(kb_area).child(sink.clone());
    view.append_child(&tw.0).ok();

    let script = layout.script();
    let layout = Rc::new(layout);
    // ── painting ──
    let paint_cursor: Rc<dyn Fn()> = {
        let (run, spans, kb, hint, layout, inner, text_el) = (run.clone(), spans.clone(), kb.clone(), hint.0.clone(), layout.clone(), inner.0.clone(), text_el.0.clone());
        Rc::new(move || {
            let r = run.borrow();
            for s in spans.iter() {
                remove_class(s, "cur");
            }
            if r.pos < spans.len() {
                add_class(&spans[r.pos], "cur");
            }
            let ch = r.chars.get(r.pos).copied();
            let target = ch.and_then(|c| layout.key_for(c));
            if let Some(k) = &kb {
                k.highlight(target);
            }
            clear(&hint);
            if let Some(ch) = ch {
                let mut parts: Vec<El> = vec![];
                if ch == ' ' {
                    parts.push(keycap("Space", "wide"));
                    parts.push(finger_chip("th"));
                } else if let Some(t) = target {
                    parts.push(keycap(&ch.to_string(), ""));
                    parts.push(finger_chip(t.finger));
                    if let (true, Some(sc), Some(sf)) = (t.shift, t.shift_code, t.shift_finger) {
                        let _ = hint.append_with_str_1("");
                        parts.push(h("span").txt(" + "));
                        parts.push(keycap(if sc == "ShiftLeft" { "left Shift" } else { "right Shift" }, "wide"));
                        parts.push(finger_chip(sf));
                    }
                } else {
                    parts.push(keycap(&ch.to_string(), ""));
                }
                let _ = hint.append_with_str_1("Next: ");
                for (i, p) in parts.into_iter().enumerate() {
                    if i > 0 {
                        let _ = hint.append_with_str_1(" ");
                    }
                    let _ = hint.append_child(&p.0);
                }
            }
            // scroll: the cursor stays in the middle; the text slides left under it
            let idx = r.pos.min(spans.len().saturating_sub(1));
            if let (Some(sp), Some(inner)) = (spans.get(idx).and_then(|s| s.dyn_ref::<web_sys::HtmlElement>()), inner.dyn_ref::<web_sys::HtmlElement>()) {
                let te = text_el.dyn_ref::<web_sys::HtmlElement>().unwrap();
                if one_line {
                    let anchor = te.client_width() as f64 * 0.5;
                    let x = sp.offset_left() as f64 + if r.pos >= spans.len() { sp.offset_width() as f64 } else { 0.0 };
                    let _ = inner.style().set_property("transform", &format!("translate3d({}px, 0, 0)", (anchor - x).round()));
                } else {
                    let line_h = sp.offset_height() as f64;
                    let top = sp.offset_top() as f64;
                    let shift = (top - line_h * if top > line_h * 1.5 { 1.0 } else { 0.0 }).max(0.0);
                    let _ = inner.style().set_property("transform", &format!("translateY({}px)", -shift));
                }
            }
        })
    };
    let cur_ms = {
        let run = run.clone();
        Rc::new(move || {
            let r = run.borrow();
            if r.start == 0.0 {
                return 0.0;
            }
            if limit > 0.0 {
                return if r.done { r.final_ms } else { (perf_now() - r.start).min(limit) };
            }
            r.active + if r.done { 0.0 } else { (perf_now() - r.last).min(3000.0) }
        })
    };
    let correct_count = {
        let run = run.clone();
        Rc::new(move || {
            let r = run.borrow();
            if stop_mode {
                r.pos
            } else {
                (0..r.pos).filter(|i| r.typed.get(*i) == r.chars.get(*i)).count()
            }
        })
    };
    let update_stats: Rc<dyn Fn(bool)> = {
        let (run, cur_ms, correct_count, w, a, t, bar) = (run.clone(), cur_ms.clone(), correct_count.clone(), stat_w.0.clone(), stat_a.0.clone(), stat_t.0.clone(), bar.0.clone());
        Rc::new(move |fin: bool| {
            let ms = cur_ms();
            let sp = wpm(correct_count(), ms);
            let (started, pos, strokes, errors, len) = {
                let r = run.borrow();
                (r.start > 0.0, r.pos, r.strokes, r.errors, r.chars.len())
            };
            let acc = if strokes > 0 { (strokes - errors) as f64 / strokes as f64 * 100.0 } else { 100.0 };
            set_text(&w, &if started && (fin || ms >= 4000.0 || (pos >= 6 && ms >= 1500.0)) { fmt_kpm(sp) } else { "–".into() });
            set_text(&a, &fmt_acc(acc));
            set_text(&t, &if limit > 0.0 { fmt_clock((limit - ms).max(0.0)) } else { fmt_clock(ms) });
            let pct = if limit > 0.0 { (ms / limit * 100.0).round() } else { (pos as f64 / len as f64 * 100.0).round() };
            if let Some(b) = bar.dyn_ref::<web_sys::HtmlElement>() {
                let _ = b.style().set_property("width", &format!("{pct}%"));
            }
        })
    };

    // ── finishing ──
    let finish: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>> = Rc::new(RefCell::new(None));
    let restart: Rc<dyn Fn()> = {
        let sess = sess.clone();
        Rc::new(move || {
            let s = Sess {
                kind: sess.kind.clone(),
                drill_kind: sess.drill_kind.clone(),
                title: sess.title.clone(),
                sub: sess.sub.clone(),
                dots: sess.dots.clone(),
                dot: sess.dot,
                text: sess.text.clone(),
                note: sess.note.clone(),
                target: sess.target,
                time_limit: sess.time_limit,
                back_label: sess.back_label.clone(),
                back_href: sess.back_href.clone(),
                back_act: sess.back_act.clone(),
                extra: sess.extra.clone(),
                complete: sess.complete.clone(),
            };
            start(s);
        })
    };
    let result_keys: Rc<RefCell<Option<(Rc<dyn Fn()>, Rc<dyn Fn()>)>>> = Rc::new(RefCell::new(None));
    {
        let (run, spans, kb, hint, sess, result, bx, tw, correct_count, update_stats, restart, result_keys) =
            (run.clone(), spans.clone(), kb.clone(), hint.0.clone(), sess.clone(), result.0.clone(), bx.0.clone(), tw.0.clone(), correct_count.clone(), update_stats.clone(), restart.clone(), result_keys.clone());
        *finish.borrow_mut() = Some(Rc::new(move |time_up: bool| {
            let st = {
                let mut r = run.borrow_mut();
                if r.done {
                    return;
                }
                let ms0 = if limit > 0.0 { if time_up { limit } else { (perf_now() - r.start).min(limit) } } else { 0.0 };
                r.done = true;
                r.final_ms = ms0;
                let ms = if limit > 0.0 { ms0.max(1000.0) } else { r.active.max(1000.0) };
                (ms, r.pos)
            };
            audio::metro_stop();
            ACTIVE.with(|a| {
                if let Some(a) = a.borrow().as_ref() {
                    clear_interval(a.timer);
                    clear_timeout(a.end_timer);
                }
            });
            for s in spans.iter() {
                remove_class(s, "cur");
            }
            if let Some(k) = &kb {
                k.highlight(None);
            }
            clear(&hint);
            let (ms, pos) = st;
            // Which words were typed with a mistake. A slip only on a weak key is not held against the word.
            let weak: BTreeSet<char> = with(|a| pg::weak_keys_in(&a.state, script, 6)).iter().flat_map(|k| [k.c].into_iter().chain(k.c.to_lowercase())).collect();
            let stats = {
                let r = run.borrow();
                let mut words: BTreeMap<String, WordStat> = BTreeMap::new();
                let mut i = 0;
                let n = r.chars.len();
                while i < n {
                    if !word_char(r.chars[i]) {
                        i += 1;
                        continue;
                    }
                    let a = i;
                    while i < n && word_char(r.chars[i]) {
                        i += 1;
                    }
                    let b = i;
                    if b > pos {
                        break;
                    }
                    let w: String = r.chars[a..b].iter().collect::<String>().to_lowercase();
                    let w = w.trim_matches('\'').to_string();
                    if w.chars().count() < 2 {
                        continue;
                    }
                    let (mut bad, mut counted) = (false, false);
                    for j in a..b {
                        if r.miss_at.contains(&j) {
                            bad = true;
                            if !weak.contains(&r.chars[j]) {
                                counted = true;
                            }
                        }
                    }
                    let e = words.entry(w).or_default();
                    if bad {
                        e.bad += 1;
                        e.run = 0;
                    } else {
                        e.ok += 1;
                        e.run += 1;
                    }
                    e.best_run = e.best_run.max(e.run);
                    if !bad {
                        e.log.push('o');
                    } else if counted {
                        e.log.push('x');
                    }
                }
                let acc = if r.strokes > 0 { (r.strokes - r.errors) as f64 / r.strokes as f64 * 100.0 } else { 100.0 };
                SessionStats { wpm: wpm(correct_count(), ms), acc, ms, chars: if limit > 0.0 { pos } else { r.chars.len() }, hits: r.hits.clone(), misses: r.misses.clone(), time_up, words: Some(words) }
            };
            let stars_n = stars(stats.acc, stats.wpm, sess.target);
            let mut out = (sess.complete)(&stats, stars_n);
            add_class(&tw, "is-done");
            // result
            let titles = ["Almost! You need 90% accuracy for a star.", "Good. Now aim for more accuracy.", "Well done!", "Excellent!"];
            let learned = with(|a| std::mem::take(&mut a.newly_learned));
            if !learned.is_empty() {
                out.message = Some(format!("New strong words: {}. You typed them right on 5 different days!", learned.join(", ")));
            }
            if time_up {
                out.message = Some(format!("Time is up! You typed {} words in {}.", (correct_count() as f64 / 5.0).round(), fmt_clock(stats.ms)));
            }
            let mut miss: Vec<(char, u32)> = stats.misses.iter().map(|(c, n)| (*c, *n)).collect();
            miss.sort_by(|a, b| b.1.cmp(&a.1));
            miss.truncate(6);
            let primary = out.primary.clone().unwrap_or_else(|| {
                let r = restart.clone();
                Action { label: "Again".into(), act: Rc::new(move || r()) }
            });
            let secondary = out.secondary.clone();
            clear(&result);
            let res = h("div")
                .child(
                    h("div")
                        .cls("res-top")
                        .child(h("div").child(h("h2").txt(titles[stars_n as usize])).child(star_row(stars_n, 3)))
                        .child(
                            h("div")
                                .cls("res-nums")
                                .child(h("span").cls("rn").child(h("strong").txt(&fmt_kpm(stats.wpm))).child(h("span").txt("keys per minute")))
                                .child(h("span").cls("rn").child(h("strong").txt(&fmt_acc(stats.acc))).child(h("span").txt("accuracy")))
                                .child(h("span").cls("rn").child(h("strong").txt(&fmt_clock(stats.ms))).child(h("span").txt("time"))),
                        ),
                )
                .child(if miss.is_empty() {
                    h("p").cls("res-miss").txt("No mistakes. Great control!")
                } else {
                    h("p").cls("res-miss").txt("Practice these keys: ").kids(miss.iter().map(|(c, n)| {
                        h("span").cls("miss").child(keycap(&key_label(*c), if *c == ' ' { "wide" } else { "" })).txt(&format!("×{n}"))
                    }))
                })
                .opt(out.record.as_ref().map(|(new, t)| h("p").cls(if *new { "res-record new" } else { "res-record" }).txt(t)))
                .child(h("p").cls("small muted").txt(&format!("3 stars: 97% accuracy and {} keys per minute.", kpm(sess.target))))
                .opt(out.lesson_done.as_ref().map(|en| h("div").cls("res-lesson").child(h("strong").txt("Lesson complete!")).txt(" You learned: ").child(h("span").cls("tag en").txt(if with(|a| a.layout.script()) == Script::Ukrainian { "Tip" } else { "English" })).txt(en)))
                .opt(out.message.as_ref().map(|m| h("p").txt(m)))
                .child(
                    h("div")
                        .cls("res-actions")
                        .opt(out.third.clone().map(|t| h("button").cls("btn ghost").attr("type", "button").txt(&t.label).click(move || (t.act)())))
                        .opt(secondary.clone().map(|s| {
                            let act = s.act.clone();
                            h("button").cls("btn ghost").attr("type", "button").child(icon("retry")).txt(&s.label).click(move || act())
                        }))
                        .child({
                            let act = primary.act.clone();
                            h("button").cls("btn primary").attr("type", "button").txt(&primary.label).child(h("span").cls("kbd-hint").txt("Enter")).click(move || act())
                        }),
                );
            for c in [res.0.first_element_child(), res.0.children().item(1)] {
                let _ = c;
            }
            while let Some(c) = res.0.first_child() {
                let _ = result.append_child(&c);
            }
            set_hidden(&result, false);
            if result.get_bounding_client_rect().bottom() > window().inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(f64::MAX) {
                scroll_into_view_center(&result);
            }
            add_class(&bx, "finished");
            *result_keys.borrow_mut() = Some((primary.act.clone(), secondary.map(|s| s.act).unwrap_or_else(|| restart.clone())));
            update_stats(true);
        }));
    }
    let finish_fn = finish.borrow().clone().unwrap();

    // ── input ──
    let input: Rc<dyn Fn(char, Option<String>)> = {
        let (run, spans, text_el, kb, paint_cursor, update_stats, finish_fn, settings, on_beat) = (run.clone(), spans.clone(), text_el.0.clone(), kb.clone(), paint_cursor.clone(), update_stats.clone(), finish_fn.clone(), settings.clone(), on_beat.clone());
        Rc::new(move |ch: char, code: Option<String>| {
            let now = perf_now();
            let (ok, finished, first) = {
                let mut r = run.borrow_mut();
                if r.done {
                    return;
                }
                let mut first = false;
                if r.start == 0.0 {
                    r.start = now;
                    r.last = now;
                    first = true;
                } else {
                    r.active += (now - r.last).min(3000.0);
                    r.last = now;
                }
                let pos = r.pos;
                let expected = r.chars[pos];
                r.strokes += 1;
                let ok = ch == expected;
                if !ok {
                    r.errors += 1;
                    if r.miss_at.insert(pos) {
                        *r.misses.entry(expected).or_insert(0) += 1;
                    }
                } else if !r.miss_at.contains(&pos) || stop_mode {
                    *r.hits.entry(expected).or_insert(0) += 1;
                }
                if stop_mode {
                    if ok {
                        add_class(&spans[pos], "done");
                        r.pos += 1;
                        remove_class(&text_el, "flash-err");
                    } else {
                        add_class(&spans[pos], "slip");
                        // no shaking: the cursor turns red for a moment instead
                        add_class(&text_el, "flash-err");
                        clear_timeout(r.err_t);
                        let te = text_el.clone();
                        r.err_t = set_timeout(600, move || remove_class(&te, "flash-err"));
                    }
                } else {
                    if r.typed.len() <= pos {
                        r.typed.resize(pos + 1, '\0');
                    }
                    r.typed[pos] = ch;
                    add_class(&spans[pos], if ok { "done" } else { "bad" });
                    r.pos += 1;
                }
                (ok, r.pos >= r.chars.len(), first)
            };
            if first {
                let w = with(|a| metro_wpm(&a.state));
                if w > 0.0 {
                    audio::metro_start(w, on_beat.clone());
                }
                if limit > 0.0 {
                    let f = finish_fn.clone();
                    let id = set_timeout(limit as i32, move || f(true));
                    ACTIVE.with(|a| {
                        if let Some(a) = a.borrow_mut().as_mut() {
                            clear_timeout(a.end_timer);
                            a.end_timer = id;
                        }
                    });
                }
            }
            if let (Some(k), Some(c)) = (&kb, &code) {
                k.flash(c, ok);
            }
            if settings.sound == "all" && ok {
                audio::click();
            }
            if settings.sound != "off" && !ok {
                audio::error();
            }
            if finished {
                finish_fn(false);
                return;
            }
            paint_cursor();
            update_stats(false);
        })
    };
    let backspace: Rc<dyn Fn()> = {
        let (run, spans, paint_cursor, update_stats) = (run.clone(), spans.clone(), paint_cursor.clone(), update_stats.clone());
        Rc::new(move || {
            {
                let mut r = run.borrow_mut();
                if r.done || stop_mode || r.pos == 0 {
                    return;
                }
                r.pos -= 1;
                let p = r.pos;
                r.typed.truncate(p);
                remove_class(&spans[p], "done");
                remove_class(&spans[p], "bad");
            }
            paint_cursor();
            update_stats(false);
        })
    };

    // Suggest another layout when the keys pressed don't match the chosen one.
    let observe: Rc<dyn Fn(&KeyboardEvent)> = {
        let (banner, layout, restart) = (banner.0.clone(), layout.clone(), restart.clone());
        Rc::new(move |e: &KeyboardEvent| {
            let key: String = e.key().chars().map(plain_char).collect();
            if e.code().is_empty() || key.chars().count() != 1 || e.get_modifier_state("CapsLock") || e.get_modifier_state("AltGraph") {
                return;
            }
            // The Mac itself is set to the other alphabet: only the Mac's own switch helps.
            let other = key.chars().any(|c| !layout.script().fits(c));
            if other || banner.class_list().contains("input-source") {
                with(|a| a.obs.clear());
                clear(&banner);
                set_hidden(&banner, !other);
                if other {
                    add_class(&banner, "input-source");
                    let (now_is, want) = if layout.script() == Script::Ukrainian { ("English", "Ukrainian") } else { ("Ukrainian", "English") };
                    let _ = banner.append_child(&h("p").txt("Your Mac is typing ").txt(now_is).txt(" letters. Switch it to ").child(h("strong").txt(want)).txt(" with Control + Space or the globe key.").0);
                } else {
                    remove_class(&banner, "input-source");
                }
                return;
            }
            let obs = with(|a| {
                a.obs.insert(format!("{}|{}", e.code(), if e.shift_key() { 1 } else { 0 }), key.clone());
                a.obs.clone()
            });
            let res = match_presets(&obs);
            let cur = res.get(&layout.id).copied().unwrap_or((0, 0));
            let dismissed = with(|a| a.state.dismissed.contains_key(&format!("layout-{}", layout.id)));
            if cur.1 < 2 || !is_hidden(&banner) || dismissed {
                return;
            }
            let mut cands: Vec<(&String, &(u32, u32))> = res.iter().filter(|(id, r)| **id != layout.id && script_of(id) == layout.script() && r.1 == 0 && r.0 >= 3).collect();
            cands.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
            let Some((id, _)) = cands.first() else { return };
            let id = id.to_string();
            clear(&banner);
            let name = preset_name(&id);
            let switch = {
                let (id, restart) = (id.clone(), restart.clone());
                h("button").cls("btn primary small").attr("type", "button").txt("Switch").click(move || {
                    app::set_layout(&id);
                    restart();
                })
            };
            let keep = {
                let (b, lid) = (banner.clone(), layout.id.clone());
                h("button").cls("btn ghost small").attr("type", "button").txt(&format!("Keep {}", layout.name)).click(move || {
                    set_hidden(&b, true);
                    with(|a| a.state.dismissed.insert(format!("layout-{lid}"), serde_json::json!(1)));
                    app::save_state();
                })
            };
            let _ = banner.append_child(&h("p").txt("Your keyboard types like ").child(h("strong").txt(&name)).txt(". Switch the on-screen keyboard to match?").0);
            let _ = banner.append_child(&h("div").cls("cta-row").child(switch).child(keep).0);
            set_hidden(&banner, false);
        })
    };

    // Esc leaves the exercise, the same as the back link at the top.
    let leave: Rc<dyn Fn()> = {
        let b = back.0.clone();
        Rc::new(move || {
            if let Some(a) = b.dyn_ref::<web_sys::HtmlElement>() {
                a.click();
            }
        })
    };
    let handler: Rc<dyn Fn(&KeyboardEvent)> = {
        let (run, caps, hint, input, backspace, observe, leave, result_keys) = (run.clone(), caps.0.clone(), hint.0.clone(), input.clone(), backspace.clone(), observe.clone(), leave.clone(), result_keys.clone());
        Rc::new(move |e: &KeyboardEvent| {
            set_hidden(&caps, !e.get_modifier_state("CapsLock"));
            let done = run.borrow().done;
            let k = e.key();
            if done {
                if k == "Enter" {
                    e.prevent_default();
                    let a = result_keys.borrow().as_ref().map(|x| x.0.clone());
                    if let Some(a) = a {
                        a();
                    }
                } else if k == "Escape" {
                    e.prevent_default();
                    leave();
                }
                return;
            }
            if e.ctrl_key() || e.meta_key() {
                return;
            }
            if e.alt_key() && !e.get_modifier_state("AltGraph") {
                return;
            }
            match k.as_str() {
                "Escape" => {
                    e.prevent_default();
                    leave();
                    return;
                }
                "Backspace" => {
                    e.prevent_default();
                    backspace();
                    return;
                }
                "Tab" => return,
                "Enter" => {
                    e.prevent_default();
                    return;
                }
                "Dead" => {
                    set_text(&hint, "That key only adds an accent. Type the character shown.");
                    return;
                }
                _ => {}
            }
            if e.is_composing() || k.chars().count() != 1 {
                return;
            }
            e.prevent_default();
            if let Some(a) = document().active_element() {
                if a.tag_name() == "BUTTON" {
                    if let Some(b) = a.dyn_ref::<web_sys::HtmlElement>() {
                        let _ = b.blur();
                    }
                }
            }
            observe(e);
            input(plain_char(k.chars().next().unwrap()), Some(e.code()));
        })
    };
    with(|a| a.key_handler = Some(handler));
    {
        let input = input.clone();
        let s = sink.0.clone();
        let _ = sink.on("input", move |_| {
            let v = input_value(&s);
            if let Some(t) = s.dyn_ref::<web_sys::HtmlTextAreaElement>() {
                t.set_value("");
            }
            for ch in v.chars().filter(|c| *c != '\n') {
                input(plain_char(ch), None);
            }
        });
    }
    let coarse = window().match_media("(hover: none) and (pointer: coarse)").ok().flatten().map(|m| m.matches()).unwrap_or(false);
    set_hidden(&touch.0, !coarse);
    {
        let (pc, us, te) = (paint_cursor.clone(), update_stats.clone(), text_el.0.clone());
        raf(move || {
            pc();
            us(false);
            if let Some(h) = te.dyn_ref::<web_sys::HtmlElement>() {
                let o = web_sys::FocusOptions::new();
                o.set_prevent_scroll(true);
                let _ = h.focus_with_options(&o);
            }
        });
    }
    {
        let pc = paint_cursor.clone();
        set_timeout(300, move || pc()); // again after fonts load
    }
    let timer = {
        let (run, us) = (run.clone(), update_stats.clone());
        set_interval(250, move || {
            let (s, d) = {
                let r = run.borrow();
                (r.start > 0.0, r.done)
            };
            if s && !d {
                us(false);
            }
        })
    };
    let live: Rc<dyn Fn() -> f64> = {
        let (run, cm) = (run.clone(), cur_ms.clone());
        Rc::new(move || {
            let (s, d) = {
                let r = run.borrow();
                (r.start > 0.0, r.done)
            };
            if s && !d {
                cm()
            } else {
                0.0
            }
        })
    };
    ACTIVE.with(|a| *a.borrow_mut() = Some(Active { sess, timer, end_timer: 0, live }));
    let _ = Layout::build; // keep the import used on all targets
}
