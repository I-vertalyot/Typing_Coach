//! On-screen keyboard, hands, charts and the small pop-up menu button.

use crate::dom::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use typing_core::layout::{data, finger, is_dead, Layout, Target};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, Event, KeyboardEvent};

pub fn finger_chip(fid: &str) -> El {
    let f = finger(fid);
    h("span").cls("finger").attr("data-zone", &f.zone).child(h("span").cls("fdot")).txt(&f.name)
}

pub fn section_head(title: &str, sub: &str) -> El {
    h("div").cls("sec-head").child(h("h2").txt(title)).opt((!sub.is_empty()).then(|| h("p").cls("muted").txt(sub)))
}

// ───────────── Keyboard ─────────────

pub struct Keyboard {
    pub el: El,
    by_code: BTreeMap<String, Vec<Element>>,
    lit: RefCell<Vec<Element>>,
    map: &'static BTreeMap<String, [String; 2]>,
}

fn show_legend(x: &str) -> String {
    if is_dead(x) {
        x.chars().skip(1).collect()
    } else {
        x.to_string()
    }
}

impl Keyboard {
    pub fn new(layout: &Layout, on_key: Option<Rc<dyn Fn(String)>>) -> Rc<Keyboard> {
        let root = h("div").cls("kb").attr("aria-hidden", "true").attr("data-iso", if layout.iso { "1" } else { "0" });
        let mut by_code: BTreeMap<String, Vec<Element>> = BTreeMap::new();
        for row in &data().phys {
            let mut r = h("div").cls("kb-row");
            for k in row {
                if (k.iso && !layout.iso) || (k.ansi && layout.iso) {
                    continue;
                }
                let f = finger(&k.f);
                let mut el = h("div").cls("key").attr("data-code", &k.c).attr("data-zone", &f.zone).style("--w", &k.w.unwrap_or(1.0).to_string());
                if let Some(sp) = &k.sp {
                    let mut c = "key special".to_string();
                    if k.r#mod {
                        c.push_str(" mod");
                    }
                    if k.c == "Space" {
                        c.push_str(" space");
                    }
                    if k.enter_top {
                        c.push_str(" enter-top");
                    }
                    if k.enter_bottom {
                        c.push_str(" enter-bottom");
                    }
                    el = el.cls(&c);
                    if !sp.is_empty() {
                        el = el.child(h("span").cls("k-sp").txt(sp));
                    }
                } else if let Some(m) = layout.map.get(&k.c) {
                    let (base, shift) = (show_legend(&m[0]), show_legend(&m[1]));
                    let is_letter = base.chars().count() == 1 && base.to_lowercase() != base.to_uppercase() && shift == base.to_uppercase();
                    if is_letter {
                        el = el.child(h("span").cls("k-main").txt(&shift));
                    } else {
                        el = el.child(h("span").cls("k-shift").txt(&shift)).child(h("span").cls("k-base").txt(&base));
                    }
                }
                if k.bump {
                    el = el.child(h("span").cls("bump"));
                }
                if let (Some(cb), None) = (&on_key, &k.sp) {
                    let cb = cb.clone();
                    let code = k.c.clone();
                    add_class(&el.0, "pickable");
                    el = el.click(move || cb(code.clone()));
                }
                by_code.entry(k.c.clone()).or_default().push(el.0.clone());
                if k.c == "EnterTop" {
                    by_code.entry("Enter".into()).or_default().push(el.0.clone());
                }
                r = r.child(el);
            }
            root.0.append_child(&r.0).ok();
        }
        Rc::new(Keyboard { el: root, by_code, lit: RefCell::new(vec![]), map: layout.map })
    }

    fn light(&self, code: &str) {
        if let Some(v) = self.by_code.get(code) {
            for e in v {
                add_class(e, "next");
                self.lit.borrow_mut().push(e.clone());
            }
        }
    }

    pub fn highlight(&self, t: Option<Target>) {
        for e in self.lit.borrow_mut().drain(..) {
            remove_class(&e, "next");
        }
        if let Some(t) = t {
            self.light(t.code);
            if let Some(s) = t.shift_code {
                self.light(s);
            }
        }
    }

    pub fn flash(&self, code: &str, ok: bool) {
        if let Some(v) = self.by_code.get(code) {
            for e in v {
                remove_class(e, "hit-ok");
                remove_class(e, "hit-bad");
                let _ = e.dyn_ref::<web_sys::HtmlElement>().map(|h| h.offset_width());
                add_class(e, if ok { "hit-ok" } else { "hit-bad" });
            }
        }
    }

    /// Mark keys whose base character is in the set.
    pub fn set_picked(&self, set: &BTreeSet<char>) {
        for (code, els) in &self.by_code {
            let base = self.map.get(code).map(|m| &m[0]).filter(|b| !b.is_empty() && !is_dead(b)).and_then(|b| b.chars().next());
            for e in els {
                toggle_class(e, "picked", base.map(|b| set.contains(&b)).unwrap_or(false));
            }
        }
    }

    /// Lesson view: mark new, known and later keys.
    pub fn mark_lesson(&self, new_set: &BTreeSet<char>, known: &BTreeSet<char>, shift_state: &str) {
        for (code, els) in &self.by_code {
            for e in els {
                remove_class(e, "is-new");
                remove_class(e, "is-dim");
                if code == "Space" {
                    continue;
                }
                if code == "ShiftLeft" || code == "ShiftRight" {
                    if shift_state == "new" {
                        add_class(e, "is-new");
                    } else if shift_state != "known" {
                        add_class(e, "is-dim");
                    }
                    continue;
                }
                if e.class_list().contains("special") {
                    add_class(e, "is-dim");
                    continue;
                }
                let chars: Vec<char> = self.map.get(code).map(|m| m.iter().filter(|s| !s.is_empty()).flat_map(|s| s.chars().next()).collect()).unwrap_or_default();
                if chars.iter().any(|c| new_set.contains(c)) {
                    add_class(e, "is-new");
                } else if !chars.iter().any(|c| known.contains(c)) {
                    add_class(e, "is-dim");
                }
            }
        }
    }

    /// Heat map: code → share of mistakes (0..1), or None.
    pub fn set_heat(&self, heat: &dyn Fn(&str) -> Option<f64>, title: &dyn Fn(&str) -> String) {
        add_class(&self.el.0, "heatmap");
        for (code, els) in &self.by_code {
            for e in els {
                let v = heat(code);
                toggle_class(e, "heat", v.is_some());
                let st = e.dyn_ref::<web_sys::HtmlElement>().map(|h| h.style());
                if let Some(st) = &st {
                    let _ = st.remove_property("--heat");
                }
                let _ = e.remove_attribute("title");
                if let (Some(v), Some(st)) = (v, &st) {
                    let _ = st.set_property("--heat", &format!("{}%", (v.min(1.0) * 100.0).round()));
                    let t = title(code);
                    if !t.is_empty() {
                        let _ = e.set_attribute("title", &t);
                    }
                }
            }
        }
    }
}

// ───────────── Hands ─────────────

pub struct Hands {
    pub el: El,
    fingers: BTreeMap<String, Vec<Element>>,
    on: RefCell<Vec<Element>>,
}

impl Hands {
    /// Two hands seen from above, palms down: tapered fingers of natural length, the thumb coming
    /// out of the inner side of the palm. Each part is drawn twice: a slightly thicker outline layer
    /// underneath and a fill layer on top, so the whole hand reads as one shape with one outline.
    pub fn new() -> Rc<Hands> {
        let root = svg("svg").attr("viewBox", "40 0 440 214").cls("hands").attr("role", "img").attr("aria-label", "Hands: the colored finger presses the next key");
        let mut fingers: BTreeMap<String, Vec<Element>> = BTreeMap::new();
        // left hand: (id, base x, base y, length, width at base, width at tip, angle in degrees)
        // left hand, after a photo of real hands: long slim fingers, a gentle spread, the thumb low on the side
        const PARTS: [(&str, f64, f64, f64, f64, f64, f64); 5] = [
            ("p", 101.0, 114.0, 58.0, 15.0, 12.0, -14.0),
            ("r", 119.0, 105.0, 76.0, 17.0, 13.5, -5.0),
            ("m", 137.0, 102.0, 82.0, 18.0, 14.0, 1.0),
            ("i", 156.0, 105.0, 74.0, 18.0, 14.0, 8.0),
            ("th", 161.0, 154.0, 60.0, 23.0, 15.5, 42.0),
        ];
        let finger_d = |len: f64, wb: f64, wt: f64| {
            let (b, t, r) = (wb / 2.0, wt / 2.0, wt / 2.0);
            format!("M{} 0L{} {}A{r} {r} 0 0 1 {} {}L{} 0Z", -b, -t, -(len - r), t, -(len - r), b)
        };
        // back of the hand with the pad at the base of the thumb, then the wrist
        let palm_d = "M92 114Q90 99 104 98Q132 93 160 97Q171 99 172 112Q174 126 176 136Q177 150 166 164Q160 172 156 180L157 214L103 214L105 178L103 163Q92 144 91 126Z";
        for side in ["l", "r"] {
            let g = svg("g").cls("hand");
            let g = if side == "r" { g.attr("transform", "translate(520 0) scale(-1 1)") } else { g };
            let outline = svg("g").cls("hand-ol");
            let fill = svg("g");
            let mut creases = vec![];
            for (f, x, y, len, wb, wt, ang) in PARTS {
                let id = if f == "th" { "th".to_string() } else { format!("{side}{f}") };
                let zone = if f == "th" { "thumb".to_string() } else { finger(&id).zone.to_string() };
                let d = finger_d(len, wb, wt);
                let tf = format!("translate({x} {y}) rotate({ang})");
                let o = svg("path").attr("d", &d).attr("transform", &tf).cls("ol").attr("data-zone", &zone);
                let p = svg("path").attr("d", &d).attr("transform", &tf).cls(if f == "th" { "fing thumb" } else { "fing" }).attr("data-zone", &zone).attr("data-f", &id);
                let v = fingers.entry(id).or_default();
                v.push(o.0.clone());
                v.push(p.0.clone());
                outline.0.append_child(&o.0).ok();
                fill.0.append_child(&p.0).ok();
                if f != "th" {
                    let w = wb / 2.0 - 3.5;
                    for k in [0.42, 0.72] {
                        let yy = -len * k;
                        creases.push(svg("path").attr("d", &format!("M{} {yy:.1}Q0 {:.1} {w} {yy:.1}", -w, yy + 1.8)).attr("transform", &tf).cls("crease").0);
                    }
                }
            }
            outline.0.append_child(&svg("path").attr("d", palm_d).cls("ol").0).ok();
            // the palm fill goes over the finger bases, so each finger starts at the knuckle line
            fill.0.append_child(&svg("path").attr("d", palm_d).cls("palm").0).ok();
            for c in creases {
                fill.0.append_child(&c).ok();
            }
            root.0.append_child(&g.child(outline).child(fill).0).ok();
        }
        Rc::new(Hands { el: root, fingers, on: RefCell::new(vec![]) })
    }
    pub fn set(&self, ids: &[&str]) {
        for e in self.on.borrow_mut().drain(..) {
            remove_class(&e, "on");
        }
        for id in ids {
            if let Some(v) = self.fingers.get(*id) {
                for e in v {
                    add_class(e, "on");
                    self.on.borrow_mut().push(e.clone());
                }
            }
        }
    }
}

// ───────────── Charts ─────────────

fn nice_step(raw: f64) -> f64 {
    if raw <= 0.0 {
        return 1.0;
    }
    let p = 10f64.powf(raw.log10().floor());
    let n = raw / p;
    (if n <= 1.0 {
        1.0
    } else if n <= 2.0 {
        2.0
    } else if n <= 5.0 {
        5.0
    } else {
        10.0
    }) * p
}

fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}

pub struct LineOpts {
    pub values: Vec<f64>,
    pub label: String,
    pub min: Option<f64>,
    pub min_max: f64,
    pub step: Option<f64>,
    pub x_labels: Vec<String>,
    /// Tooltip lines for each point (first line bold).
    pub tips: Vec<Vec<String>>,
}

fn tip_el(lines: &[String]) -> El {
    let mut s = h("span");
    for (i, l) in lines.iter().enumerate() {
        if i == 0 {
            s = s.child(h("strong").txt(l));
        } else {
            s = s.child(h("br")).txt(l);
        }
    }
    s
}

pub fn line_chart(o: LineOpts) -> El {
    let (w, hh, pad_l, pad_r, pad_t, pad_b) = (640.0, 200.0, 40.0, 14.0, 14.0, 26.0);
    let wrap = h("div").cls("chart");
    if o.values.is_empty() {
        return wrap;
    }
    let mut max = o.values.iter().copied().fold(o.min_max, f64::max);
    let mut min = o.min.unwrap_or(0.0);
    let step = o.step.unwrap_or_else(|| nice_step((max - min) / 4.0));
    max = (max / step).ceil() * step;
    min = (min / step).floor() * step;
    let n = o.values.len();
    let x = move |i: usize| pad_l + if n == 1 { (w - pad_l - pad_r) / 2.0 } else { i as f64 * (w - pad_l - pad_r) / (n - 1) as f64 };
    let y = move |v: f64| pad_t + (1.0 - (v - min) / if max - min == 0.0 { 1.0 } else { max - min }) * (hh - pad_t - pad_b);
    let mut s = svg("svg").attr("viewBox", &format!("0 0 {w} {hh}")).cls("chart-svg").attr("role", "img").attr("aria-label", &o.label);
    let mut v = min;
    while v <= max + 1e-9 {
        s = s
            .child(svg("line").attr("x1", &pad_l.to_string()).attr("x2", &(w - pad_r).to_string()).attr("y1", &y(v).to_string()).attr("y2", &y(v).to_string()).cls(if v == min { "axis" } else { "grid" }))
            .child(svg("text").attr("x", &(pad_l - 8.0).to_string()).attr("y", &(y(v) + 4.0).to_string()).cls("tick").attr("text-anchor", "end").txt(&fmt_num(v)));
        v += step;
    }
    let pts: Vec<(f64, f64)> = o.values.iter().enumerate().map(|(i, v)| (x(i), y(*v))).collect();
    if pts.len() > 1 {
        let line = pts.iter().map(|(a, b)| format!("{a},{b}")).collect::<Vec<_>>().join(" L");
        s = s
            .child(svg("path").attr("d", &format!("M{},{} L{} L{},{} Z", pts[0].0, y(min), line, pts[pts.len() - 1].0, y(min))).cls("area"))
            .child(svg("path").attr("d", &format!("M{line}")).cls("line"));
    }
    for (i, p) in pts.iter().enumerate() {
        let last = i == pts.len() - 1;
        s = s.child(svg("circle").attr("cx", &p.0.to_string()).attr("cy", &p.1.to_string()).attr("r", if last { "5" } else { "3.5" }).cls(if last { "dot last" } else { "dot" }));
    }
    for i in [0, n - 1] {
        if let Some(l) = o.x_labels.get(i) {
            s = s.child(svg("text").attr("x", &x(i).to_string()).attr("y", &(hh - 6.0).to_string()).cls("tick").attr("text-anchor", if i == 0 { "start" } else { "end" }).txt(l));
        }
    }
    let cross = svg("line").attr("y1", &pad_t.to_string()).attr("y2", &(hh - pad_b).to_string()).cls("cross").attr("visibility", "hidden");
    let tip = h("div").cls("chart-tip").hidden(true);
    let hit = svg("rect").attr("x", &pad_l.to_string()).attr("y", "0").attr("width", &(w - pad_l - pad_r).to_string()).attr("height", &hh.to_string()).attr("fill", "transparent");
    let s = s.child(cross.clone()).child(hit.clone());
    {
        let (svg_el, tip, cross, pts, tips) = (s.0.clone(), tip.0.clone(), cross.0.clone(), pts.clone(), o.tips.clone());
        let values = o.values.clone();
        hit.0
            .add_event_listener_with_callback(
                "pointermove",
                Closure::<dyn FnMut(web_sys::PointerEvent)>::new(move |e: web_sys::PointerEvent| {
                    let r = svg_el.get_bounding_client_rect();
                    let vx = (e.client_x() as f64 - r.left()) / r.width() * w;
                    let best = pts.iter().enumerate().min_by(|a, b| (a.1 .0 - vx).abs().partial_cmp(&(b.1 .0 - vx).abs()).unwrap()).map(|x| x.0).unwrap_or(0);
                    let _ = cross.set_attribute("x1", &pts[best].0.to_string());
                    let _ = cross.set_attribute("x2", &pts[best].0.to_string());
                    let _ = cross.set_attribute("visibility", "visible");
                    set_hidden(&tip, false);
                    clear(&tip);
                    let lines = tips.get(best).cloned().unwrap_or_else(|| vec![fmt_num(values[best])]);
                    let _ = tip.append_child(&tip_el(&lines).0);
                    if let Some(t) = tip.dyn_ref::<web_sys::HtmlElement>() {
                        let px = pts[best].0 / w * r.width();
                        let _ = t.style().set_property("left", &format!("{}px", (px - 85.0).min(r.width() - 170.0).max(0.0)));
                        let _ = t.style().set_property("top", &format!("{}px", (pts[best].1 / hh * r.height() - 64.0).max(0.0)));
                    }
                })
                .into_js_value()
                .unchecked_ref(),
            )
            .ok();
    }
    {
        let (tip, cross) = (tip.0.clone(), cross.0.clone());
        let _ = hit.on("pointerleave", move |_| {
            set_hidden(&tip, true);
            let _ = cross.set_attribute("visibility", "hidden");
        });
    }
    wrap.child(s).child(tip)
}

pub struct BarOpts {
    pub values: Vec<f64>,
    pub width: f64,
    pub goal: f64,
    pub label: String,
    pub x_labels: Vec<String>,
    pub tips: Vec<Vec<String>>,
}

pub fn bar_chart(o: BarOpts) -> El {
    let (w, hh, pad_l, pad_r, pad_t, pad_b) = (o.width, 170.0, 40.0, 14.0, 14.0, 26.0);
    let wrap = h("div").cls("chart");
    let mut max = o.values.iter().copied().fold(o.goal.max(5.0), f64::max);
    let step = nice_step(max / 3.0);
    max = (max / step).ceil() * step;
    let y = move |v: f64| pad_t + (1.0 - v / max) * (hh - pad_t - pad_b);
    let mut s = svg("svg").attr("viewBox", &format!("0 0 {w} {hh}")).cls("chart-svg").attr("role", "img").attr("aria-label", &o.label);
    let mut v = 0.0;
    while v <= max + 1e-9 {
        s = s
            .child(svg("line").attr("x1", &pad_l.to_string()).attr("x2", &(w - pad_r).to_string()).attr("y1", &y(v).to_string()).attr("y2", &y(v).to_string()).cls(if v == 0.0 { "axis" } else { "grid" }))
            .child(svg("text").attr("x", &(pad_l - 8.0).to_string()).attr("y", &(y(v) + 4.0).to_string()).cls("tick").attr("text-anchor", "end").txt(&fmt_num(v)));
        v += step;
    }
    let n = o.values.len();
    let slot = (w - pad_l - pad_r) / n as f64;
    let bw = (slot - 6.0).min(26.0);
    let tip = h("div").cls("chart-tip").hidden(true);
    for (i, v) in o.values.iter().enumerate() {
        let bx = pad_l + i as f64 * slot + (slot - bw) / 2.0;
        let top = y(*v);
        let hgt = (y(0.0) - top).max(0.0);
        if hgt > 0.0 {
            let r = 4f64.min(bw / 2.0).min(hgt);
            let d = format!("M{bx},{} V{} Q{bx},{top} {},{top} H{} Q{},{top} {},{} V{} Z", y(0.0), top + r, bx + r, bx + bw - r, bx + bw, bx + bw, top + r, y(0.0));
            s = s.child(svg("path").attr("d", &d).cls(if o.goal > 0.0 && *v >= o.goal { "bar met" } else { "bar" }));
        }
        let hit = svg("rect").attr("x", &(pad_l + i as f64 * slot).to_string()).attr("y", &pad_t.to_string()).attr("width", &slot.to_string()).attr("height", &(hh - pad_t - pad_b).to_string()).attr("fill", "transparent");
        {
            let (tip, svg_el, lines) = (tip.0.clone(), s.0.clone(), o.tips.get(i).cloned().unwrap_or_default());
            let _ = hit.clone().on("pointerenter", move |_| {
                set_hidden(&tip, false);
                clear(&tip);
                let _ = tip.append_child(&tip_el(&lines).0);
                let rr = svg_el.get_bounding_client_rect();
                if let Some(t) = tip.dyn_ref::<web_sys::HtmlElement>() {
                    let _ = t.style().set_property("left", &format!("{}px", ((bx + bw / 2.0) / w * rr.width() - 85.0).min(rr.width() - 170.0).max(0.0)));
                    let _ = t.style().set_property("top", &format!("{}px", (top / hh * rr.height() - 60.0).max(0.0)));
                }
            });
        }
        {
            let tip = tip.0.clone();
            let _ = hit.clone().on("pointerleave", move |_| set_hidden(&tip, true));
        }
        s = s.child(hit);
        if i == 0 || i == n - 1 || i == n / 2 {
            if let Some(l) = o.x_labels.get(i) {
                s = s.child(svg("text").attr("x", &(bx + bw / 2.0).to_string()).attr("y", &(hh - 6.0).to_string()).cls("tick").attr("text-anchor", "middle").txt(l));
            }
        }
    }
    if o.goal > 0.0 {
        s = s
            .child(svg("line").attr("x1", &pad_l.to_string()).attr("x2", &(w - pad_r).to_string()).attr("y1", &y(o.goal).to_string()).attr("y2", &y(o.goal).to_string()).cls("goal"))
            .child(svg("text").attr("x", &(w - pad_r).to_string()).attr("y", &(y(o.goal) - 6.0).to_string()).cls("tick goal-label").attr("text-anchor", "end").txt(&format!("goal {} min", fmt_num(o.goal))));
    }
    wrap.child(s).child(tip)
}

// ───────────── Menu button ─────────────

/// A button that opens a small menu of choices (timer, word count, metronome).
pub fn menu_button(id: &str, label: &str, options: &[(f64, String)], value: f64, align_left: bool, on_pick: impl Fn(f64) + 'static) -> El {
    let cur = options.iter().find(|o| o.0 == value).unwrap_or(&options[0]).1.clone();
    let pop_id = format!("menu-pop-{id}");
    let btn = h("button")
        .attr("type", "button")
        .cls("chip len-btn")
        .attr("aria-haspopup", "listbox")
        .attr("aria-expanded", "false")
        .attr("aria-controls", &pop_id)
        .child(h("span").cls("muted").txt(&format!("{label}: ")))
        .child(h("strong").txt(&cur))
        .child(h("span").cls("caret").attr("aria-hidden", "true").txt("▾"));
    let pop = h("div").cls(if align_left { "len-pop left" } else { "len-pop" }).id(&pop_id).attr("role", "listbox").attr("aria-label", label).hidden(true);
    let wrap = h("div").cls("length-wrap");
    let outside: Rc<RefCell<Option<Closure<dyn FnMut(Event)>>>> = Rc::new(RefCell::new(None));
    let close: Rc<dyn Fn(bool)> = {
        let (pop, btn, outside) = (pop.0.clone(), btn.0.clone(), outside.clone());
        Rc::new(move |focus_btn: bool| {
            set_hidden(&pop, true);
            let _ = btn.set_attribute("aria-expanded", "false");
            if let Some(c) = outside.borrow_mut().take() {
                let _ = document().remove_event_listener_with_callback_and_bool("click", c.as_ref().unchecked_ref(), true);
            }
            if focus_btn {
                focus(&btn);
            }
        })
    };
    let on_pick = Rc::new(on_pick);
    let mut opts: Vec<Element> = vec![];
    for (v, text) in options {
        let on = *v == value;
        let (close, on_pick, v) = (close.clone(), on_pick.clone(), *v);
        let b = h("button")
            .attr("type", "button")
            .cls(if on { "len-opt on" } else { "len-opt" })
            .attr("role", "option")
            .attr("aria-selected", if on { "true" } else { "false" })
            .child(h("span").cls("len-check").attr("aria-hidden", "true").txt(if on { "✓" } else { "" }))
            .txt(text)
            .click(move || {
                close(false);
                on_pick(v);
            });
        opts.push(b.0.clone());
        pop.0.append_child(&b.0).ok();
    }
    let opts = Rc::new(opts);
    {
        let (pop, btn_el, wrap_el, close, outside, opts) = (pop.0.clone(), btn.0.clone(), wrap.0.clone(), close.clone(), outside.clone(), opts.clone());
        let _ = btn.clone().click(move || {
            if is_hidden(&pop) {
                set_hidden(&pop, false);
                let _ = btn_el.set_attribute("aria-expanded", "true");
                let target = opts.iter().find(|o| o.class_list().contains("on")).or(opts.first()).cloned();
                if let Some(t) = target {
                    focus(&t);
                }
                let (wrap_el, close2) = (wrap_el.clone(), close.clone());
                let c = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
                    let inside = e.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok()).map(|n| wrap_el.contains(Some(&n))).unwrap_or(false);
                    if !inside {
                        close2(false);
                    }
                });
                let _ = document().add_event_listener_with_callback_and_bool("click", c.as_ref().unchecked_ref(), true);
                *outside.borrow_mut() = Some(c);
            } else {
                close(false);
            }
        });
    }
    {
        let (close, opts) = (close.clone(), opts.clone());
        let _ = pop.clone().on("keydown", move |e: Event| {
            e.stop_propagation(); // keys in the menu never reach the typing exercise
            let Some(k) = e.dyn_ref::<KeyboardEvent>() else { return };
            let active = document().active_element();
            let i = opts.iter().position(|o| Some(o) == active.as_ref());
            let n = opts.len();
            match k.key().as_str() {
                "Escape" => {
                    e.prevent_default();
                    close(true);
                }
                "ArrowDown" => {
                    e.prevent_default();
                    focus(&opts[i.map(|i| (i + 1) % n).unwrap_or(0)]);
                }
                "ArrowUp" => {
                    e.prevent_default();
                    focus(&opts[i.map(|i| (i + n - 1) % n).unwrap_or(0)]);
                }
                "Tab" => close(false),
                _ => {}
            }
        });
    }
    wrap.child(btn).child(pop)
}
