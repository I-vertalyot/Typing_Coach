//! Choose keys: click the keys you want to practice.

use crate::app::{save_state, with};
use crate::dom::*;
use crate::practice::length_picker;
use crate::sessions::start_drill;
use crate::widgets::Keyboard;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use typing_core::content::content_for;
use typing_core::layout::{is_dead, plain_char, Script};
use typing_core::progress as pg;
use web_sys::Element;

pub fn render_pick_keys(view: &Element) {
    let (layout, picked, mode, course) = with(|a| (a.layout.clone(), a.state.settings.pick_keys.chars().collect::<BTreeSet<char>>(), a.state.settings.pick_mode.clone(), a.course.clone()));
    // keys of the other alphabet stay saved, but are not shown
    let script = layout.script();
    let (picked, others): (BTreeSet<char>, BTreeSet<char>) = picked.into_iter().partition(|c| script.fits(*c));
    let others: String = others.into_iter().collect();
    let picked = Rc::new(RefCell::new(picked));
    let mode = Rc::new(RefCell::new(mode));
    let words_all: Rc<Vec<String>> = Rc::new({
        let mut s: BTreeSet<String> = pg::dictionary(&course).into_iter().collect();
        s.extend(content_for(script).hand_words.iter().cloned());
        s.into_iter().filter(|w| w.chars().count() > 1).collect()
    });
    let input = h("input").id("pick-input").cls("input").attr("type", "text").attr("maxlength", "40").attr("autocomplete", "off").attr("spellcheck", "false").attr("placeholder", if script == Script::Ukrainian { "For example: їєґщ" } else { "For example: qzxp" }).value(&picked.borrow().iter().collect::<String>());
    let start_btn = h("button").cls("btn primary big").attr("type", "button").child(icon("play")).txt("Start").click(|| start_drill("pick"));
    let info = h("p").cls("small muted");
    let kb_cell: Rc<RefCell<Option<Rc<Keyboard>>>> = Rc::new(RefCell::new(None));
    let update: Rc<dyn Fn()> = {
        let (picked, mode, input, start_btn, info, kb_cell, words_all) = (picked.clone(), mode.clone(), input.0.clone(), start_btn.0.clone(), info.0.clone(), kb_cell.clone(), words_all.clone());
        Rc::new(move || {
            let p = picked.borrow().clone();
            let s: String = p.iter().collect();
            with(|a| {
                a.state.settings.pick_keys = format!("{s}{others}");
                a.state.settings.pick_mode = mode.borrow().clone();
                a.state.settings_at = now();
            });
            if let Some(i) = wasm_bindgen::JsCast::dyn_ref::<web_sys::HtmlInputElement>(&input) {
                if i.value() != s {
                    i.set_value(&s);
                }
            }
            if let Some(kb) = kb_cell.borrow().as_ref() {
                kb.set_picked(&p);
            }
            if p.is_empty() {
                let _ = start_btn.set_attribute("disabled", "");
            } else {
                let _ = start_btn.remove_attribute("disabled");
            }
            let words: Vec<&String> = words_all.iter().filter(|w| w.chars().all(|c| p.contains(&c))).collect();
            let msg = if p.is_empty() {
                "No keys chosen yet.".to_string()
            } else if *mode.borrow() == "only" {
                if words.len() >= 6 {
                    format!("{} real words use only these keys, for example: {}.", words.len(), words.iter().take(5).map(|s| s.as_str()).collect::<Vec<_>>().join(", "))
                } else {
                    format!("Few real words use only these keys, so you will mostly type key groups like “{}”.", p.iter().take(3).collect::<String>())
                }
            } else {
                "You will type real words that contain these keys.".to_string()
            };
            set_text(&info, &msg);
            save_state();
        })
    };
    let kb = {
        let (picked, update, map) = (picked.clone(), update.clone(), layout.map);
        Keyboard::new(
            &layout,
            Some(Rc::new(move |code: String| {
                let Some(m) = map.get(&code) else { return };
                let ch = &m[0];
                if ch.is_empty() || is_dead(ch) {
                    return;
                }
                let c = ch.chars().next().unwrap();
                {
                    let mut p = picked.borrow_mut();
                    if !p.remove(&c) {
                        p.insert(c);
                    }
                }
                update();
            })),
        )
    };
    *kb_cell.borrow_mut() = Some(kb.clone());
    {
        let (picked, update, lay) = (picked.clone(), update.clone(), layout.clone());
        let inp = input.0.clone();
        let _ = input.clone().on("input", move |_| {
            let v = input_value(&inp).to_lowercase();
            {
                let mut p = picked.borrow_mut();
                p.clear();
                for c in v.chars().map(plain_char) {
                    if c != ' ' && lay.has(c) {
                        p.insert(c);
                    }
                }
            }
            update();
        });
    }
    let radio = |v: &'static str, label: &str| {
        let (mode, update) = (mode.clone(), update.clone());
        let on = *mode.borrow() == v;
        let r = h("input").attr("type", "radio").attr("name", "pickmode").id(&format!("pick-{v}")).checked(on).on("change", move |_| {
            *mode.borrow_mut() = v.to_string();
            update();
        });
        h("label").cls("radio").attr("for", &format!("pick-{v}")).child(r).child(h("span").txt(label))
    };
    let quick = |label: &str, chars: String| {
        let (picked, update) = (picked.clone(), update.clone());
        h("button").cls("chip").attr("type", "button").txt(label).click(move || {
            {
                let mut p = picked.borrow_mut();
                p.clear();
                p.extend(chars.chars());
            }
            update();
        })
    };
    let qwertz = layout.id == "cz" || layout.id == "de";
    let hand = |hd: &str| script.alphabet().chars().filter(|c| layout.hand_of(*c) == Some(hd)).collect::<String>();
    let weak: String = with(|a| pg::weak_keys_in(&a.state, script, 6)).iter().flat_map(|k| k.c.to_lowercase()).filter(|c| *c != ' ').collect();
    let rows: [&str; 3] = if script == Script::Ukrainian {
        ["фівапролджє", "йцукенгшщзхї", "ячсмитьбю"]
    } else if qwertz {
        ["asdfghjkl", "qwertzuiop", "yxcvbnm"]
    } else {
        ["asdfghjkl", "qwertyuiop", "zxcvbnm"]
    };
    let ideas = h("div")
        .cls("ideas")
        .child(h("span").cls("small muted").txt("Quick choice:"))
        .child(quick("Home row", rows[0].into()))
        .child(quick("Top row", rows[1].into()))
        .child(quick("Bottom row", rows[2].into()))
        .child(quick("Left hand", hand("L")))
        .child(quick("Right hand", hand("R")))
        .opt((!weak.is_empty()).then(|| quick("My weak keys", weak.clone())))
        .child(quick("Clear", String::new()));
    let wrap = h("div")
        .cls("wrap pick")
        .child(h("a").cls("back").attr("href", "#practice").child(icon("back")).txt("Practice"))
        .child(h("header").cls("page-head").child(h("h1").cls("display").txt("Choose keys")).child(h("p").cls("lede").txt("Click the keys you want to practice, or type them in the box. Then start.")))
        .child(
            h("section")
                .cls("panel pick-panel")
                .child(ideas)
                .child(h("div").cls("kb-wrap").child(kb.el.clone()))
                .child(h("div").cls("field").child(h("label").attr("for", "pick-input").txt("Your keys")).child(input))
                .child(h("div").cls("row-inline").child(radio("only", "Only these keys")).child(radio("focus", "Real words with these keys")))
                .child(length_picker(true))
                .child(info)
                .child(start_btn),
        );
    let _ = view.append_child(&wrap.0);
    update();
}
