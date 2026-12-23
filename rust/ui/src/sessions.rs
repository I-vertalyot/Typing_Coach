//! Starting exercises (lessons, drills, static lessons, your texts) and saving their results.

use crate::app::{self, go, rnd, save_state, with, with_cx, DRILL_TIMES};
use crate::dom::*;
use crate::typing::{self, Action, Outcome, Sess};
use std::collections::BTreeSet;
use typing_core::content::{content_for, LibraryLesson};
use typing_core::course::allowed_chars;
use typing_core::drills::make_drill;
use typing_core::progress::{self as pg, SessionStats};
use typing_core::layout::Script;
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

pub fn start_lesson(idx: usize) {
    let ei = with(|a| {
        let l = &a.course[idx];
        let rec = a.state.lessons.get(&l.id);
        (0..l.ex.len()).position(|i| !rec.and_then(|r| r.ex.get(&(i as u32))).map(|e| e.s >= 1.0).unwrap_or(false)).unwrap_or(0)
    });
    start_lesson_exercise(idx, ei);
}

pub fn start_lesson_exercise(li: usize, ei: usize) {
    let (l, target, dots, n_lessons) = with(|a| {
        let l = a.course[li].clone();
        let rec = a.state.lessons.get(&l.id);
        let dots = (0..l.ex.len()).map(|i| rec.and_then(|r| r.ex.get(&(i as u32))).map(|e| e.s as i32).unwrap_or(-1)).collect::<Vec<_>>();
        (l.clone(), pg::target_for(&a.state, l.wpm), dots, a.course.len())
    });
    let e = l.ex[ei].clone();
    let n_ex = l.ex.len();
    let lid = l.id.clone();
    let title = l.title.clone();
    let en = l.en.h.clone();
    let mut s = Sess::new("lesson", &l.title, e.t.clone(), move |st, stars| {
        let before = with(|a| pg::lesson_info(&a.state, &a.course[li]).complete);
        with(|a| {
            let rec = a.state.lessons.entry(lid.clone()).or_default();
            let prev = rec.ex.get(&(ei as u32)).copied();
            rec.ex.insert(ei as u32, best(prev, stars, st));
        });
        record("lesson", &format!("{lid}:{ei}"), &format!("Lesson {}: {}", li + 1, title), st);
        let now_done = with(|a| pg::lesson_info(&a.state, &a.course[li]).complete);
        let last = ei == n_ex - 1;
        let back = Action::new("Back to the lesson", move || go(&format!("#lesson-{}", li + 1)));
        let mut o = Outcome { lesson_done: (!before && now_done).then(|| en.clone()), ..Default::default() };
        o.primary = Some(if stars == 0 {
            Action::new("Try again", move || start_lesson_exercise(li, ei))
        } else if !last {
            Action::new("Next exercise", move || start_lesson_exercise(li, ei + 1))
        } else if now_done && li + 1 < n_lessons {
            Action::new("Next lesson", move || go(&format!("#lesson-{}", li + 2)))
        } else {
            back.clone()
        });
        o.secondary = Some(if stars > 0 {
            Action::new("Try again", move || start_lesson_exercise(li, ei))
        } else if last {
            back
        } else {
            Action::new("Skip to next", move || start_lesson_exercise(li, ei + 1))
        });
        o
    });
    s.sub = format!("Exercise {} of {}", ei + 1, n_ex);
    s.dots = Some(dots);
    s.dot = ei;
    s.note = e.n.clone();
    s.target = target;
    s.back_label = format!("Lesson {}", li + 1);
    s.back_href = format!("#lesson-{}", li + 1);
    typing::start(s);
}

// ───────────── Static lessons ─────────────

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
        if stars >= 1 && !last {
            let l3 = l2.clone();
            return Outcome {
                primary: Some(Action::new(&format!("Continue: part {} of {n}", pi + 2), move || start_library(l3.clone(), pi + 1))),
                secondary: Some(Action { label: "Stop for today".into(), act: back.act }),
                message: Some(format!("Part {} of {n} done. Continue now, or stop for today and continue from part {} next time.", pi + 1, pi + 2)),
                ..Default::default()
            };
        }
        let (l3, l4) = (l2.clone(), l2.clone());
        let again = Action::new("Try again", move || start_library(l3.clone(), pi));
        let again2 = Action::new("Try again", move || start_library(l4.clone(), pi));
        if stars == 0 {
            Outcome { primary: Some(again), secondary: Some(back), ..Default::default() }
        } else {
            Outcome { primary: Some(back), secondary: Some(again2), ..Default::default() }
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
        if stars >= 1 && !last {
            let t3 = t2.clone();
            return Outcome {
                primary: Some(Action::new(&format!("Continue: part {} of {n}", pi + 2), move || start_text(t3.clone(), Some(pi + 1)))),
                secondary: Some(Action { label: "Stop for today".into(), act: back.act }),
                message: Some(format!("Part {} of {n} done. Continue now, or stop for today and continue from part {} next time.", pi + 1, pi + 2)),
                ..Default::default()
            };
        }
        let t3 = t2.clone();
        let again = Action::new("Try again", move || start_text(t3.clone(), Some(pi)));
        if stars >= 1 {
            let times = with(|a| pg::text_times(&a.state, &id));
            Outcome {
                primary: Some(back),
                secondary: Some(again),
                message: Some(format!("You finished the whole text. Finished {times} {}.", if times == 1 { "time" } else { "times" })),
                ..Default::default()
            }
        } else {
            Outcome { primary: Some(again), secondary: Some(back), ..Default::default() }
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
        let learned = allowed_chars(cx.course, pg::learned_index(st, cx.course));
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
        format!("Timer {}", DRILL_TIMES.iter().find(|d| d.0 == secs).map(|d| d.1).unwrap_or(""))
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
