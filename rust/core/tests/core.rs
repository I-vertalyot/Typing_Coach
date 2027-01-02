//! Checks ported from the web version's tests, plus the weak-word rules and text merging.

use std::collections::{BTreeMap, BTreeSet};
use typing_core::content::content;
use typing_core::course::{allowed_chars, resolve_course};
use typing_core::drills::XorShift;
use typing_core::layout::{data, Layout, Script};
use typing_core::progress::*;
use typing_core::state::*;
use typing_core::text::*;

const DAY: f64 = 86_400_000.0;
fn day_utc(ms: f64) -> String {
    // days since 1970 → civil date (UTC), good enough for tests
    let z = (ms / DAY).floor() as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

#[test]
fn day_keys() {
    assert_eq!(day_utc(0.0), "1970-01-01");
    assert_eq!(day_utc(1_795_000_000_000.0), "2026-11-18");
}

#[test]
fn drills_use_only_learned_characters_on_every_layout() {
    for id in &data().order {
        let lay = Layout::build(id);
        let course = resolve_course(&lay);
        assert_eq!(course.len(), 16);
        for (idx, l) in course.iter().enumerate() {
            let allowed = allowed_chars(&course, idx as isize);
            assert_eq!(l.ex.len(), 1, "{id} {}: a lesson is one line", l.id);
            assert!(l.ex[0].t.chars().count() <= 345, "{id} {} is too long", l.id);
            assert!(!l.intro.is_empty());
            for (i, e) in l.ex.iter().enumerate() {
                let extra: String = e.t.chars().filter(|c| !allowed.contains(c)).collect();
                assert!(extra.is_empty(), "{id} {} ex{} uses not-yet-learned {extra:?}", l.id, i + 1);
                let miss: String = e.t.chars().filter(|c| !lay.has(*c)).collect();
                assert!(miss.is_empty(), "{id} {} ex{} cannot be typed: {miss:?}", l.id, i + 1);
            }
            if let Some([a, b]) = l.num_row {
                assert!(l.ex[0].t.chars().count() >= 60, "{id} {}: {}", l.id, l.ex[0].t);
                assert_eq!(l.show.len(), (b - a + 1) as usize, "{id} {}", l.id);
            }
        }
    }
}

#[test]
fn capital_f_uses_right_shift_and_library_ids_are_clean() {
    for id in &data().order {
        // the key under the left index finger
        let k = Layout::build(id).key_for(if id == "ua" { 'А' } else { 'F' }).unwrap();
        assert!(k.shift && k.shift_code == Some("ShiftRight"), "{id}");
    }
    let ids: BTreeSet<&str> = content().library.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids.len(), content().library.len());
}

#[test]
fn clean_text_and_chunks() {
    let us = Layout::build("us");
    let cz = Layout::build("cz");
    assert_eq!(clean_text("It’s “great” – café…  naïve", Some(&us)), "It's \"great\" - cafe... naive");
    assert_eq!(clean_text("Dobrý den, příteli", Some(&cz)), "Dobrý den, příteli");
    assert_eq!(clean_text("Dobrý den", Some(&us)), "Dobry den");
    let long = (1..=30).map(|i| format!("This is sentence number {i} of my long text.")).collect::<Vec<_>>().join(" ");
    let parts = chunk_words(&long, 120);
    assert_eq!(parts.iter().map(|p| p.split(' ').count()).collect::<Vec<_>>(), vec![117, 117, 36]);
    assert_eq!(parts.join(" "), long);
    assert!(parts[0].ends_with('.'));
    let w130 = vec!["w"; 130].join(" ");
    assert_eq!(chunk_words(&w130, 120).len(), 1, "a short tail joins the part before");
}

#[test]
fn stars_and_speed() {
    assert_eq!(stars(89.0, 50.0, 10.0), 0);
    assert_eq!(stars(94.0, 50.0, 10.0), 1);
    assert_eq!(stars(96.0, 50.0, 10.0), 2);
    assert_eq!(stars(98.0, 50.0, 10.0), 3);
    assert_eq!(stars(98.0, 5.0, 10.0), 2);
    assert!((wpm(100, 60_000.0) - 20.0).abs() < 1e-9);
}

fn hist(id: &str, t: f64) -> Hist {
    Hist { id: id.into(), t, ..Default::default() }
}

#[test]
fn merge_progress() {
    let mut a = State::default();
    let mut b = State::default();
    a.history = vec![hist("a1", 1.0), hist("x", 3.0)];
    b.history = vec![hist("b1", 2.0), hist("x", 3.0)];
    a.lessons.insert("home-row".into(), LessonRec { ex: [(0, ExRec { s: 3.0, w: 8.0, a: 98.0 })].into() });
    b.lessons.insert("home-row".into(), LessonRec { ex: [(0, ExRec { s: 2.0, w: 10.0, a: 96.0 }), (1, ExRec { s: 1.0, w: 5.0, a: 91.0 })].into() });
    a.keys_by_dev.insert("devA".into(), [("a".to_string(), [10.0, 1.0])].into());
    b.keys_by_dev.insert("devB".into(), [("a".to_string(), [5.0, 2.0])].into());
    let m = merge(&a, &b, "devA");
    assert_eq!(m.state.history.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), vec!["a1", "b1", "x"]);
    assert_eq!(m.state.lessons["home-row"].ex[&0], ExRec { s: 3.0, w: 10.0, a: 98.0 });
    assert!(m.state.lessons["home-row"].ex.contains_key(&1));
    assert!(m.changed_vs_remote && m.changed_vs_local);
    let again = merge(&m.state, &m.state, "devA");
    assert!(!again.changed_vs_remote && !again.changed_vs_local, "merging identical copies is a no-op");
    assert_eq!(sum_pairs(&m.state.keys_by_dev)["a"], [15.0, 3.0]);
}

#[test]
fn key_reset_wins() {
    let mut a = State::default();
    a.keys_reset_at = 1000.0;
    a.history = vec![hist("h1", 5.0)];
    let mut b = State::default();
    b.keys_by_dev.insert("devB".into(), [("a".to_string(), [3.0, 3.0])].into());
    b.history = vec![hist("h2", 6.0)];
    let m = merge(&a, &b, "devA");
    assert!(m.state.keys_by_dev.is_empty());
    assert_eq!(m.state.keys_reset_at, 1000.0);
    assert!(m.changed_vs_remote);
    assert_eq!(m.state.history.len(), 2, "key reset keeps history");
}

#[test]
fn word_merges_and_text_positions() {
    let mut a = State::default();
    let mut b = State::default();
    a.word_days.insert("w_teacher".into(), vec!["2026-11-16".into(), "2026-11-17".into()]);
    b.word_days.insert("w_teacher".into(), vec!["2026-11-18".into()]);
    a.learned_words.insert("w_missed".into(), 5.0);
    b.learned_words.insert("w_class".into(), 6.0);
    a.text_prog.insert("x".into(), TextProg { next: 0.0, at: 200.0, best: 30.0, laps: 2.0 });
    b.text_prog.insert("x".into(), TextProg { next: 2.0, at: 100.0, best: 35.0, laps: 1.0 });
    let m = merge(&a, &b, "devA");
    assert_eq!(m.state.word_days["w_teacher"].join(","), "2026-11-16,2026-11-17,2026-11-18");
    assert!(m.state.learned_words.contains_key("w_missed") && m.state.learned_words.contains_key("w_class"));
    assert_eq!(m.state.text_prog["x"], TextProg { next: 0.0, at: 200.0, best: 35.0, laps: 2.0 }, "the newest position wins");
    assert!(!merge(&m.state, &m.state, "devA").changed_vs_remote);
}

#[test]
fn texts_merge_with_deletions() {
    let t = |id: &str, title: &str, at: f64| Text { id: id.into(), title: title.into(), body: "x".into(), updated_at: at, ..Default::default() };
    let mut a = State::default();
    let mut b = State::default();
    a.texts.insert("t1".into(), t("t1", "old", 1.0));
    b.texts.insert("t1".into(), t("t1", "new", 2.0));
    a.texts.insert("t2".into(), t("t2", "mine", 1.0));
    b.texts.insert("t3".into(), t("t3", "deleted", 1.0));
    a.texts_deleted.insert("t3".into(), 5.0);
    let m = merge(&a, &b, "devA");
    assert_eq!(m.state.texts["t1"].title, "new");
    assert!(m.state.texts.contains_key("t2"));
    assert!(!m.state.texts.contains_key("t3"), "a deletion newer than the last edit wins");
    assert!(m.changed_vs_local && m.changed_vs_remote);
}

#[test]
fn web_backup_restores() {
    let json = r#"{"app":"type-and-talk","v":1,"state":{"settings":{"layout":"uk"},"history":[{"id":"s1","t":5,"k":"drill","r":"common","w":20,"a":98,"c":100,"d":60}],"lessons":{"home-row":{"ex":{"0":{"s":3,"w":12,"a":99}}}}},"texts":{"t9":{"title":"Mail","body":"Hello there.","updatedAt":3}},"journal":[]}"#;
    let st = parse_backup(json).expect("backup");
    assert_eq!(st.settings.layout, "uk");
    assert_eq!(st.settings.on_error, "stop", "missing settings get defaults");
    assert_eq!(st.history.len(), 1);
    assert_eq!(st.lessons["home-row"].ex[&0].s, 3.0);
    assert_eq!(st.texts["t9"].id, "t9");
    assert!(parse_backup("{\"app\":\"other\"}").is_none());
    let back = parse_backup(&backup_json(&st)).unwrap();
    assert_eq!(back, st);
}

fn ctx<'a>(course: &'a [typing_core::content::Lesson], lay: &'a Layout, now: f64) -> Ctx<'a> {
    Ctx { course, layout: lay, now, day: &day_utc, dev: "devA" }
}

fn session(words: &[(&str, &str, u32)]) -> SessionStats {
    let mut m = BTreeMap::new();
    for (w, log, best) in words {
        let bad = log.matches('x').count() as u32;
        m.insert(w.to_string(), WordStat { ok: log.len() as u32 - bad, bad, run: 0, best_run: *best, log: log.to_string() });
    }
    SessionStats { wpm: 20.0, acc: 97.0, ms: 60_000.0, chars: 100, words: Some(m), ..Default::default() }
}

#[test]
fn weak_word_rules() {
    let lay = Layout::build("us");
    let course = resolve_course(&lay);
    let mut st = State::default();
    let t0 = 1_795_000_000_000.0; // 2026-11-18
    // day 1: two slips on "teacher" → one day only: not weak yet
    let cx = ctx(&course, &lay, t0);
    record_session(&mut st, &cx, "text", "t", "T", &session(&[("teacher", "oxxoo", 1), ("to", "xxooo", 0)]), "s1".into());
    assert!(weak_words(&st, &cx).is_empty(), "mistakes on one day are not enough");
    // day 2: another slip → mistakes on 2 days → weak; "to" never (2 letters)
    let cx = ctx(&course, &lay, t0 + DAY);
    record_session(&mut st, &cx, "text", "t", "T", &session(&[("teacher", "x", 0), ("to", "x", 0)]), "s2".into());
    let ww: Vec<String> = weak_words(&st, &cx).into_iter().map(|w| w.w).collect();
    assert_eq!(ww, vec!["teacher"]);
    // 5 good days within 14 (one day off in between) → strong
    let mut learned = vec![];
    for (i, d) in [2.0, 3.0, 5.0, 6.0, 7.0].iter().enumerate() {
        let cx = ctx(&course, &lay, t0 + d * DAY);
        learned = record_session(&mut st, &cx, "drill", "weakwords", "W", &session(&[("teacher", "ooooooo", 7)]), format!("g{i}"));
        if i < 4 {
            assert!(learned.is_empty());
            assert_eq!(weak_words(&st, &cx)[0].streak, i + 1);
        }
    }
    assert_eq!(learned, vec!["teacher"]);
    assert_eq!(learned_list(&st), vec!["teacher"]);
    // adding it again makes it weak again
    let (added, skipped) = add_weak_words(&mut st, "Teacher, 123 because", Script::Latin, t0 + 9.0 * DAY);
    assert_eq!(added, vec!["teacher", "because"]);
    assert_eq!(skipped, vec!["123"]);
    let cx = ctx(&course, &lay, t0 + 9.0 * DAY);
    assert_eq!(weak_words(&st, &cx).len(), 2);
    assert!(learned_list(&st).is_empty());
    // removed words stay out
    st.weak_removed.insert("w_because".into(), t0 + 10.0 * DAY);
    assert_eq!(weak_words(&st, &cx).len(), 1);
}

#[test]
fn weak_words_drill_has_every_word_seven_times_with_fillers() {
    let lay = Layout::build("us");
    let course = resolve_course(&lay);
    let mut st = State::default();
    let now = 1_795_000_000_000.0;
    add_weak_words(&mut st, "teacher because world light", Script::Latin, now);
    let cx = ctx(&course, &lay, now);
    let mut r = XorShift::new(42);
    let mut rng = || r.next_f64();
    let d = weak_words_drill(&st, &cx, 18, false, &mut rng);
    let w: Vec<&str> = d.split(' ').collect();
    for x in ["teacher", "because", "world", "light"] {
        assert_eq!(w.iter().filter(|y| **y == x).count(), 7, "{x} in {d}");
    }
    assert_eq!(w.len(), 28 + 28 / 3);
    assert!(w.windows(2).all(|p| p[0] != p[1]), "{d}");
    let timed = weak_words_drill(&st, &cx, 40, true, &mut rng);
    let tw: Vec<&str> = timed.split(' ').filter(|x| ["teacher", "because", "world", "light"].contains(x)).collect();
    assert_eq!(tw.len(), 40);
    for x in ["teacher", "because", "world", "light"] {
        assert!(tw[..4].contains(&x), "each round has every word");
    }
}

#[test]
fn drills_and_hands() {
    let lay = Layout::build("us");
    let course = resolve_course(&lay);
    let st = State::default();
    let mut r = XorShift::new(7);
    let mut rng = || r.next_f64();
    let (lw, _, _) = hand_words(&st, &course, &lay, "L");
    assert!(lw.iter().all(|w| w.chars().all(|c| "qwertasdfgzxcvb".contains(c))));
    let (rw, _, _) = hand_words(&st, &course, &lay, "R");
    assert!(rw.iter().all(|w| w.chars().all(|c| "yuiophjklnm".contains(c))));
    let d = weak_drill(&st, &course, 18, &mut rng);
    assert_eq!(d.split(' ').count(), 18);
    let known = allowed_chars(&course, 0);
    assert!(d.chars().all(|c| known.contains(&c)), "{d}");
}

#[test]
fn done_today_and_static_lessons() {
    let lay = Layout::build("us");
    let course = resolve_course(&lay);
    let mut st = State::default();
    let now = 1_795_000_000_000.0;
    let cx = ctx(&course, &lay, now);
    let s = SessionStats { wpm: 20.0, acc: 98.0, ms: 30_000.0, ..Default::default() };
    record_session(&mut st, &cx, "text", "t1:p0", "x", &s, "a".into());
    record_session(&mut st, &cx, "library", "home-row-warmup:0", "x", &s, "b".into());
    let set = done_today_set(&st, &cx);
    assert!(set.contains("text|t1:p") && set.contains("library|home-row-warmup:*"));
    assert!(!done_today_set(&st, &ctx(&course, &lay, now + DAY)).contains("text|t1:p"));
    let lessons = all_lessons(&st);
    assert_eq!(lessons.len(), 9);
    for l in &lessons {
        let w = count_words(&l.text);
        assert!((95..=120).contains(&w), "{} has {w} words", l.id);
        assert_eq!(lib_info(&st, l, &lay).parts, 1);
    }
    assert_eq!(sum_nums(&st.daily_by_dev)[&day_utc(now)], 60.0);
}

#[test]
fn reset_today_on_two_macs() {
    let day = "2026-12-21";
    let midnight = 1_000_000_000.0;
    let yesterday = midnight - 3_600_000.0;
    // Mac A and Mac B both practised today; A also yesterday
    let mut a = State::default();
    a.history = vec![hist("a-old", yesterday), hist("a1", midnight + 1000.0)];
    a.daily_by_dev.insert("A".into(), BTreeMap::from([("2026-12-20".to_string(), 300.0), (day.to_string(), 60.0)]));
    let mut b = State::default();
    b.history = vec![hist("b1", midnight + 2000.0)];
    b.daily_by_dev.insert("B".into(), BTreeMap::from([(day.to_string(), 120.0)]));
    let a = merge(&a, &b, "A").state;
    let b = merge(&b, &a, "B").state;
    assert_eq!(daily_totals(&a).get(day), Some(&180.0));

    // A resets today
    let mut a = a;
    reset_day(&mut a, day, midnight, midnight + 5000.0);
    assert_eq!(a.history.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), vec!["a-old"], "yesterday stays");
    assert_eq!(daily_totals(&a).get(day), None, "today's minutes start from zero");
    assert_eq!(daily_totals(&a).get("2026-12-20"), Some(&300.0), "yesterday's minutes stay");

    // B's file still has today's results: the merge must not bring them back
    let m = merge(&a, &b, "A");
    assert!(m.state.history.iter().all(|h| h.id != "b1"), "B's result from before the reset is dropped");
    assert_eq!(daily_totals(&m.state).get(day), None);
    assert!(m.changed_vs_remote, "B must learn about the reset");
    let mut a = m.state;
    // B merges A's file: B is reset too
    let mut b = merge(&b, &a, "B").state;
    assert!(b.history.iter().all(|h| h.id != "b1"));
    assert_eq!(daily_totals(&b).get(day), None);

    // after the reset both Macs practise again: only the new time and results count
    a.daily_by_dev.get_mut("A").unwrap().insert(day.into(), 60.0 + 45.0);
    a.history.push(hist("a2", midnight + 9000.0));
    b.daily_by_dev.get_mut("B").unwrap().insert(day.into(), 120.0 + 30.0);
    b.history.push(hist("b2", midnight + 9500.0));
    let a2 = merge(&a, &b, "A").state;
    assert_eq!(daily_totals(&a2).get(day), Some(&75.0));
    let ids: Vec<_> = a2.history.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(ids, vec!["a-old", "a2", "b2"]);

    // a later full reset clears the day markers too
    let mut c = a2.clone();
    c.reset_at = midnight + 20000.0;
    let m = merge(&c, &a2, "A").state;
    assert!(m.day_resets.is_empty());
}

#[test]
fn ukrainian_layout_texts_and_words() {
    use typing_core::content::{content_for, content_ua};
    use typing_core::layout::plain_char;
    let (us, ua) = (Layout::build("us"), Layout::build("ua"));
    let code = |c: char| ua.key_for(c).map(|k| (k.code, k.shift));
    assert_eq!(code('і'), Some(("KeyS", false)));
    assert_eq!(code('и'), Some(("KeyB", false)));
    assert_eq!(code('ґ'), Some(("Backquote", false)));
    assert_eq!(code('\''), Some(("Backslash", false)));
    assert_eq!(code('.'), Some(("Slash", false)));
    assert_eq!(code(','), Some(("Slash", true)));
    assert_eq!(code('?'), Some(("Digit7", true)));
    // the whole alphabet, and everything in the built-in Ukrainian lists, can be typed
    assert!(Script::Ukrainian.alphabet().chars().all(|c| ua.has(c)) && Script::Ukrainian.alphabet().chars().count() == 33);
    let c = content_ua();
    assert!(c.common.len() >= 500);
    for w in c.common.iter().chain(&c.hand_words) {
        assert!(w.chars().all(|c| ua.has(c)), "{w}");
    }
    for l in &c.library {
        assert_eq!(clean_text(&l.text, Some(&ua)), l.text, "{}", l.id);
    }
    // every kind of apostrophe, and й written as two characters
    assert_eq!(plain_char('\u{02bc}'), '\'');
    assert_eq!(clean_text("пʼять п’ять «и\u{306}»", Some(&ua)), "п'ять п'ять \"й\"");
    // a text gets the layout that can type it, whatever is chosen
    assert_eq!(us.for_text("Привіт, світе").id, "ua");
    assert_eq!(Layout::build("cz").for_text("Привіт").for_text("Hello").id, "cz");
    assert_eq!(ua.for_text("Hello, world").id, "us");
    assert_eq!(ua.for_text("1 2 3").id, "ua");
    assert_eq!(parts_of("Привіт, світе!", &us), vec!["Привіт, світе!"]);
    assert_eq!(parts_of("Hello there.", &ua), vec!["Hello there."]);
    // drills: Ukrainian words only, both hands have enough words
    let course = resolve_course(&ua);
    let day = |t: f64| day_utc(t);
    let mut st = State::default();
    let cx = Ctx { course: &course, layout: &ua, now: 1_795_000_000_000.0, day: &day, dev: "a" };
    for h in ["L", "R"] {
        let (words, set, _) = hand_words(&st, &course, &ua, h);
        assert!(words.len() >= 40, "{h}: {}", words.len());
        assert!(words.iter().all(|w| w.chars().all(|c| set.contains(&c))));
    }
    let (added, skipped) = add_weak_words(&mut st, "П’ять, because сьогодні", Script::Ukrainian, cx.now);
    assert_eq!((added, skipped), (vec!["п'ять".to_string(), "сьогодні".to_string()], vec!["because".to_string()]));
    add_weak_words(&mut st, "because", Script::Latin, cx.now);
    let names = |v: Vec<WeakWord>| v.into_iter().map(|x| x.w).collect::<BTreeSet<_>>();
    assert_eq!(names(weak_words(&st, &cx)), ["п'ять".to_string(), "сьогодні".to_string()].into());
    let en = resolve_course(&us);
    assert_eq!(names(weak_words(&st, &Ctx { course: &en, layout: &us, ..cx })), ["because".to_string()].into());
    // weak keys and "real words with these keys" stay in the alphabet, capitals too
    let kb = st.keys_by_dev.entry("a".into()).or_default();
    for c in ['q', 'ї', 'Щ'] {
        kb.insert(key_field(c), [5.0, 5.0]);
    }
    let mut x = 7u64;
    let mut rng = move || { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (x >> 33) as f64 / (1u64 << 31) as f64 };
    let t = weak_drill(&st, &course, 40, &mut rng);
    assert!(!t.contains('q') && t.contains('ї') && t.contains('Щ') && t.chars().all(|c| ua.has(c)), "{t}");
    st.settings.pick_keys = "qщ".into();
    st.settings.pick_mode = "focus".into();
    let t = pick_drill(&st, &course, 20, &mut rng);
    assert!(t.contains('щ') && !t.contains('q'), "{t}");
    assert!(!content_for(Script::Ukrainian).library.is_empty());
}

#[test]
fn old_course_results_are_deleted_and_the_rest_stays() {
    let rec = || LessonRec { ex: [(0, ExRec { s: 3.0, w: 20.0, a: 98.0 })].into() };
    let mut st = State::default();
    for id in ["home-row", "numrow-all", "ua-home-row", "st-home", "ua-st-home", "lib-home-row-warmup", "mode-phrases"] {
        st.lessons.insert(id.into(), rec());
    }
    assert!(drop_old_lessons(&mut st));
    assert_eq!(st.lessons.keys().cloned().collect::<BTreeSet<_>>(), ["st-home", "ua-st-home", "lib-home-row-warmup", "mode-phrases"].map(String::from).into());
    assert!(!drop_old_lessons(&mut st));
    // no new lesson uses an old id
    for id in ["us", "ua"] {
        for l in resolve_course(&Layout::build(id)) {
            st.lessons.insert(l.id.clone(), rec());
        }
    }
    assert!(!drop_old_lessons(&mut st));
}

#[test]
fn lessons_teach_new_keys_first_and_modes_make_one_line() {
    use typing_core::content::content_for;
    use typing_core::modes::{letters, phrases, symbols, LINE};
    let mut r = XorShift::new(5);
    let mut rng = || r.next_f64();
    for id in ["us", "ua"] {
        let lay = Layout::build(id);
        let course = resolve_course(&lay);
        for l in course.iter().take(6) {
            let first: String = l.ex[0].t.split(' ').take(4).collect();
            assert!(first.chars().all(|c| l.new_chars.contains(c)), "{} starts with its new keys: {first}", l.id);
        }
        let words = dictionary(&course);
        assert!(words.iter().all(|w| !is_pattern(w)) && words.len() > 400);
        // every phrase once before any comes again
        let all = &content_for(lay.script()).phrases;
        let (mut seen, mut typed) = (vec![], vec![]);
        while typed.len() + 8 < all.len() {
            let t = phrases(all, &mut seen, &mut rng);
            assert!(t.chars().count() <= LINE + 15 && t.chars().count() > 200, "{t}");
            assert!(t.chars().all(|c| lay.has(c)), "{t}");
            typed.extend(all.iter().filter(|p| t.contains(p.as_str())).cloned());
        }
        assert_eq!(typed.iter().collect::<BTreeSet<_>>().len(), typed.len());
        for _ in 0..30 {
            assert!(!phrases(all, &mut seen, &mut rng).is_empty());
        }
        let p = phrases(all, &mut vec![], &mut rng);
        let m = letters(&p, &mut rng);
        let sorted = |s: &str| { let mut v: Vec<char> = s.chars().collect(); v.sort(); v };
        assert!(m != p && sorted(&m) == sorted(&p));
    }
    for id in &data().order {
        let lay = Layout::build(id);
        let t = symbols(&lay, &mut rng);
        assert!(t.chars().all(|c| lay.has(c)) && t.split(' ').all(|w| w.chars().count() == 5), "{id} {t}");
        let n = |c: char| t.chars().filter(|x| *x == c).count();
        let counts: Vec<usize> = lay.char_to_key.keys().filter(|c| **c != ' ').map(|c| n(*c)).collect();
        assert!(counts.iter().max().unwrap() - counts.iter().min().unwrap() <= 1, "{id}: equally often");
    }
}

#[test]
fn new_words_make_a_good_line_for_every_lesson() {
    use typing_core::newline::new_line;
    let mut r = XorShift::new(77);
    let mut rng = || r.next_f64();
    for id in &data().order {
        let lay = Layout::build(id);
        let course = resolve_course(&lay);
        for (i, l) in course.iter().enumerate() {
            let allowed = allowed_chars(&course, i as isize);
            let mut seen = BTreeSet::new();
            for _ in 0..25 {
                let t = new_line(&lay, &course, i, &mut rng);
                let n = t.chars().count();
                assert!((200..=345).contains(&n) || l.num_row.is_some() && n >= 60, "{id} {} {n}: {t}", l.id);
                assert!(t.chars().all(|c| allowed.contains(&c) && lay.has(c)), "{id} {}: {t}", l.id);
                assert!(!t.contains("  ") && t.trim() == t, "{id} {}: {t}", l.id);
                // every new small letter and sign comes at least once
                for c in l.new_chars.chars().filter(|c| !c.is_uppercase() && *c != 'ґ') {
                    assert!(t.contains(c), "{id} {} has no {c}: {t}", l.id);
                }
                seen.insert(t);
            }
            assert!(seen.len() >= 24, "{id} {}: {} different lines", l.id, seen.len());
        }
    }
}
