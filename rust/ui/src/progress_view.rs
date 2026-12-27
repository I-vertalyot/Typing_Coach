//! The Progress page: tiles, speed and accuracy charts, minutes per day, mistakes by key, history.

use crate::app::with;
use crate::dom::*;
use crate::practice::reset_keys_button;
use crate::sessions::{start_drill, start_lesson};
use crate::typing::{fmt_acc, fmt_kpm, kpm};
use crate::widgets::{bar_chart, line_chart, BarOpts, Keyboard, LineOpts};
use std::collections::BTreeMap;
use typing_core::progress as pg;
use typing_core::state::{daily_totals, streak};
use typing_core::text::fmt_time;
use wasm_bindgen::JsValue;
use web_sys::Element;

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

fn date(ms: f64) -> js_sys::Date {
    js_sys::Date::new(&JsValue::from_f64(ms))
}
fn date_lbl(ms: f64) -> String {
    let d = date(ms);
    format!("{} {}", MONTHS[d.get_month() as usize], d.get_date())
}
fn date_time(ms: f64) -> String {
    let d = date(ms);
    format!("{} {}, {:02}:{:02}", MONTHS[d.get_month() as usize], d.get_date(), d.get_hours(), d.get_minutes())
}

pub fn render_progress(view: &Element) {
    let (hist, course, layout, daily, goal, has_keys, weak, done_lessons, totals) = with(|a| {
        let done = a.course.iter().filter(|l| pg::lesson_info(&a.state, l).complete).count();
        (a.state.history.clone(), a.course.clone(), a.layout.clone(), daily_totals(&a.state), a.state.settings.goal, pg::has_key_stats(&a.state), pg::weak_keys_in(&a.state, a.layout.script(), 6), done, pg::key_totals(&a.state))
    });
    let mut wrap = h("div").cls("wrap progress").child(
        h("header")
            .cls("page-head progress-head")
            .child(h("h1").cls("display").txt("Progress"))
            .child(h("button").cls("btn ghost small").attr("type", "button").id("reset-today").child(icon("undo")).txt("Reset today").click(crate::options::reset_today)),
    );
    if hist.is_empty() {
        let ni = with(|a| pg::next_lesson_index(&a.state, &a.course)).unwrap_or(0);
        wrap = wrap.child(
            h("div")
                .cls("panel empty")
                .child(h("p").txt("No practice yet. Your speed, accuracy and weak keys appear here after your first exercise."))
                .child(h("button").cls("btn primary").attr("type", "button").child(icon("play")).txt(&format!("Start lesson {}", ni + 1)).click(move || start_lesson(ni))),
        );
        let _ = view.append_child(&wrap.0);
        return;
    }
    let last_n = &hist[hist.len().saturating_sub(10)..];
    let avg = |f: &dyn Fn(&typing_core::state::Hist) -> f64| last_n.iter().map(f).sum::<f64>() / last_n.len() as f64;
    let total_sec: f64 = daily.values().sum();
    let best = hist.iter().map(|x| x.w).fold(0.0, f64::max);
    let strk = streak(&daily, now(), &day_key);
    let tile = |num: String, label: &str, sub: Option<String>| h("div").cls("tile").child(h("strong").txt(&num)).child(h("span").txt(label)).opt(sub.map(|s| h("span").cls("small muted").txt(&s)));
    wrap = wrap.child(
        h("div")
            .cls("tiles")
            .child(tile(format!("{done_lessons} / {}", course.len()), "lessons finished", None))
            .child(tile(fmt_kpm(avg(&|x| x.w)), "keys per minute", Some(format!("average, last {}", last_n.len()))))
            .child(tile(fmt_acc(avg(&|x| x.a)), "accuracy", Some(format!("average, last {}", last_n.len()))))
            .child(tile(fmt_kpm(best), "best speed", Some("keys per minute".into())))
            .child(tile(fmt_time(total_sec), "practice time", None))
            .child(tile(strk.to_string(), if strk == 1 { "day in a row" } else { "days in a row" }, None)),
    );
    let recent = &hist[hist.len().saturating_sub(30)..];
    let tips: Vec<Vec<String>> = recent.iter().map(|x| vec![format!("{} KPM · {}", fmt_kpm(x.w), fmt_acc(x.a)), x.title.clone(), date_time(x.t)]).collect();
    let labels: Vec<String> = recent.iter().map(|x| date_lbl(x.t)).collect();
    let min_acc = recent.iter().map(|x| x.a).fold(f64::INFINITY, f64::min);
    wrap = wrap.child(
        h("div")
            .cls("charts")
            .child(
                h("section").cls("panel").child(h("h3").txt("Speed (keys per minute)")).child(h("p").cls("small muted").txt(&format!("Last {} exercises", recent.len()))).child(line_chart(LineOpts {
                    values: recent.iter().map(|x| kpm(x.w) as f64).collect(),
                    label: "Speed per exercise".into(),
                    min: None,
                    min_max: 10.0,
                    step: None,
                    x_labels: labels.clone(),
                    tips: tips.clone(),
                })),
            )
            .child(
                h("section").cls("panel").child(h("h3").txt("Accuracy (%)")).child(h("p").cls("small muted").txt(&format!("Last {} exercises", recent.len()))).child(line_chart(LineOpts {
                    values: recent.iter().map(|x| x.a).collect(),
                    label: "Accuracy per exercise".into(),
                    min: Some(80f64.min((min_acc / 5.0).floor() * 5.0)),
                    min_max: 100.0,
                    step: Some(5.0),
                    x_labels: labels,
                    tips,
                })),
            ),
    );
    // minutes per training day (6:00 to 5:59), last 14 days
    let noon = start_of_day(now()) + 6.0 * 3_600_000.0;
    let days: Vec<(f64, f64)> = (0..14).rev().map(|i| {
        let t = noon - i as f64 * 86_400_000.0;
        (t, (daily.get(&day_key(t)).copied().unwrap_or(0.0) / 6.0).round() / 10.0)
    }).collect();
    wrap = wrap.child(h("section").cls("panel").child(h("h3").txt("Minutes per day")).child(h("p").cls("small muted").txt("Last 14 days")).child(bar_chart(BarOpts {
        values: days.iter().map(|d| d.1).collect(),
        width: 1040.0,
        goal,
        label: "Minutes practiced per day".into(),
        x_labels: days.iter().enumerate().map(|(i, d)| if i == days.len() - 1 { "Today".into() } else { date_lbl(d.0) }).collect(),
        tips: days.iter().map(|d| {
            let dd = date(d.0);
            vec![format!("{} min", d.1), format!("{}, {} {}", DAYS[dd.get_day() as usize], MONTHS[dd.get_month() as usize], dd.get_date())]
        }).collect(),
    })));
    // heat map
    let mut by_code: BTreeMap<String, [f64; 2]> = BTreeMap::new();
    for (c, t) in &totals {
        if let Some(k) = layout.char_to_key.get(c) {
            let b = by_code.entry(k.code.to_string()).or_insert([0.0, 0.0]);
            b[0] += t[0];
            b[1] += t[1];
        }
    }
    let kb = Keyboard::new(&layout, None);
    {
        let bc = by_code.clone();
        let bc2 = by_code.clone();
        kb.set_heat(
            &move |code| bc.get(code).filter(|b| b[0] + b[1] >= 3.0).map(|b| ((b[1] / (b[0] + b[1])) / 0.15).min(1.0)),
            &move |code| bc2.get(code).map(|b| format!("{}% correct ({} presses)", (b[0] / (b[0] + b[1]) * 100.0).round(), b[0] + b[1])).unwrap_or_default(),
        );
    }
    let weak_table = (!weak.is_empty()).then(|| {
        h("div")
            .cls("weak")
            .child(
                h("table")
                    .cls("tbl")
                    .child(h("thead").child(h("tr").child(h("th").txt("Key")).child(h("th").txt("Correct")).child(h("th").txt("Presses"))))
                    .child(h("tbody").kids(weak.iter().map(|k| {
                        h("tr").child(h("td").child(keycap(&key_label(k.c), ""))).child(h("td").txt(&format!("{}%", (k.acc * 100.0).round()))).child(h("td").txt(&format!("{}", k.n)))
                    }))),
            )
            .child(h("button").cls("btn primary").attr("type", "button").child(icon("play")).txt("Practice these keys").click(|| start_drill("weak")))
    });
    wrap = wrap.child(
        h("section")
            .cls("panel heat-panel")
            .child(h("h3").txt("Mistakes by key"))
            .child(h("p").cls("small muted").txt("Darker red = more mistakes. Gray keys need more practice before they show."))
            .child(h("div").cls("kb-wrap").child(kb.el.clone()))
            .child(h("div").cls("heat-legend small muted").txt("fewer mistakes").child(h("span").cls("heat-ramp")).txt("more mistakes"))
            .opt(has_keys.then(|| h("div").cls("cta-row heat-reset").child(reset_keys_button("Reset key statistics"))))
            .opt(weak_table),
    );
    // recent exercises
    let rows = hist.iter().rev().take(12).map(|x| {
        h("tr")
            .child(h("td").txt(&date_time(x.t)))
            .child(h("td").txt(&x.title))
            .child(h("td").cls("num").txt(&fmt_kpm(x.w)))
            .child(h("td").cls("num").txt(&fmt_acc(x.a)))
            .child(h("td").cls("num").txt(&fmt_time(x.d)))
    });
    wrap = wrap.child(
        h("section").cls("panel").child(h("h3").txt("Recent exercises")).child(
            h("div").cls("tbl-wrap").child(
                h("table")
                    .cls("tbl")
                    .child(h("thead").child(h("tr").child(h("th").txt("When")).child(h("th").txt("What")).child(h("th").cls("num").attr("title", "Keys per minute").txt("KPM")).child(h("th").cls("num").txt("Accuracy")).child(h("th").cls("num").txt("Time"))))
                    .child(h("tbody").kids(rows)),
            ),
        ),
    );
    let _ = view.append_child(&wrap.0);
}
