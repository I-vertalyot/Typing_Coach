//! Starting exercises (lessons, drills, static lessons, your texts) and saving their results.

use crate::app::{self, go, rnd, save_state, with, with_cx};
use crate::dom::*;
use crate::typing::{self, fmt_kpm, Action, Outcome, Sess};
use std::collections::BTreeSet;
use typing_core::content::{content_for, LibraryLesson};
use typing_core::course::allowed_chars;
use typing_core::drills::make_drill;
use typing_core::progress::{self as pg, SessionStats};
use typing_core::layout::Script;
use typing_core::modes::{self, Mode};
use typing_core::newline::new_line;
use typing_core::state::{ExRec, State, Text};
use typing_core::text::round1;

fn uid(prefix: &str) -> String {
    format!("{prefix}{}{}", (rnd() * 1e9) as u64, (now() as u64) % 100_000)
}

/// Save a finished exercise; returns nothing, but remembers new strong words for the result screen.
fn record(kind: &str, r: &str, title: &str, st: &SessionStats) {
    let id = uid("s");
    let learned = with_cx(|s, cx| pg::record_session(s, cx, kind, r, title, st, id));
    if !learned.is_empty() {
        with(|a| a.newly_learned.extend(learned));
    }
    save_state();
}

fn best(rec: Option<ExRec>, stars: u8, st: &SessionStats) -> ExRec {
    let p = rec.unwrap_or_default();
    ExRec { s: p.s.max(stars as f64), w: p.w.max(round1(st.wpm)), a: p.a.max(round1(st.acc)) }
}

// ───────────── Learn lessons ─────────────

/// "Record: 261 KPM. 4% faster than last time." Call before the new result is saved.
fn compare(kind: &str, r: &str, best_before: f64, st: &SessionStats) -> Option<(bool, String)> {
    let w = round1(st.wpm);
    let last = with(|a| pg::last_speed(&a.state, kind, r)).filter(|l| *l > 0.0);
    if best_before <= 0.0 {
        return Some((true, format!("Your first record here: {} KPM.", fmt_kpm(w))));
    }
    let trend = last.map(|l| match ((w / l - 1.0) * 100.0).round() as i64 {
        0 => " The same speed as last time.".to_string(),
        d if d > 0 => format!(" {d}% faster than last time."),
        d => format!(" {}% slower than last time.", -d),
    });
    let new = w > best_before;
    let text = if new { format!("New record: {} KPM! Before: {}.", fmt_kpm(w), fmt_kpm(best_before)) } else { format!("Record: {} KPM.", fmt_kpm(best_before)) };
    Some((new, text + &trend.unwrap_or_default()))
}

/// Save the best result of a one-line exercise and count it.
fn finish_line(rec_id: &str, count_key: &str, stars: u8, st: &SessionStats) {
    with(|a| {
        let rec = a.state.lessons.entry(rec_id.to_string()).or_default();
        let prev = rec.ex.get(&0).copied();
        rec.ex.insert(0, best(prev, stars, st));
        if stars >= 1 {
            let times = pg::done_times(&a.state, count_key);
            let dev = a.dev.clone();
            pg::bump_done(&mut a.state, &dev, count_key, times);
        }
    });
}

pub fn best_speed(rec_id: &str) -> f64 {
    with(|a| a.state.lessons.get(rec_id).and_then(|r| r.ex.get(&0)).map(|e| e.w).unwrap_or(0.0))
}

/// The line of a lesson: your own new words (kept on this device), or the standard one. True: new words.
pub fn lesson_line(li: usize) -> (String, bool) {
    with(|a| {
        let l = &a.course[li];
        let standard = l.ex.first().map(|e| e.t.clone()).unwrap_or_default();
        let saved = window().local_storage().ok().flatten().and_then(|s| s.get_item(&line_key(&l.id)).ok().flatten()).unwrap_or_default();
        // another keyboard layout may not have the same signs
        let allowed = allowed_chars(&a.course, li as isize);
        if !saved.is_empty() && saved.chars().all(|c| allowed.contains(&c)) { (saved, true) } else { (standard, false) }
    })
}

fn line_key(id: &str) -> String {
    format!("tt.line.{id}")
}

pub fn make_new_line(li: usize) {
    let (key, line) = with(|a| (line_key(&a.course[li].id), new_line(&a.layout, &a.course, li, &mut rnd)));
    if let Ok(Some(s)) = window().local_storage() {
        let _ = s.set_item(&key, &line);
    }
}

pub fn standard_line(li: usize) {
    if let Ok(Some(s)) = window().local_storage() {
        let _ = s.remove_item(&line_key(&with(|a| a.course[li].id.clone())));
    }
}

/// A lesson is one line: patterns with the new keys, then words with them.
pub fn start_lesson(li: usize) {
    let (l, target, n_lessons) = with(|a| {
        let l = a.course[li].clone();
        let t = pg::target_for(&a.state, l.wpm);
        (l, t, a.course.len())
    });
    let Some(mut e) = l.ex.first().cloned() else { return };
    e.t = lesson_line(li).0;
    let (lid, title, en) = (l.id.clone(), l.title.clone(), l.en.h.clone());
    let mut s = Sess::new("lesson", &l.title, e.t.clone(), move |st, stars| {
        let before = with(|a| pg::lesson_info(&a.state, &a.course[li]).complete);
        let r = format!("{lid}:0");
        let rec = compare("lesson", &r, best_speed(&lid), st);
        finish_line(&lid, &format!("c_{lid}"), stars, st);
        // key patterns are not words: they never become weak words
        let mut st = st.clone();
        if let Some(w) = st.words.as_mut() {
            w.retain(|w, _| !pg::is_pattern(w));
        }
        record("lesson", &r, &format!("Lesson {}: {}", li + 1, title), &st);
        let again = Action::new("Try again", move || start_lesson(li));
        // Enter starts the next lesson at once; after the last one come the phrases
        let next = if li + 1 < n_lessons { Action::new("Next lesson", move || start_lesson(li + 1)) } else { Action::new("Next: Phrases", || start_mode(Mode::Phrases)) };
        let fresh = Action::new("New words", move || {
            make_new_line(li);
            start_lesson(li);
        });
        Outcome { primary: Some(next), secondary: Some(again), third: Some(fresh), record: rec, lesson_done: (!before && stars >= 1).then(|| en.clone()), ..Default::default() }
    });
    s.sub = format!("Lesson {} of {}", li + 1, n_lessons);
    s.note = e.n.clone();
    s.target = target;
    s.back_label = format!("Lesson {}", li + 1);
    s.back_href = format!("#lesson-{}", li + 1);
    set_page(&s.back_href);
    typing::start(s);
}

// ───────────── Phrases, letters from phrases, all symbols ─────────────

pub fn mode_title(m: Mode) -> &'static str {
    match m {
        Mode::Phrases => "Phrases",
        Mode::Letters => "Letters from phrases",
        Mode::Symbols => "All symbols",
    }
}

/// Each alphabet has its own record ("mode-phrases", "mode-ua-phrases").
pub fn mode_key(m: Mode) -> String {
    match with(|a| a.layout.script()) {
        Script::Latin => m.id().to_string(),
        Script::Ukrainian => format!("ua-{}", m.id()),
    }
}

/// Phrases typed in this round, on this device.
fn seen_phrases(key: &str) -> Vec<usize> {
    window().local_storage().ok().flatten().and_then(|s| s.get_item(key).ok().flatten()).unwrap_or_default().split(',').filter_map(|x| x.parse().ok()).collect()
}

/// The page behind the exercise, without opening it: lessons can follow each other directly.
fn set_page(hash: &str) {
    if let Ok(h) = window().history() {
        let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(hash));
    }
}

pub fn start_mode(m: Mode) {
    set_page("#learn");
    let mut r = rnd;
    let layout = with(|a| a.layout.clone());
    let all = &content_for(layout.script()).phrases;
    let text = match m {
        Mode::Phrases => {
            let store = format!("tt.seen.{}", mode_key(m));
            let mut seen = seen_phrases(&store);
            let t = modes::phrases(all, &mut seen, &mut r);
            if let Ok(Some(s)) = window().local_storage() {
                let _ = s.set_item(&store, &seen.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","));
            }
            t
        }
        Mode::Letters => modes::letters(&modes::phrases(all, &mut vec![], &mut r), &mut r),
        Mode::Symbols => modes::symbols(&layout, &mut r),
    };
    let key = mode_key(m);
    let target = with(|a| pg::target_for(&a.state, match m { Mode::Phrases => 20.0, Mode::Letters => 14.0, Mode::Symbols => 9.0 }));
    let mut s = Sess::new("mode", mode_title(m), text, move |st, stars| {
        let id = format!("mode-{key}");
        let rec = compare("mode", &key, best_speed(&id), st);
        finish_line(&id, &format!("m_{key}"), stars, st);
        let mut st = st.clone();
        if m != Mode::Phrases {
            st.words = None; // random letters are not words
        }
        record("mode", &key, mode_title(m), &st);
        Outcome { primary: Some(Action::new(if m == Mode::Phrases { "New phrases" } else { "New line" }, move || start_mode(m))), secondary: Some(Action::new("Back to Learn", || go("#learn"))), record: rec, ..Default::default() }
    });
    s.sub = "One line".into();
    s.target = target;
    s.back_label = "Learn".into();
    s.back_href = "#learn".into();
    typing::start(s);
}

// ───────────── Static lessons ─────────────

/// The part where you stopped in a static lesson.
fn library_part(l: &LibraryLesson) -> usize {
    with(|a| a.state.text_prog.get(&format!("lib:{}", l.id)).map(|p| p.next as usize).unwrap_or(0))
}

pub fn start_library(l: LibraryLesson, pi: usize) {
    let (parts, target, dots) = with(|a| {
        let parts = pg::parts_of(&l.text, &a.layout);
        let rec = a.state.lessons.get(&format!("lib-{}", l.id));
        let dots = (0..parts.len()).map(|i| rec.and_then(|r| r.ex.get(&(i as u32))).map(|e| e.s as i32).unwrap_or(-1)).collect::<Vec<_>>();
        (parts, pg::target_for(&a.state, 20.0), dots)
    });
    if parts.is_empty() {
        toast("This lesson has no characters your keyboard can type.");
        return;
    }
    let pi = pi.min(parts.len() - 1);
    let n = parts.len();
    let last = pi == n - 1;
    let text = parts[pi].clone();
    let l2 = l.clone();
    let mut s = Sess::new("library", &l.title, text, move |st, stars| {
        let id = l2.id.clone();
        let before = with(|a| a.state.lessons.get(&format!("lib-{id}")).and_then(|r| r.ex.get(&(pi as u32))).map(|e| e.w).unwrap_or(0.0));
        let rec = compare("library", &format!("{id}:{pi}"), before, st);
        with(|a| {
            let rec = a.state.lessons.entry(format!("lib-{id}")).or_default();
            let prev = rec.ex.get(&(pi as u32)).copied();
            rec.ex.insert(pi as u32, best(prev, stars, st));
            if stars >= 1 {
                pg::set_pos(&mut a.state, &format!("lib:{id}"), if last { 0 } else { pi + 1 }, now());
            }
            if last && stars >= 1 {
                let times = pg::lib_info(&a.state, &l2, &a.layout).times;
                let dev = a.dev.clone();
                pg::bump_done(&mut a.state, &dev, &format!("l_{id}"), times);
            }
        });
        record("library", &format!("{id}:{pi}"), &format!("Static lesson: {}", l2.title), st);
        let back = Action::new("Back to Practice", || go("#library"));
        let l3 = l2.clone();
        let again = Action::new("Try again", move || start_library(l3.clone(), pi));
        if !last {
            let l3 = l2.clone();
            return Outcome {
                primary: Some(Action::new(&format!("Continue: part {} of {n}", pi + 2), move || start_library(l3.clone(), pi + 1))),
                secondary: Some(if stars == 0 { again } else { Action { label: "Stop for today".into(), act: back.act.clone() } }),
                third: (stars == 0).then_some(back),
                record: rec,
                message: (stars >= 1).then(|| format!("Part {} of {n} done. Continue now, or stop for today and continue from part {} next time.", pi + 1, pi + 2)),
                ..Default::default()
            };
        }
        // the next static lesson in the list, and after the last one the first
        let list = with(|a| pg::all_lessons(&a.state));
        let at = list.iter().position(|x| x.id == l2.id).unwrap_or(0);
        match list.get((at + 1) % list.len().max(1)).filter(|x| x.id != l2.id).cloned() {
            Some(x) => Outcome { primary: Some(Action::new(&format!("Next: {}", x.title), move || start_library(x.clone(), library_part(&x)))), secondary: Some(again), third: Some(back), record: rec, ..Default::default() },
            None => Outcome { primary: Some(again), secondary: Some(back), record: rec, ..Default::default() },
        }
    });
    s.sub = if n > 1 { format!("Part {} of {n}", pi + 1) } else { "Static lesson".into() };
    if n > 1 && n <= 12 {
        s.dots = Some(dots);
        s.dot = pi;
    }
    if !l.note.is_empty() {
        s.note = Some(l.note.clone());
    }
    s.target = target;
    s.back_label = "Practice".into();
    s.back_href = "#library".into();
    typing::start(s);
}

// ───────────── Your texts ─────────────

/// Your texts, the last changed first.
pub fn my_text_list() -> Vec<Text> {
    let mut list: Vec<Text> = with(|a| a.state.texts.values().filter(|t| !t.lib).cloned().collect());
    list.sort_by(|a, b| b.updated_at.partial_cmp(&a.updated_at).unwrap_or(std::cmp::Ordering::Equal));
    list
}

pub fn text_parts(t: &Text) -> Vec<String> {
    with(|a| pg::parts_of(&t.body, &a.layout))
}

pub fn start_text(t: Text, pi: Option<usize>) {
    let parts = text_parts(&t);
    if parts.is_empty() {
        toast("This text has no characters your keyboard can type.");
        return;
    }
    let (next, target) = with(|a| (a.state.text_prog.get(&t.id).map(|p| p.next as usize).unwrap_or(0), pg::target_for(&a.state, 25.0)));
    let pi = pi.unwrap_or(next).min(parts.len() - 1);
    let n = parts.len();
    let last = pi == n - 1;
    let title = if t.title.is_empty() { "My text".to_string() } else { t.title.clone() };
    let t2 = t.clone();
    let title2 = title.clone();
    let mut s = Sess::new("text", &title, parts[pi].clone(), move |st, stars| {
        let id = t2.id.clone();
        with(|a| {
            let p = a.state.text_prog.entry(id.clone()).or_default();
            p.best = p.best.max(round1(st.wpm));
            if stars >= 1 && last {
                let times = pg::text_times(&a.state, &id) + 1;
                let dev = a.dev.clone();
                let d = a.state.lib_done_by_dev.entry(dev).or_default();
                *d.entry(format!("t_{id}")).or_insert(0.0) += 1.0;
                let p = a.state.text_prog.entry(id.clone()).or_default();
                p.laps = p.laps.max(times as f64);
                pg::set_pos(&mut a.state, &id, 0, now());
            } else if stars >= 1 {
                pg::set_pos(&mut a.state, &id, pi + 1, now());
            }
        });
        // the whole text counts as finished only when its last part is typed
        record("text", &if last { id.clone() } else { format!("{id}:p{pi}") }, &title2, st);
        let back = Action::new("Back to Practice", || go("#practice"));
        let t3 = t2.clone();
        let again = Action::new("Try again", move || start_text(t3.clone(), Some(pi)));
        if !last {
            let t3 = t2.clone();
            return Outcome {
                primary: Some(Action::new(&format!("Continue: part {} of {n}", pi + 2), move || start_text(t3.clone(), Some(pi + 1)))),
                secondary: Some(if stars == 0 { again } else { Action { label: "Stop for today".into(), act: back.act.clone() } }),
                third: (stars == 0).then_some(back),
                message: (stars >= 1).then(|| format!("Part {} of {n} done. Continue now, or stop for today and continue from part {} next time.", pi + 1, pi + 2)),
                ..Default::default()
            };
        }
        let message = (stars >= 1).then(|| {
            let times = with(|a| pg::text_times(&a.state, &id));
            format!("You finished the whole text. Finished {times} {}.", if times == 1 { "time" } else { "times" })
        });
        // the next of your texts, in the order of the list
        let list = my_text_list();
        let at = list.iter().position(|x| x.id == id).unwrap_or(0);
        match list.get((at + 1) % list.len().max(1)).filter(|x| x.id != id).cloned() {
            Some(x) => {
                let name = if x.title.is_empty() { "My text".to_string() } else { x.title.clone() };
                Outcome { primary: Some(Action::new(&format!("Next: {name}"), move || start_text(x.clone(), None))), secondary: Some(again), third: Some(back), message, ..Default::default() }
            }
            None => Outcome { primary: Some(again), secondary: Some(back), message, ..Default::default() },
        }
    });
    s.sub = if n > 1 { format!("Part {} of {n}", pi + 1) } else { "My text".into() };
    s.target = target;
    typing::start(s);
}

// ───────────── Quick drills ─────────────

/// The learned words of one alphabet.
pub fn learned_words(st: &State, script: Script) -> Vec<String> {
    pg::learned_list(st).into_iter().filter(|w| w.chars().all(|c| script.fits(c))).collect()
}

/// List sizes for the common-words drill (the Ukrainian list is shorter).
pub fn common_sizes() -> Vec<usize> {
    let len = with(|a| content_for(a.layout.script()).common.len());
    [50, 100, 200, 500, 1000].into_iter().filter(|n| *n <= len).collect()
}

pub fn common_title() -> &'static str {
    if with(|a| a.layout.script()) == Script::Ukrainian { "Common Ukrainian words" } else { "Common English words" }
}

pub fn common_count() -> usize {
    let c = with(|a| a.state.settings.common_count) as usize;
    let sizes = common_sizes();
    if sizes.contains(&c) {
        c
    } else if c == 1000 {
        *sizes.last().unwrap_or(&200)
    } else {
        200
    }
}

pub fn start_drill(kind: &str) {
    let secs = with(|a| a.state.settings.drill_time);
    let n = if secs > 0.0 { (secs / 60.0 * 90.0).ceil() as usize + 10 } else { 18 };
    let mut r = rnd;
    let (common_n, common_name) = (common_count(), common_title());
    let (text, title) = app::ctx_now(|st, cx| {
        let learned = pg::known_chars(st, cx.course);
        match kind {
            "learned" => {
                let lw = learned_words(st, cx.layout.script());
                let allowed: BTreeSet<char> = " '".chars().chain(cx.layout.script().alphabet().chars()).collect();
                (make_drill(&lw, &allowed, &[], n, &mut r), "Strong learned words".to_string())
            }
            "weakwords" => (pg::weak_words_drill(st, cx, n, secs > 0.0, &mut r), "Weak words".to_string()),
            "weak" => {
                let keys: BTreeSet<char> = pg::weak_keys_in(st, cx.layout.script(), 6).iter().flat_map(|k| k.c.to_lowercase()).collect();
                let label = keys.iter().map(|c| c.to_uppercase().to_string()).collect::<Vec<_>>().join(" ");
                (pg::weak_drill(st, cx.course, n, &mut r), format!("Weak keys: {label}"))
            }
            "known" => (make_drill(&pg::dictionary(cx.course), &learned, &[], n, &mut r), "Words with keys you know".to_string()),
            "pick" => {
                let label = st.settings.pick_keys.chars().filter(|c| cx.layout.script().fits(*c)).map(|c| c.to_uppercase().to_string()).collect::<Vec<_>>().join(" ");
                (pg::pick_drill(st, cx.course, n, &mut r), format!("Your keys: {label}"))
            }
            "left" | "right" => {
                let (words, set, focus) = pg::hand_words(st, cx.course, cx.layout, if kind == "left" { "L" } else { "R" });
                (make_drill(&words, &set, &focus, n, &mut r), format!("{} hand only", if kind == "left" { "Left" } else { "Right" }))
            }
            "alternate" => {
                // one word with the left hand, then one with the right hand
                let (lw, ls, lf) = pg::hand_words(st, cx.course, cx.layout, "L");
                let (rw, rs, rf) = pg::hand_words(st, cx.course, cx.layout, "R");
                let half = n.div_ceil(2);
                let a = make_drill(&lw, &ls, &lf, half, &mut r);
                let b = make_drill(&rw, &rs, &rf, half, &mut r);
                let out: Vec<&str> = a.split(' ').zip(b.split(' ')).flat_map(|(x, y)| [x, y]).filter(|w| !w.is_empty()).collect();
                (out.join(" "), "Both hands, word by word".to_string())
            }
            _ => {
                let c = common_n;
                let words: Vec<String> = content_for(cx.layout.script()).common.iter().take(c).cloned().collect();
                (make_drill(&words, &allowed_chars(cx.course, 12), &[], n, &mut r), format!("{common_name} (top {c})"))
            }
        }
    });
    if text.is_empty() {
        toast("Not enough words yet. Do a few lessons first.");
        return;
    }
    let target = with(|a| pg::target_for(&a.state, 20.0));
    let k = kind.to_string();
    let title2 = title.clone();
    let mut s = Sess::new("drill", &title, text, move |st, _stars| {
        // hand drills use odd words (one side of the keyboard), so they never count for weak words
        let mut st = st.clone();
        if matches!(k.as_str(), "left" | "right" | "alternate") {
            st.words = None;
        }
        record("drill", &k, &title2, &st);
        let k2 = k.clone();
        Outcome {
            primary: Some(Action::new("New words", move || start_drill(&k2))),
            secondary: Some(Action::new("Back to Practice", || go("#practice"))),
            ..Default::default()
        }
    });
    s.drill_kind = Some(kind.to_string());
    s.time_limit = secs;
    s.target = target;
    s.sub = if secs > 0.0 {
        format!("Timer {}", app::drill_time_label(secs))
    } else {
        match kind {
            "left" => "Only left-hand words".into(),
            "right" => "Only right-hand words".into(),
            "alternate" => "Left word, right word".into(),
            _ => "Random words".into(),
        }
    };
    if kind == "weakwords" {
        s.extra = Some(Action::new("Reset weak words", crate::practice::reset_word_stats));
    }
    typing::start(s);
}
