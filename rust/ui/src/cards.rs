//! The color of the cards and the top bar (one choice for both), and how transparent each is. Kept on this device only, like the background image.
//! Letters on a card become light or dark by themselves, so they can be read on every color.

use crate::dom::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, HtmlInputElement};

type Rgb = [f64; 3];

const COLORS: [(&str, &str); 8] = [
    ("Black", "#15191D"),
    ("Navy", "#16263D"),
    ("Teal", "#12363B"),
    ("Plum", "#35203A"),
    ("Wine", "#431F26"),
    ("Sand", "#EFE3CB"),
    ("Mist", "#DCE6EA"),
    ("White", "#FFFFFF"),
];
const MAX_TRANSPARENCY: f64 = 90.0;

fn ls_get(k: &str) -> String {
    window().local_storage().ok().flatten().and_then(|s| s.get_item(k).ok().flatten()).unwrap_or_default()
}
fn ls_set(k: &str, v: &str) {
    if let Ok(Some(s)) = window().local_storage() {
        let _ = s.set_item(k, v);
    }
}

fn parse(hex: &str) -> Option<Rgb> {
    let h = hex.trim().strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| v as f64);
    Some([p(0)?, p(2)?, p(4)?])
}
fn hex(c: Rgb) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0].round() as u8, c[1].round() as u8, c[2].round() as u8)
}
/// `k` of `a` over `b`.
fn mix(a: Rgb, b: Rgb, k: f64) -> Rgb {
    std::array::from_fn(|i| a[i] * k + b[i] * (1.0 - k))
}
fn luminance(c: Rgb) -> f64 {
    let f = |v: f64| {
        let v = v / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}
fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn color() -> Option<Rgb> {
    parse(&ls_get("tt.cardColor"))
}
fn transparency() -> f64 {
    ls_get("tt.cardClear").parse::<f64>().unwrap_or(0.0).clamp(0.0, MAX_TRANSPARENCY)
}

/// How much of the page shows through the top bar. 10% is the standard look.
const TOP_STANDARD: f64 = 10.0;
fn top_transparency() -> f64 {
    ls_get("tt.topClear").parse::<f64>().unwrap_or(TOP_STANDARD).clamp(0.0, MAX_TRANSPARENCY)
}

/// A transparency slider with its value.
fn slider(id: &str, key: &'static str, value: f64) -> El {
    let val = h("strong").cls("step-val").txt(&format!("{value}%"));
    let v2 = val.0.clone();
    let range = h("input").attr("type", "range").id(id).attr("min", "0").attr("max", &MAX_TRANSPARENCY.to_string()).attr("step", "5").value(&value.to_string()).on("input", move |e| {
        if let Some(i) = e.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) {
            ls_set(key, &i.value());
            set_text(&v2, &format!("{}%", i.value()));
            apply();
        }
    });
    h("div").cls("range-row").child(range).child(val)
}

/// A color of the page theme (`--paper`, `--sheet`).
fn theme(var: &str) -> Option<Rgb> {
    let root = document().document_element()?;
    parse(&window().get_computed_style(&root).ok()??.get_property_value(var).ok()?)
}

/// Letters that can be read on this color. True: light letters.
fn ink_on(seen: Rgb) -> (bool, Rgb) {
    let (dark_ink, light_ink): (Rgb, Rgb) = ([34.0, 57.0, 47.0], [246.0, 217.0, 198.0]);
    let (black, white): (Rgb, Rgb) = ([10.0, 18.0, 14.0], [255.0, 250.0, 246.0]);
    let on_dark = contrast(seen, white) >= contrast(seen, black);
    let (ink, strongest) = if on_dark { (light_ink, white) } else { (dark_ink, black) };
    (on_dark, if contrast(seen, ink) >= 7.0 { ink } else { strongest })
}

/// Put the card colors on the page. Called when they, the theme or the screen change.
pub fn apply() {
    let Some(root) = document().document_element() else { return };
    let (Some(paper), Some(sheet)) = (theme("--paper"), theme("--sheet")) else { return };
    let (own, clear) = (color(), transparency());
    let card = own.unwrap_or(sheet);
    // while you type, the page behind the cards is darker
    let behind = if root.class_list().contains("focus-typing") { mix(paper, [0.0; 3], 0.5) } else { paper };
    let seen = mix(card, behind, 1.0 - clear / 100.0);
    let (on_dark, ink) = ink_on(seen);
    // the top bar has the same color, but its own transparency, so its letters can differ
    let (top_dark, top_ink) = ink_on(mix(card, paper, 1.0 - top_transparency() / 100.0));
    let _ = root.set_attribute("data-top", if top_dark { "dark" } else { "light" });
    let _ = root.set_attribute("data-cards", if on_dark { "dark" } else { "light" });
    toggle_class(&root, "cards-own", own.is_some() || clear > 0.0);
    toggle_class(&root, "cards-color", own.is_some());
    if let Some(r) = root.dyn_ref::<HtmlElement>() {
        for (k, v) in [
            ("--card", hex(card)),
            ("--card-bg", format!("rgba({}, {}, {}, {:.2})", card[0].round(), card[1].round(), card[2].round(), 1.0 - clear / 100.0)),
            ("--card-ink", hex(ink)),
            ("--top-ink", hex(top_ink)),
            ("--top-solid", format!("{}%", 100.0 - top_transparency())),
        ] {
            let _ = r.style().set_property(k, &v);
        }
    }
}

fn set_color(c: &str) {
    ls_set("tt.cardColor", c);
    apply();
}

/// The "Cards and top bar" group in Options.
pub fn refresh_panel() {
    let Some(p) = by_id("cards-panel") else { return };
    while let Some(c) = p.last_element_child().filter(|c| c.tag_name() != "LEGEND") {
        c.remove();
    }
    let cur = color().map(hex);
    let swatch = |name: &str, c: &str, on: bool| h("button").attr("type", "button").cls(if on { "sw on" } else { "sw" }).attr("aria-pressed", if on { "true" } else { "false" }).attr("aria-label", name).attr("title", name).style("background", c);
    let mut row = h("div").cls("sw-row").child(swatch("Standard", "var(--sheet)", cur.is_none()).id("card-standard").click(|| {
        set_color("");
        refresh_panel();
    }));
    for (name, c) in COLORS {
        row = row.child(swatch(name, c, cur.as_deref() == Some(c)).click(move || {
            set_color(c);
            refresh_panel();
        }));
    }
    let own = cur.as_ref().is_some_and(|c| COLORS.iter().all(|x| x.1 != c));
    let shown = cur.clone().or_else(|| theme("--sheet").map(hex)).unwrap_or_else(|| "#1A2E24".into());
    let pick = h("input").attr("type", "color").id("card-color").value(&shown).on("input", |e| {
        if let Some(i) = e.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) {
            set_color(&i.value());
        }
    }).on("change", |_| refresh_panel());
    row = row.child(h("label").cls(if own { "sw-own on" } else { "sw-own" }).attr("for", "card-color").child(pick).child(h("span").txt("Any color")));
    let sample = h("div").cls("card-sample").attr("aria-hidden", "true").child(h("div").cls("sample-top").child(h("strong").txt("Top bar"))).child(h("div").cls("sample-card").child(h("strong").txt("Your card")).child(h("span").cls("muted small").txt("This is how your cards look.")));
    for e in [
        sample,
        h("p").cls("opt-q").txt("Color of the cards and the top bar"),
        row,
        h("label").cls("opt-q").attr("for", "card-clear").txt("Card transparency"),
        slider("card-clear", "tt.cardClear", transparency()),
        h("label").cls("opt-q").attr("for", "top-clear").txt("Top bar transparency"),
        slider("top-clear", "tt.topClear", top_transparency()),
        h("p").cls("small muted").txt("The more transparent, the better you see your background image. This stays on this device."),
    ] {
        let _ = p.append_child(&e.0);
    }
}
