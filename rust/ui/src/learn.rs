//! The Learn page (all lessons) and one lesson page.

use crate::app::{self, ctx_now, today_seconds, with};
use crate::dom::*;
use crate::practice::numbers;
use crate::sessions::{best_speed, mode_key, mode_title, lesson_line, make_new_line, standard_line, start_lesson, start_mode};
use crate::typing::kpm;
use crate::widgets::{finger_chip, section_head, Keyboard};
use std::collections::BTreeSet;
use typing_core::content::{Lesson, Tip};
use typing_core::course::allowed_chars;
use typing_core::modes::Mode;
use typing_core::progress::{self as pg};
use typing_core::state::{daily_totals, streak};
use web_sys::Element;

pub const DONE_TITLE: &str = "You did this today";

pub fn today_pill() -> El {
    h("span").cls("today-pill").txt("✓ Done today")
}

fn lesson_keys(l: &Lesson) -> El {
    h("span").cls("kcs").kids(l.show.iter().map(|k| keycap(k, if k.chars().count() > 1 { "wide" } else { "" })))
}

pub fn render_learn(view: &Element) {
    let (course, ni, goal, today_min, strk) = with(|a| {
        let daily = daily_totals(&a.state);
        (a.course.clone(), pg::next_lesson_index(&a.state, &a.course), if a.state.settings.goal > 0.0 { a.state.settings.goal } else { 10.0 }, 0.0, streak(&daily, now(), &day_key))
    });
    let _ = today_min;
    let today = (today_seconds() / 60.0).round();
    let big = ni.and_then(|i| course[i].show.first().cloned()).unwrap_or_else(|| "T".into());
    let big = if big.chars().count() == 1 { big } else { "&".into() };
    let intro = h("div")
        .cls("learn-intro")
        .child(h("span").cls("riso-letter o").attr("aria-hidden", "true").txt(&big))
        .child(h("span").cls("riso-letter g").attr("aria-hidden", "true").txt(&big))
        .child(h("p").cls("lede").txt("Learn to type without looking at the keyboard: a few new keys in every lesson, then whole phrases to get faster."));
    let cont = match ni {
        None => h("div")
            .cls("panel continue")
            .child(h("div").child(h("p").cls("muted").txt("Course finished")).child(h("h2").txt(&format!("You finished all {} lessons.", course.len()))).child(h("p").txt("Keep your speed up with your own texts and the quick drills in Practice.")))
            .child(h("div").cls("cta-row").child(h("a").cls("btn primary").attr("href", "#practice").txt("Practice my texts"))),
        Some(i) => {
            let l = &course[i];
            let info = with(|a| pg::lesson_info(&a.state, l));
            h("div")
                .cls("panel continue")
                .child(
                    h("div")
                        .cls("cont-main")
                        .child(h("p").cls("muted small").txt(&format!("{} · Lesson {} of {}", if info.started { "Continue" } else { "Next up" }, i + 1, course.len())))
                        .child(h("h2").cls("cont-title").txt(&l.title))
                        .child(lesson_keys(l))
                        .child(h("ul").cls("pair").child(h("li").child(h("span").cls("tag en").txt(tip_name(&l.id))).txt(&l.en.h))),
                )
                .child(
                    h("div")
                        .cls("cta-row")
                        .child(h("button").cls("btn primary big").attr("type", "button").child(icon("play")).txt(&format!("{} lesson {}", if info.started { "Continue" } else { "Start" }, i + 1)).click(move || start_lesson(i)))
                        .child(h("a").cls("btn ghost").attr("href", &format!("#lesson-{}", i + 1)).txt("Read the lesson first")),
                )
        }
    };
    let pct = (today / goal * 100.0).round().min(100.0);
    let today_box = h("div")
        .cls("panel today")
        .child(h("p").cls("muted small").txt("Today"))
        .child(h("p").cls("today-num").child(h("strong").txt(&format!("{today}"))).txt(&format!(" of {goal} min")))
        .child(
            h("div")
                .cls("meter")
                .attr("role", "progressbar")
                .attr("aria-valuemin", "0")
                .attr("aria-valuemax", &goal.to_string())
                .attr("aria-valuenow", &today.to_string())
                .attr("aria-label", "Minutes practiced today")
                .child(h("span").style("width", &format!("{pct}%"))),
        )
        .child(h("p").cls("small muted").txt(&match strk {
            0 => "Practice today to start a streak.".to_string(),
            1 => "1 day in a row".to_string(),
            n => format!("{n} days in a row"),
        }));
    let w = h("div").cls("wrap").child(intro).child(h("div").cls("learn-top").child(cont).child(today_box)).child(course_list(&course, ni)).child(mode_cards());
    let _ = view.append_child(&w.0);
}

fn course_list(course: &[Lesson], ni: Option<usize>) -> El {
    let done = ctx_now(|st, cx| pg::done_today_set(st, cx));
    let rows = course.iter().enumerate().map(|(i, l)| {
        let info = with(|a| pg::lesson_info(&a.state, l));
        let times = with(|a| pg::done_times(&a.state, &format!("c_{}", l.id)));
        let status = h("span").cls("lr-nums").opt(info.complete.then(|| star_row(info.stars, 3))).child(numbers(best_speed(&l.id), times));
        let today = !l.ex.is_empty() && (0..l.ex.len()).all(|ei| done.contains(&format!("lesson|{}:{ei}", l.id)));
        let mut c = "lesson-row".to_string();
        if Some(i) == ni {
            c.push_str(" is-next");
        }
        if info.complete {
            c.push_str(" is-done");
        }
        if today {
            c.push_str(" done-today");
        }
        h("li").cls(&c).attr_if(today, "title", DONE_TITLE).child(
            h("a")
                .attr("href", &format!("#lesson-{}", i + 1))
                .cls("lr-link")
                .child(h("span").cls("lr-num").txt(&(i + 1).to_string()))
                .child(h("span").cls("lr-main").child(h("span").cls("lr-title").txt(&l.title).opt(today.then(today_pill))).child(h("span").cls("lr-sub").child(h("span").cls("tag en").txt(tip_name(&l.id))).txt(&l.en.h)))
                .child(h("span").cls("lr-keys").child(lesson_keys(l)))
                .child(h("span").cls("lr-status").child(status)),
        )
    });
    h("div").cls("course").child(h("section").cls("part").child(section_head("Lessons", if course.first().is_some_and(|l| l.id.starts_with("ua-")) { "One line for each lesson: first the new keys, then words with them." } else { "One line for each lesson: first the new keys, then words with them. With a short English tip." })).child(h("ol").cls("lessons").attr("start", "1").kids(rows)))
}

/// Phrases, letters from phrases, all symbols: new text every time.
fn mode_cards() -> El {
    let done = ctx_now(|st, cx| pg::done_today_set(st, cx));
    let cards = Mode::ALL.iter().map(|m| {
        let m = *m;
        let key = mode_key(m);
        let (times, today) = (with(|a| pg::done_times(&a.state, &format!("m_{key}"))), done.contains(&format!("mode|{key}")));
        let text = match m {
            Mode::Phrases => "Real sentences, to build speed. New ones until you have typed them all.",
            Mode::Letters => "The same letters, but in random order. Your fingers can’t guess the next one.",
            Mode::Symbols => "Random letters, numbers and signs. The hardest one.",
        };
        h("div")
            .cls(if today { "panel drill done-today" } else { "panel drill" })
            .attr_if(today, "title", DONE_TITLE)
            .child(h("h3").txt(mode_title(m)))
            .child(h("p").cls("muted small").txt(text))
            .child(h("div").cls("mode-foot").child(h("button").cls("btn ghost small").attr("type", "button").child(icon("play")).txt("Start").click(move || start_mode(m))).child(numbers(best_speed(&format!("mode-{key}")), times)))
    });
    h("section").cls("modes").child(section_head("Other modes", "One line with new text every time.")).child(h("div").cls("drills").kids(cards))
}

/// The Ukrainian course has typing tips, the other one English tips.
pub fn tip_name(lesson_id: &str) -> &'static str {
    if lesson_id.starts_with("ua-") { "Tip" } else { "English" }
}

fn tip_card(t: &Tip, name: &str) -> El {
    h("section")
        .cls("tip panel tip-en")
        .child(h("p").cls("tip-label").txt(name))
        .child(h("h3").txt(&t.h))
        .opt((!t.p.is_empty()).then(|| h("p").txt(&t.p)))
        .opt((!t.list.is_empty()).then(|| h("ul").cls("tip-list").kids(t.list.iter().map(|x| h("li").txt(x)))))
}

pub fn render_lesson(view: &Element, idx: usize) {
    let (course, layout, info, target) = with(|a| {
        let l = &a.course[idx];
        let info = pg::lesson_info(&a.state, l);
        (a.course.clone(), a.layout.clone(), info, pg::target_for(&a.state, l.wpm))
    });
    let l = &course[idx];
    let mut wrap = h("div").cls("wrap lesson").child(h("a").cls("back").attr("href", "#learn").child(icon("back")).txt("All lessons"));
    wrap = wrap.child(
        h("header")
            .cls("lesson-head")
            .child(h("p").cls("muted small").txt(&format!("Lesson {} of {}", idx + 1, course.len())))
            .child(h("h1").cls("display").txt(&l.title))
            .opt(info.complete.then(|| star_row(info.stars, 3))),
    );
    let new_set: BTreeSet<char> = l.show.iter().filter(|k| *k != "Shift").filter_map(|k| k.chars().next()).flat_map(|c| std::iter::once(c).chain(c.to_lowercase())).collect();
    let known = allowed_chars(&course, idx as isize - 1);
    let kb = Keyboard::new(&layout, None);
    kb.mark_lesson(&new_set, &known, if l.show.iter().any(|k| k == "Shift") { "new" } else if l.show.is_empty() || idx > 9 { "known" } else { "dim" });
    let fingers = h("ul").cls("fingers").kids(l.show.iter().map(|k| {
        if k == "Shift" {
            return h("li").child(keycap("Shift", "wide")).child(h("span").txt("little finger of the other hand"));
        }
        let c = k.chars().next().unwrap_or(' ');
        let c = if k.chars().count() == 1 { c.to_lowercase().next().unwrap_or(c) } else { c };
        let t = layout.key_for(c);
        h("li").child(keycap(k, "")).child(t.map(|t| finger_chip(t.finger)).unwrap_or_else(|| h("span").txt("—"))).opt(t.filter(|t| t.shift).map(|_| h("span").cls("muted small").txt("+ Shift")))
    }));
    let left = h("div")
        .cls("lesson-main")
        .child(
            h("section")
                .cls("panel keys-panel")
                .child(h("p").cls("lesson-intro").txt(&l.intro))
                .child(h("div").cls("kb-wrap").child(kb.el.clone()))
                .child(h("p").cls("kb-legend small muted").child(h("span").cls("lg new")).txt("new keys").child(h("span").cls("lg known")).txt("keys you know").child(h("span").cls("lg dim")).txt("later"))
                .opt((!l.show.is_empty()).then_some(fingers)),
        )
        .child(h("div").cls("tips").child(tip_card(&l.en, tip_name(&l.id))));
    let (line, own) = lesson_line(idx);
    let times = with(|a| pg::done_times(&a.state, &format!("c_{}", l.id)));
    let side = h("aside")
        .cls("lesson-side panel")
        .child(h("h3").txt("The line"))
        .child(h("p").cls("line-preview muted").txt(&line))
        .child(
            h("div")
                .cls("line-actions")
                .child(h("button").cls("btn ghost small").attr("type", "button").id("new-words").child(icon("retry")).txt("New words").click(move || {
                    make_new_line(idx);
                    app::render();
                    if let Some(b) = by_id("new-words") {
                        focus(&b);
                    }
                }))
                .opt(own.then(|| {
                    h("button").cls("btn ghost small").attr("type", "button").txt("Standard words").click(move || {
                        standard_line(idx);
                        app::render();
                    })
                })),
        )
        .child(numbers(best_speed(&l.id), times))
        .child(h("p").cls("small muted").txt(&format!("{} characters. 3 stars: 97% accuracy and {} keys per minute.", line.chars().count(), kpm(target))))
        .child(h("button").cls("btn primary big").attr("type", "button").child(icon("play")).txt(if info.complete { "Practice again" } else { "Start lesson" }).click(move || start_lesson(idx)));
    let nav = h("div")
        .cls("lesson-nav")
        .child(if idx > 0 { h("a").cls("btn ghost").attr("href", &format!("#lesson-{idx}")).child(icon("back")).txt(&format!("Lesson {idx}")) } else { h("span") })
        .child(if idx + 1 < course.len() { h("a").cls("btn ghost").attr("href", &format!("#lesson-{}", idx + 2)).txt(&format!("Lesson {}", idx + 2)).child(icon("arrow")) } else { h("span") });
    wrap = wrap.child(h("div").cls("lesson-grid").child(left).child(side)).child(nav);
    let _ = view.append_child(&wrap.0);
}
