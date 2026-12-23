//! The Practice page: quick drills, weak words, hand drills, static lessons and your texts.

use crate::app::{ctx_now, go, render, save_state, set_setting, with, Editing};
use crate::dom::*;
use crate::learn::{today_pill, DONE_TITLE};
use crate::sessions::{common_count, common_sizes, common_title, start_drill, start_library, start_text, text_parts};
use crate::typing::fmt_kpm;
use crate::widgets::menu_button;
use std::collections::BTreeSet;
use typing_core::content::LibraryLesson;
use typing_core::course::allowed_chars;
use typing_core::progress::{self as pg, LEARN_DAYS, LEARN_RUN, MY_GROUP};
use typing_core::layout::Script;
use typing_core::state::Text;
use typing_core::text::count_words;
use web_sys::Element;

fn uid(prefix: &str) -> String {
    format!("{prefix}{}{}", (js_sys::Math::random() * 1e9) as u64, (now() as u64) % 100_000)
}

pub fn length_picker(align_left: bool) -> El {
    let v = with(|a| a.state.settings.drill_time);
    let opts: Vec<(f64, String)> = crate::app::DRILL_TIMES.iter().map(|(v, l)| (*v, l.to_string())).collect();
    menu_button(if align_left { "length-left" } else { "length-right" }, "Timer", &opts, v, align_left, crate::app::pick_timer)
}

fn common_picker() -> El {
    let opts: Vec<(f64, String)> = common_sizes().iter().map(|n| (*n as f64, format!("Top {n}"))).collect();
    menu_button("common", "Words", &opts, common_count() as f64, true, |v| {
        set_setting(|s| s.common_count = v);
        render();
    })
}

fn drill_card(title: &str, body: El, act: Option<&'static str>, extra: Option<El>, done_key: &str, done: &BTreeSet<String>) -> El {
    let start = h("button").cls("btn ghost small").attr("type", "button").disabled(act.is_none()).child(icon("play")).txt("Start");
    let start = match act {
        Some(k) => start.click(move || {
            if k == "pick" {
                go("#keys")
            } else {
                start_drill(k)
            }
        }),
        None => start,
    };
    let today = !done_key.is_empty() && done.contains(done_key);
    h("div")
        .cls(if today { "panel drill done-today" } else { "panel drill" })
        .attr_if(today, "title", DONE_TITLE)
        .child(h("h3").txt(title))
        .child(h("div").cls("drill-body").child(body))
        .child(match extra {
            Some(x) => h("div").cls("cta-row").child(start).child(x),
            None => start,
        })
}

pub fn render_practice(view: &Element) {
    let done = ctx_now(|st, cx| pg::done_today_set(st, cx));
    let (weak, learned, has_keys, has_words, pick_keys, ww_all, lw) = with(|a| {
        let learned = allowed_chars(&a.course, pg::learned_index(&a.state, &a.course));
        (pg::weak_keys_in(&a.state, a.layout.script(), 5), learned, pg::has_key_stats(&a.state), pg::has_word_stats(&a.state), a.state.settings.pick_keys.chars().filter(|c| a.layout.script().fits(*c)).collect::<String>(), a.ww_show_all, crate::sessions::learned_words(&a.state, a.layout.script()))
    });
    let mut wrap = h("div").cls("wrap practice").child(h("header").cls("page-head").child(h("h1").cls("display").txt("Practice")).child(h("p").cls("lede").txt("Train your weak keys and words, type static lessons, or type your own texts.")));

    let weak_body = if weak.is_empty() {
        h("span").cls("muted small").txt("Type a few lessons first. Then your weakest keys appear here.")
    } else {
        h("span").cls("kcs").kids(weak.iter().map(|k| keycap(&key_label(k.c), "")))
    };
    let known_label = if learned.len() > 40 { "All letters".to_string() } else { learned.iter().filter(|c| **c != ' ').map(|c| c.to_uppercase().to_string()).collect::<Vec<_>>().join(" ") };

    // weak words
    let all = ctx_now(|st, cx| pg::weak_words(st, cx));
    let shown: Vec<&pg::WeakWord> = if ww_all { all.iter().collect() } else { all.iter().take(8).collect() };
    let ww_body = if shown.is_empty() {
        h("span").cls("muted small").txt("A word (3 letters or more) becomes weak when 2 or more of the last 10 times you typed it had a mistake, on 2 different days. Slips on your weak keys don’t count. You can also add words yourself.")
    } else {
        let words = h("span").cls("weak-words").kids(shown.iter().map(|x| {
            let w = x.w.clone();
            h("span")
                .cls(if x.today { "ww today" } else { "ww" })
                .attr("title", &format!("{} of {LEARN_DAYS} good days{}", x.streak, if x.today { ", done today" } else { "" }))
                .txt(&x.w)
                .opt((x.streak > 0).then(|| h("span").cls("ww-days").txt(&format!(" {}/{LEARN_DAYS}", x.streak))))
                .opt(x.today.then(|| h("span").cls("ww-ok").attr("aria-hidden", "true").txt(" ✓")))
                .child(h("button").cls("ww-x").attr("type", "button").attr("aria-label", &format!("Remove {}", x.w)).attr("title", &format!("Remove {}", x.w)).txt("×").click(move || remove_weak_word(&w)))
        }));
        let words = if all.len() > 8 {
            words.child(h("button").cls("linklike small ww-more").attr("type", "button").txt(&if ww_all { "Show fewer".to_string() } else { format!("Show all {} words", all.len()) }).click(|| {
                with(|a| a.ww_show_all = !a.ww_show_all);
                render();
            }))
        } else {
            words
        };
        h("div").cls("ww-body").child(words).child(h("span").cls("small muted").txt(&format!("Type a word right {LEARN_RUN} times in a row in one exercise, on {LEARN_DAYS} different days within 14 days, and it moves to your strong words.")))
    };
    let ww_extra = h("span")
        .cls("cta-row")
        .child(h("button").cls("btn ghost small ww-add").attr("type", "button").child(icon("plus")).txt("Add words").click(add_weak_words))
        .opt((has_words || !all.is_empty()).then(|| h("button").cls("btn danger-ghost small").attr("type", "button").child(icon("retry")).txt("Reset").click(reset_word_stats)));

    let mut drills = h("section")
        .cls("drills")
        .child(drill_card("Your weak keys", weak_body, (!weak.is_empty()).then_some("weak"), has_keys.then(|| reset_keys_button("Reset")), "drill|weak", &done))
        .child(drill_card("Words with keys you know", h("span").cls("muted small").txt(&known_label), Some("known"), None, "drill|known", &done))
        .child(drill_card(
            common_title(),
            h("div").cls("common-body").child(h("span").cls("muted small").txt(&format!("The {} most common words.", common_count()))).child(common_picker()),
            Some("common"),
            None,
            "drill|common",
            &done,
        ))
        .child(drill_card("Your weak words", ww_body, (!all.is_empty()).then_some("weakwords"), Some(ww_extra), "drill|weakwords", &done));
    if !lw.is_empty() {
        let body = h("div").cls("ww-body").child(h("span").cls("weak-words").kids(lw.iter().take(20).map(|w| h("span").cls("ww good").txt(w)))).opt((lw.len() > 20).then(|| h("span").cls("small muted").txt(&format!("+ {} more", lw.len() - 20))));
        drills = drills.child(drill_card("Strong learned words", body, Some("learned"), None, "drill|learned", &done));
    }
    drills = drills.child(hand_card(&done));
    let pick_body = if pick_keys.is_empty() {
        h("span").cls("muted small").txt("Pick the keys you want to practice.")
    } else {
        h("span").cls("muted small").child(h("span").cls("kcs").kids(pick_keys.chars().take(12).map(|c| keycap(&c.to_uppercase().to_string(), ""))))
    };
    drills = drills.child(drill_card("Choose keys", pick_body, Some("pick"), None, "drill|pick", &done));
    wrap = wrap.child(h("div").cls("sec-head row drills-head").child(h("h2").txt("Quick drills")).child(length_picker(false))).child(drills);
    wrap = wrap.child(static_lessons_block(&done));
    wrap = wrap.child(my_texts(&done));
    let _ = view.append_child(&wrap.0);
}

fn hand_card(done: &BTreeSet<String>) -> El {
    let (l, r) = with(|a| pg::hand_stats(&a.state, &a.layout));
    let weaker = match (l, r) {
        (Some(l), Some(r)) => Some(if l < r { "L" } else { "R" }),
        _ => None,
    };
    let pct = |a: Option<f64>| a.map(|a| format!("{}%", (a * 1000.0).round() / 10.0)).unwrap_or_else(|| "–".into());
    let kind_of = |hand: &str| match hand {
        "L" => "left",
        "R" => "right",
        _ => "alternate",
    };
    let btn = |hand: &'static str, label: &str| {
        let kind = kind_of(hand);
        let today = done.contains(&format!("drill|{kind}"));
        let mut c = format!("btn small {}", if weaker == Some(hand) { "primary" } else { "ghost" });
        if today {
            c.push_str(" done-today");
        }
        h("button").cls(&c).attr("type", "button").attr_if(today, "title", DONE_TITLE).child(icon("play")).txt(label).click(move || start_drill(kind))
    };
    let all_today = ["L", "R", "LR"].iter().all(|x| done.contains(&format!("drill|{}", kind_of(x))));
    let body = if l.is_none() && r.is_none() {
        h("span").cls("muted small").txt("Words you type with only one hand. Both hands: one left-hand word, then one right-hand word.")
    } else {
        h("span").cls("small muted").txt(&format!(
            "Correct keys: left {} · right {}{}",
            pct(l),
            pct(r),
            weaker.map(|w| format!(". Your {} hand needs more practice.", if w == "L" { "left" } else { "right" })).unwrap_or_default()
        ))
    };
    h("div")
        .cls(if all_today { "panel drill hand-card done-today" } else { "panel drill hand-card" })
        .child(h("h3").txt("Train your hands"))
        .child(h("div").cls("drill-body").child(body))
        .child(h("div").cls("cta-row").child(btn("L", "Left hand")).child(btn("R", "Right hand")).child(btn("LR", "Both hands")))
}

// ───────────── Weak words ─────────────

fn remove_weak_word(w: &str) {
    let f = format!("w_{w}");
    with(|a| a.state.weak_removed.insert(f, now()));
    save_state();
    toast(&format!("Removed “{w}” from Your weak words. It comes back only if you mistype it on 2 more days."));
    render();
}

fn add_weak_words() {
    let input = h("textarea").id("ww-input").cls("input area").attr("rows", "3").attr("placeholder", if with(|a| a.layout.script()) == Script::Ukrainian { "Наприклад: пам'ять, сьогодні, будь" } else { "For example: because, through, which" });
    let body = h("div")
        .child(h("p").cls("muted").txt("Write the words you want to practice, separated by spaces or commas. They stay in Your weak words until you learn them."))
        .child(h("label").attr("for", "ww-input").cls("visually-hidden").txt("Words"))
        .child(input.clone());
    let inp = input.0.clone();
    dialog(DialogOpts::new("Add weak words", "", "Add words").body(body), move || {
        let val = input_value(&inp);
        if val.trim().is_empty() {
            return;
        }
        let (added, skipped) = with(|a| pg::add_weak_words(&mut a.state, &val, a.layout.script(), now()));
        save_state();
        let mut msg = if added.is_empty() {
            "These words are already in Your weak words.".to_string()
        } else {
            format!("Added {} {} to Your weak words.", added.len(), if added.len() == 1 { "word" } else { "words" })
        };
        if !skipped.is_empty() {
            msg.push_str(&format!(" Skipped: {} ({}).", skipped.iter().take(5).cloned().collect::<Vec<_>>().join(", "), if with(|a| a.layout.script()) == Script::Ukrainian { "use only Ukrainian letters" } else { "use only the letters a to z" }));
        }
        toast(&msg);
        render();
    });
}

pub fn reset_word_stats() {
    dialog(
        DialogOpts::new("Reset weak words?", "The list of words you often mistype is deleted on all your devices. Lessons, stars and history stay.", "Reset weak words").danger(),
        || {
            with(|a| {
                let s = &mut a.state;
                s.words_by_dev.clear();
                s.word_log_by_dev.clear();
                s.weak_marked.clear();
                s.weak_removed.clear();
                s.word_days.clear();
                s.words_reset_at = now();
            });
            save_state();
            toast("Weak words reset.");
            render();
        },
    );
}

pub fn reset_keys_button(label: &str) -> El {
    h("button").cls("btn danger-ghost small").attr("type", "button").child(icon("retry")).txt(label).click(|| {
        dialog(
            DialogOpts::new("Reset weak keys?", "Your key statistics are deleted on all your devices: weak keys, mistakes by key and hand accuracy. Lessons, stars and history stay.", "Reset weak keys").danger(),
            || {
                with(|a| {
                    a.state.keys_by_dev.clear();
                    a.state.keys_reset_at = now();
                });
                save_state();
                toast("Weak keys reset. New statistics start now.");
                render();
            },
        )
    })
}

// ───────────── Static lessons ─────────────

fn reset_pos_button(id: String, name: String) -> El {
    h("button").cls("btn ghost small").attr("type", "button").attr("title", "Start again from part 1").child(icon("retry")).txt("Reset progress").click(move || {
        with(|a| pg::set_pos(&mut a.state, &id, 0, now()));
        save_state();
        toast(&format!("Progress reset. “{name}” starts from part 1."));
        render();
    })
}

fn static_lessons_block(done: &BTreeSet<String>) -> El {
    let (lessons, layout, editing) = with(|a| (pg::all_lessons(&a.state), a.layout.clone(), a.lib_editing.clone()));
    let mut sec = h("section").cls("library").id("static-lessons").child(
        h("div").cls("sec-head row").child(h("h2").txt("Static lessons")).opt(editing.is_none().then(|| {
            h("button").cls("btn primary lib-add").attr("type", "button").child(icon("plus")).txt("Add a lesson").click(|| {
                with(|a| a.lib_editing = Some(Editing::default()));
                render();
                set_timeout(0, || {
                    if let Some(t) = by_id("le-title") {
                        focus(&t);
                        scroll_into_view_center(&t);
                    }
                });
            })
        })),
    );
    sec = sec.child(h("p").cls("muted lib-lede").txt("The text is always the same, so you can repeat a lesson and compare your results."));
    if let Some(e) = editing {
        sec = sec.child(lib_editor(e, &lessons));
    }
    let mut groups: Vec<(String, Vec<LibraryLesson>)> = vec![];
    for l in lessons {
        match groups.iter_mut().find(|g| g.0 == l.group) {
            Some(g) => g.1.push(l),
            None => groups.push((l.group.clone(), vec![l])),
        }
    }
    let builtin: BTreeSet<String> = typing_core::content::content().library.iter().chain(&typing_core::content::content_ua().library).map(|l| l.id.clone()).collect();
    for (name, items) in groups {
        let rows = items.into_iter().map(|l| {
            let info = with(|a| pg::lib_info(&a.state, &l, &layout));
            let words = count_words(&l.text);
            let today = done.contains(&format!("library|{}:*", l.id));
            let own = !builtin.contains(&l.id);
            let sub = format!(
                "{words} words{}{}",
                if info.parts > 1 { format!(" · {} parts{}", info.parts, if info.next > 0 { format!(", next: part {}", info.next + 1) } else { String::new() }) } else { String::new() },
                if info.best_w > 0.0 { format!(" · best {} KPM", fmt_kpm(info.best_w)) } else { String::new() }
            );
            let next = info.next;
            let l1 = l.clone();
            let start = h("button")
                .cls("btn primary small")
                .attr("type", "button")
                .child(icon("play"))
                .txt(&if next > 0 { format!("Continue part {}", next + 1) } else if info.stars > 0 { "Again".into() } else { "Start".into() })
                .click(move || start_library(l1.clone(), next));
            let mut actions = h("div").cls("tr-actions").opt((info.stars > 0).then(|| star_row(info.stars, 3))).child(start).opt((next > 0).then(|| reset_pos_button(format!("lib:{}", l.id), l.title.clone())));
            if own {
                let (l2, l3) = (l.clone(), l.clone());
                actions = actions
                    .child(h("button").cls("btn ghost small icon-only").attr("type", "button").attr("aria-label", &format!("Edit {}", l.title)).child(icon("edit")).click(move || {
                        with(|a| a.lib_editing = Some(Editing { id: Some(l2.id.clone()), title: l2.title.clone(), group: l2.group.clone(), note: l2.note.clone(), body: l2.text.clone() }));
                        render();
                        set_timeout(0, || {
                            if let Some(e) = by_id("le-title") {
                                scroll_into_view_center(&e);
                            }
                        });
                    }))
                    .child(h("button").cls("btn ghost small icon-only").attr("type", "button").attr("aria-label", &format!("Delete {}", l.title)).child(icon("trash")).click(move || delete_text(l3.id.clone(), l3.title.clone(), true)));
            }
            h("li")
                .cls(if today { "text-row done-today" } else { "text-row" })
                .attr_if(today, "title", DONE_TITLE)
                .child(h("div").cls("tr-main").child(h("strong").txt(&l.title).opt(today.then(today_pill))).child(h("span").cls("muted small").txt(&sub)))
                .child(h("span").cls(if info.times > 0 { "lib-count" } else { "lib-count zero" }).attr("title", "Times you finished this lesson").txt(&if info.times > 0 {
                    format!("Finished {} {}", info.times, if info.times == 1 { "time" } else { "times" })
                } else {
                    "Not finished yet".into()
                }))
                .child(actions)
        });
        sec = sec.child(h("div").cls("lib-group").child(h("h3").txt(&name)).child(h("ul").cls("text-list").kids(rows)));
    }
    sec
}

fn lost_chars(body: &str) -> Vec<char> {
    let layout = with(|a| a.layout.clone());
    let mut lost: Vec<char> = vec![];
    for ch in body.split_whitespace().collect::<Vec<_>>().join(" ").chars() {
        if !layout.has(ch) && !"‘’“”–—…".contains(ch) && !lost.contains(&ch) {
            lost.push(ch);
        }
    }
    lost
}

fn lib_editor(e: Editing, lessons: &[LibraryLesson]) -> El {
    let title = h("input").id("le-title").cls("input").attr("maxlength", "80").attr("placeholder", "For example: Emails at work").value(&e.title);
    let group = h("input").id("le-group").cls("input").attr("maxlength", "40").attr("list", "le-groups").attr("placeholder", MY_GROUP).value(&e.group);
    let mut gs: Vec<String> = vec![];
    for l in lessons {
        if !gs.contains(&l.group) {
            gs.push(l.group.clone());
        }
    }
    let groups = h("datalist").id("le-groups").kids(gs.iter().map(|g| h("option").attr("value", g)));
    let note = h("input").id("le-note").cls("input").attr("maxlength", "160").attr("placeholder", "Optional: one short line shown above the text").value(&e.note);
    let body = h("textarea").id("le-body").cls("input area").attr("rows", "7").attr("maxlength", "20000").attr("placeholder", "Paste or write the lesson text. About 100 words takes about 2 minutes.").value(&e.body);
    let count = h("span").cls("small muted");
    let warn = h("p").cls("small warn").hidden(true);
    let upd = {
        let (t, g, n, b, c, w) = (title.0.clone(), group.0.clone(), note.0.clone(), body.0.clone(), count.0.clone(), warn.0.clone());
        move || {
            let text = input_value(&b);
            let words = count_words(&text);
            let parts = if text.trim().is_empty() { 0 } else { with(|a| pg::parts_of(&text, &a.layout).len()) };
            set_text(&c, &format!("{words} words · about {} min{}", ((words as f64) / 50.0).round().max(1.0), if parts > 1 { format!(" · {parts} parts") } else { String::new() }));
            let lost = lost_chars(&text);
            set_hidden(&w, lost.is_empty());
            let name = with(|a| a.layout.name.clone());
            set_text(&w, &if lost.is_empty() { String::new() } else { format!("Your {name} keyboard has no key for: {}. These characters are changed or skipped when you type.", lost.iter().take(12).map(|c| c.to_string()).collect::<Vec<_>>().join(" ")) });
            with(|a| {
                if let Some(ed) = a.lib_editing.as_mut() {
                    ed.title = input_value(&t);
                    ed.group = input_value(&g);
                    ed.note = input_value(&n);
                    ed.body = text.clone();
                }
            });
        }
    };
    let upd = std::rc::Rc::new(upd);
    for el in [&title, &group, &note, &body] {
        let u = upd.clone();
        let _ = el.clone().on("input", move |_| u());
    }
    {
        let u = upd.clone();
        set_timeout(0, move || u());
    }
    let id = e.id.clone();
    let save = {
        let (t, g, n, b) = (title.0.clone(), group.0.clone(), note.0.clone(), body.0.clone());
        move || {
            let text = input_value(&b).trim().to_string();
            if text.is_empty() {
                toast("Write or paste the lesson text first.");
                focus(&b);
                return;
            }
            let now = now();
            let tid = id.clone().unwrap_or_else(|| uid("t"));
            let is_new = id.is_none();
            let title_v = input_value(&t).trim().to_string();
            let title_v = if title_v.is_empty() { text.split_whitespace().take(5).collect::<Vec<_>>().join(" ") } else { title_v };
            let group_v = input_value(&g).trim().to_string();
            with(|a| {
                let old = a.state.texts.get(&tid).cloned();
                let t = Text {
                    id: tid.clone(),
                    title: title_v,
                    body: text,
                    created_at: old.as_ref().map(|o| o.created_at).unwrap_or(now),
                    updated_at: now,
                    src: "user".into(),
                    lib: true,
                    group: if group_v.is_empty() { MY_GROUP.into() } else { group_v },
                    note: input_value(&n).trim().to_string(),
                };
                a.state.texts.insert(tid.clone(), t);
                a.lib_editing = None;
            });
            save_state();
            toast(if is_new { "Lesson added to Static lessons." } else { "Lesson saved." });
            render();
        }
    };
    h("div")
        .cls("panel editor lib-editor")
        .child(h("h2").txt(if e.id.is_some() { "Edit lesson" } else { "Add a lesson" }))
        .child(h("label").attr("for", "le-title").txt("Title"))
        .child(title)
        .child(h("label").attr("for", "le-group").txt("Group"))
        .child(group)
        .child(groups)
        .child(h("label").attr("for", "le-note").txt("Note"))
        .child(note)
        .child(h("label").attr("for", "le-body").txt("Text"))
        .child(body)
        .child(h("div").cls("editor-foot").child(count))
        .child(warn)
        .child(
            h("div")
                .cls("cta-row")
                .child(h("button").cls("btn primary").attr("type", "button").txt(if e.id.is_some() { "Save changes" } else { "Add lesson" }).click(save))
                .child(h("button").cls("btn ghost").attr("type", "button").txt("Cancel").click(|| {
                    with(|a| a.lib_editing = None);
                    render();
                })),
        )
}

fn delete_text(id: String, title: String, lesson: bool) {
    let (t, body) = if lesson {
        (format!("Delete “{}”?", if title.is_empty() { "this lesson" } else { &title }), "This removes the lesson and its results from all your devices.")
    } else {
        (format!("Delete “{}”?", if title.is_empty() { "this text" } else { &title }), "This removes the text from all your devices.")
    };
    dialog(DialogOpts::new(&t, body, "Delete").danger(), move || {
        with(|a| {
            a.state.texts.remove(&id);
            a.state.texts_deleted.insert(id.clone(), now());
            a.state.lessons.remove(&format!("lib-{id}"));
            a.state.text_prog.remove(&id);
        });
        save_state();
        toast(if lesson { "Lesson deleted." } else { "Text deleted." });
        render();
    });
}

// ───────────── Your texts ─────────────

fn my_texts(done: &BTreeSet<String>) -> El {
    let (mut list, editing): (Vec<Text>, Option<Editing>) = with(|a| (a.state.texts.values().filter(|t| !t.lib).cloned().collect(), a.text_editing.clone()));
    list.sort_by(|a, b| b.updated_at.partial_cmp(&a.updated_at).unwrap_or(std::cmp::Ordering::Equal));
    let open = || {
        with(|a| a.text_editing = Some(Editing::default()));
        render();
    };
    let mut mine = h("section").cls("my-texts").child(h("div").cls("sec-head row").child(h("h2").txt("My texts")).opt(editing.is_none().then(|| h("button").cls("btn primary").attr("type", "button").child(icon("plus")).txt("Add a text").click(open))));
    if let Some(e) = editing.clone() {
        mine = mine.child(text_editor(e));
    }
    if list.is_empty() && editing.is_none() {
        mine = mine.child(
            h("div")
                .cls("panel empty")
                .child(h("p").txt("Add any text you want to practice: an email you need to write, a song you like, or notes from work."))
                .child(h("button").cls("btn ghost").attr("type", "button").child(icon("plus")).txt("Add your first text").click(open)),
        );
    }
    if !list.is_empty() {
        mine = mine.child(h("ul").cls("text-list").kids(list.into_iter().map(|t| text_row(t, done))));
    }
    mine
}

fn text_row(t: Text, done: &BTreeSet<String>) -> El {
    let (prog, times) = with(|a| (a.state.text_prog.get(&t.id).copied().unwrap_or_default(), pg::text_times(&a.state, &t.id)));
    let words = count_words(&t.body);
    let n_parts = text_parts(&t).len();
    let next = (prog.next as usize).min(n_parts.saturating_sub(1));
    let today = done.contains(&format!("text|{}", t.id)) || done.contains(&format!("text|{}:p", t.id));
    let title = if t.title.is_empty() { "Untitled text".to_string() } else { t.title.clone() };
    let sub = format!(
        "{words} words · about {} min{}{}",
        ((words as f64) / 50.0).round().max(1.0),
        if n_parts > 1 { format!(" · {n_parts} parts{}", if next > 0 { format!(", next: part {}", next + 1) } else { String::new() }) } else { String::new() },
        if prog.best > 0.0 { format!(" · best {} KPM", fmt_kpm(prog.best)) } else { String::new() }
    );
    let (t1, t2, t3) = (t.clone(), t.clone(), t.clone());
    h("li")
        .cls(if today { "text-row done-today" } else { "text-row" })
        .attr_if(today, "title", DONE_TITLE)
        .child(h("div").cls("tr-main").child(h("strong").txt(&title).opt(today.then(today_pill))).child(h("span").cls("muted small").txt(&sub)))
        .child(h("span").cls(if times > 0 { "lib-count" } else { "lib-count zero" }).attr("title", "Times you typed this text to the end").txt(&if times > 0 {
            format!("Finished {times} {}", if times == 1 { "time" } else { "times" })
        } else {
            "Not finished yet".into()
        }))
        .child(
            h("div")
                .cls("tr-actions")
                .child(h("button").cls("btn primary small").attr("type", "button").child(icon("play")).txt(&if next > 0 { format!("Continue part {}", next + 1) } else if times > 0 { "Again".into() } else { "Practice".into() }).click(move || start_text(t1.clone(), None)))
                .opt((next > 0).then(|| reset_pos_button(t.id.clone(), if t.title.is_empty() { "this text".into() } else { t.title.clone() })))
                .child(h("button").cls("btn ghost small icon-only").attr("type", "button").attr("aria-label", &format!("Edit {title}")).child(icon("edit")).click(move || {
                    with(|a| a.text_editing = Some(Editing { id: Some(t2.id.clone()), title: t2.title.clone(), body: t2.body.clone(), ..Default::default() }));
                    render();
                }))
                .child(h("button").cls("btn ghost small icon-only").attr("type", "button").attr("aria-label", &format!("Delete {title}")).child(icon("trash")).click(move || delete_text(t3.id.clone(), t3.title.clone(), false))),
        )
}

fn text_editor(e: Editing) -> El {
    let title = h("input").id("te-title").cls("input").attr("type", "text").attr("maxlength", "80").attr("placeholder", "For example: Email to my landlord").value(&e.title);
    let body = h("textarea").id("te-body").cls("input area").attr("rows", "8").attr("maxlength", "50000").attr("placeholder", "Paste or write your text here.").value(&e.body);
    let count = h("span").cls("small muted");
    let warn = h("p").cls("small warn").hidden(true);
    let upd = std::rc::Rc::new({
        let (t, b, c, w) = (title.0.clone(), body.0.clone(), count.0.clone(), warn.0.clone());
        move || {
            let text = input_value(&b);
            set_text(&c, &format!("{} words", count_words(&text)));
            let lost = lost_chars(&text);
            set_hidden(&w, lost.is_empty());
            let name = with(|a| a.layout.name.clone());
            set_text(&w, &if lost.is_empty() { String::new() } else { format!("Your {name} keyboard has no key for: {}. These characters are changed or skipped when you practice.", lost.iter().take(12).map(|c| c.to_string()).collect::<Vec<_>>().join(" ")) });
            with(|a| {
                if let Some(ed) = a.text_editing.as_mut() {
                    ed.title = input_value(&t);
                    ed.body = text.clone();
                }
            });
        }
    });
    for el in [&title, &body] {
        let u = upd.clone();
        let _ = el.clone().on("input", move |_| u());
    }
    {
        let u = upd.clone();
        set_timeout(0, move || u());
    }
    // open a .txt file
    let file = {
        let (b, t, u) = (body.0.clone(), title.0.clone(), upd.clone());
        h("input").id("te-file").attr("type", "file").attr("accept", ".txt,.md,text/plain").cls("visually-hidden").on("change", move |ev| {
            let Some(inp) = ev.target().and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlInputElement>(t).ok()) else { return };
            let Some(f) = inp.files().and_then(|l| l.get(0)) else { return };
            if f.size() > 400_000.0 {
                toast("This file is too big. Use a text under 50,000 characters.");
                return;
            }
            let name = f.name();
            let (b, t, u) = (b.clone(), t.clone(), u.clone());
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(v) = wasm_bindgen_futures::JsFuture::from(f.text()).await {
                    let s: String = v.as_string().unwrap_or_default().chars().take(50_000).collect();
                    if let Some(ta) = wasm_bindgen::JsCast::dyn_ref::<web_sys::HtmlTextAreaElement>(&b) {
                        ta.set_value(&s);
                    }
                    if input_value(&t).is_empty() {
                        if let Some(ti) = wasm_bindgen::JsCast::dyn_ref::<web_sys::HtmlInputElement>(&t) {
                            ti.set_value(name.trim_end_matches(".txt").trim_end_matches(".md"));
                        }
                    }
                    u();
                }
            });
        })
    };
    let id = e.id.clone();
    let save = {
        let (t, b) = (title.0.clone(), body.0.clone());
        move || {
            let text = input_value(&b).trim().to_string();
            if text.is_empty() {
                toast("Write or paste some text first.");
                focus(&b);
                return;
            }
            let now = now();
            let tid = id.clone().unwrap_or_else(|| uid("t"));
            let tv = input_value(&t).trim().to_string();
            let tv = if tv.is_empty() { text.split_whitespace().take(5).collect::<Vec<_>>().join(" ") } else { tv };
            with(|a| {
                let created = a.state.texts.get(&tid).map(|o| o.created_at).unwrap_or(now);
                a.state.texts.insert(tid.clone(), Text { id: tid.clone(), title: tv, body: text, created_at: created, updated_at: now, src: "user".into(), ..Default::default() });
                a.text_editing = None;
            });
            save_state();
            toast("Saved to My texts.");
            render();
        }
    };
    h("div")
        .cls("panel editor")
        .child(h("label").attr("for", "te-title").txt("Title"))
        .child(title)
        .child(h("label").attr("for", "te-body").txt("Text"))
        .child(body)
        .child(h("div").cls("editor-foot").child(count).child(h("label").cls("btn ghost small").attr("for", "te-file").txt("Open a .txt file")).child(file))
        .child(warn)
        .child(
            h("div")
                .cls("cta-row")
                .child(h("button").cls("btn primary").attr("type", "button").txt(if e.id.is_some() { "Save changes" } else { "Save text" }).click(save))
                .child(h("button").cls("btn ghost").attr("type", "button").txt("Cancel").click(|| {
                    with(|a| a.text_editing = None);
                    render();
                })),
        )
}
