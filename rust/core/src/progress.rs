//! Everything derived from your progress: lessons done, weak keys, weak words, drills, recording a
//! finished exercise. No UI here; the time of day and randomness come in from the caller.

use crate::content::{content_for, course_script, Lesson, LibraryLesson};
use crate::course::allowed_chars;
use crate::drills::{make_drill, pick, shuffle, Rng};
use crate::layout::{finger, is_cyrillic, is_word_letter, script_of, Layout, Script};
use crate::state::*;
use crate::text::{chunk_words, clean_text, round1};
use std::collections::{BTreeMap, BTreeSet};

/// Long lessons and texts stop after about this many words.
pub const PART_WORDS: usize = 120;
/// A weak word becomes strong when it is typed right this many times in a row in one exercise…
pub const LEARN_RUN: u32 = 7;
/// …on this many different days…
pub const LEARN_DAYS: usize = 5;
/// …within this many days.
pub const LEARN_WINDOW: f64 = 14.0;
pub const WORD_LOG: usize = 10;
pub const WEAK_MIN_LEN: usize = 3;
pub const WEAK_MIN_TYPED: usize = 5;
pub const WEAK_MIN_BAD: usize = 2;
pub const WEAK_MIN_DAYS: usize = 2;
pub const DAY_MS: f64 = 86_400_000.0;

/// What the logic needs from the outside world.
pub struct Ctx<'a> {
    pub course: &'a [Lesson],
    pub layout: &'a Layout,
    pub now: f64,
    /// Local day key ("YYYY-MM-DD") of a time in ms.
    pub day: &'a dyn Fn(f64) -> String,
    pub dev: &'a str,
}

impl<'a> Ctx<'a> {
    pub fn today(&self) -> String {
        (self.day)(self.now)
    }
}

// ───────────── Lessons ─────────────

pub struct LessonInfo {
    pub done: usize,
    pub total: usize,
    pub complete: bool,
    pub stars: u8,
    pub started: bool,
}

pub fn lesson_info(st: &State, l: &Lesson) -> LessonInfo {
    let total = l.ex.len();
    let rec = st.lessons.get(&l.id);
    let (mut done, mut min_s) = (0, 3.0f64);
    for i in 0..total {
        if let Some(e) = rec.and_then(|r| r.ex.get(&(i as u32))) {
            if e.s >= 1.0 {
                done += 1;
                min_s = min_s.min(e.s);
            }
        }
    }
    let complete = done == total;
    LessonInfo { done, total, complete, stars: if complete { min_s as u8 } else { 0 }, started: done > 0 }
}

pub fn next_lesson_index(st: &State, course: &[Lesson]) -> Option<usize> {
    course.iter().position(|l| !lesson_info(st, l).complete)
}

/// The furthest lesson the learner started.
pub fn learned_index(st: &State, course: &[Lesson]) -> isize {
    let mut idx = 0isize;
    for (i, l) in course.iter().enumerate() {
        if lesson_info(st, l).started {
            idx = idx.max(if l.part == 1 { i as isize } else { 12 });
        }
    }
    idx
}

pub fn speed_factor(st: &State) -> f64 {
    if st.settings.speed > 0.0 { st.settings.speed } else { 1.0 }
}

/// Words per minute needed for 3 stars.
pub fn target_for(st: &State, wpm: f64) -> f64 {
    (wpm * speed_factor(st)).round().max(6.0)
}

// ───────────── Keys ─────────────

/// Per-key counters are stored as "k" + code point ("k32" = space).
pub fn key_field(c: char) -> String {
    format!("k{}", c as u32)
}

pub fn key_totals(st: &State) -> BTreeMap<char, [f64; 2]> {
    let mut out = BTreeMap::new();
    for (k, v) in sum_pairs(&st.keys_by_dev) {
        let c = k.strip_prefix('k').and_then(|n| n.parse::<u32>().ok()).and_then(char::from_u32);
        if let Some(c) = c {
            out.insert(c, v);
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct WeakKey {
    pub c: char,
    pub acc: f64,
    pub n: f64,
    pub score: f64,
}

/// The weakest keys of one alphabet (signs and digits belong to both).
pub fn weak_keys_in(st: &State, script: Script, n: usize) -> Vec<WeakKey> {
    let mut v = weak_keys(st, usize::MAX);
    v.retain(|k| script.fits(k.c));
    v.truncate(n);
    v
}

/// Weak keys: pressed at least 6 times and under 99.5% right. Score = (misses + 0.5) / (presses + 2).
pub fn weak_keys(st: &State, n: usize) -> Vec<WeakKey> {
    let mut v: Vec<WeakKey> = key_totals(st)
        .into_iter()
        .filter(|(c, t)| *c != ' ' && t[0] + t[1] >= 6.0)
        .map(|(c, [hit, miss])| WeakKey { c, acc: hit / (hit + miss), n: hit + miss, score: (miss + 0.5) / (hit + miss + 2.0) })
        .filter(|k| k.acc < 0.995)
        .collect();
    v.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    v.truncate(n);
    v
}

/// Keys the learner knows: everything from the lessons they started, plus every key they practiced.
pub fn known_chars(st: &State, course: &[Lesson]) -> BTreeSet<char> {
    let mut set = allowed_chars(course, learned_index(st, course));
    let script = course_script(course);
    for (c, t) in key_totals(st) {
        if t[0] + t[1] >= 5.0 && script.fits(c) {
            set.insert(c);
            set.extend(c.to_lowercase());
        }
    }
    set
}

pub fn has_key_stats(st: &State) -> bool {
    st.keys_by_dev.values().any(|m| !m.is_empty())
}

pub fn has_word_stats(st: &State) -> bool {
    st.words_by_dev.values().any(|m| !m.is_empty())
}

/// Accuracy of each hand from the per-key counters (None until 20 presses).
pub fn hand_stats(st: &State, layout: &Layout) -> (Option<f64>, Option<f64>) {
    let (mut l, mut r) = ([0.0, 0.0], [0.0, 0.0]);
    for (c, t) in key_totals(st) {
        let Some(k) = layout.key_for(c) else { continue };
        if k.finger == "th" {
            continue;
        }
        let x = if finger(k.finger).hand == "L" { &mut l } else { &mut r };
        x[0] += t[0];
        x[1] += t[1];
    }
    let acc = |x: [f64; 2]| if x[0] + x[1] >= 20.0 { Some(x[0] / (x[0] + x[1])) } else { None };
    (acc(l), acc(r))
}

// ───────────── Dictionary ─────────────

/// A key pattern of a lesson ("fjjfj"), not a word.
pub fn is_pattern(w: &str) -> bool {
    w.chars().count() == 5 && w.chars().collect::<BTreeSet<_>>().len() <= 2
}

/// Lessons of the course before January 2027. It was replaced, and its results are deleted.
const OLD_LESSONS: [&str; 16] = ["home-row", "e-i", "r-u", "t-o", "g-h", "n-m", "c-v", "w-y", "p-b", "q-x-z", "capitals", "punctuation", "numbers", "numrow-left", "numrow-right", "numrow-all"];

/// Delete the results of the old course. Returns whether there were any.
pub fn drop_old_lessons(st: &mut State) -> bool {
    let n = st.lessons.len();
    st.lessons.retain(|id, _| !(OLD_LESSONS.contains(&id.as_str()) || id.starts_with("ua-") && !id.starts_with("ua-st-")));
    st.lessons.len() != n
}

/// How many times something was finished ("c_<lesson>", "m_<mode>"), on all devices.
pub fn done_times(st: &State, key: &str) -> u32 {
    sum_nums(&st.lib_done_by_dev).get(key).copied().unwrap_or(0.0) as u32
}

/// Speed of the last time you did the same exercise.
pub fn last_speed(st: &State, kind: &str, r: &str) -> Option<f64> {
    st.history.iter().rev().find(|x| x.k == kind && x.r == r).map(|x| x.w)
}

/// Real words for drills: the word lists plus the words from the lessons.
pub fn dictionary(course: &[Lesson]) -> Vec<String> {
    let c = content_for(course_script(course));
    let mut set: BTreeSet<String> = c.words.iter().chain(c.common.iter()).cloned().collect();
    for l in course {
        for e in &l.ex {
            for w in e.t.to_lowercase().split(|ch: char| !(is_word_letter(ch) || ch == '\'' && course_script(course) == Script::Ukrainian)) {
                let mut cs = w.chars();
                let first = cs.next();
                let run = first.map(|f| w.chars().all(|x| x == f)).unwrap_or(true);
                if w.chars().count() > 1 && w.chars().any(|x| "aeiouyаеєиіїоуюя".contains(x)) && !run && !is_pattern(w) {
                    set.insert(w.to_string());
                }
            }
        }
    }
    set.into_iter().collect()
}

// ───────────── Drills ─────────────

/// Weak-key drill: for each word, first choose a weak key (weaker keys more often), then a real word
/// for that key built from keys the learner knows. Words do not come back until many others were used.
pub fn weak_drill(st: &State, course: &[Lesson], count: usize, rng: Rng) -> String {
    let content = content_for(course_script(course));
    let weak = weak_keys_in(st, course_script(course), 6);
    let known = known_chars(st, course);
    let words: Vec<String> = dictionary(course).into_iter().filter(|w| w.chars().count() > 1 && w.chars().all(|c| known.contains(&c))).collect();
    let known_letters: Vec<char> = known.iter().copied().filter(|c| is_word_letter(*c)).collect();
    let mut recent: Vec<String> = vec![];
    let fresh = |cands: &[String], recent: &mut Vec<String>, rng: Rng| -> String {
        let keep = cands.len().saturating_sub(1).min(15);
        let mut w = pick(cands, rng).clone();
        let mut t = 0;
        while t < 20 && recent.contains(&w) {
            w = pick(cands, rng).clone();
            t += 1;
        }
        recent.push(w.clone());
        if recent.len() > keep {
            recent.remove(0);
        }
        w
    };
    let group = |c: char, rng: Rng| -> String {
        let n = 3 + (rng() * 2.0) as usize;
        (0..n).map(|i| if i % 2 == 0 || known_letters.is_empty() { c } else { *pick(&known_letters, rng) }).collect()
    };
    let common100: Vec<String> = content.common.iter().take(100).cloned().collect();
    let targets: Vec<&WeakKey> = weak.iter().filter(|k| k.c != ' ').collect();
    if targets.is_empty() {
        let mut allowed: BTreeSet<char> = known_letters.iter().copied().collect();
        allowed.insert(' ');
        let src: Vec<String> = if words.is_empty() { content.common.iter().take(200).cloned().collect() } else { words.clone() };
        return make_drill(&src, &allowed, &[], count, rng);
    }
    let total: f64 = targets.iter().map(|t| t.score).sum();
    let mut out = vec![];
    let mut prev: Option<char> = None;
    for _ in 0..count {
        let mut r = rng() * total;
        let mut t = targets[0];
        for x in &targets {
            r -= x.score;
            if r <= 0.0 {
                t = x;
                break;
            }
        }
        // do not practice the same key three times in a row
        if targets.len() > 1 && prev == Some(t.c) && rng() < 0.5 {
            let others: Vec<&WeakKey> = targets.iter().copied().filter(|x| x.c != t.c).collect();
            t = *pick(&others, rng);
        }
        let c = t.c;
        let w = if is_word_letter(c) {
            let cands: Vec<String> = words.iter().filter(|w| w.contains(c)).cloned().collect();
            if cands.is_empty() { group(c, rng) } else { fresh(&cands, &mut recent, rng) }
        } else if c.is_ascii_uppercase() || (is_cyrillic(c) && c.is_uppercase()) {
            let lc = c.to_lowercase().next().unwrap_or(c);
            let cands: Vec<String> = words.iter().filter(|w| w.starts_with(lc)).cloned().collect();
            let w = if cands.is_empty() { group(lc, rng) } else { fresh(&cands, &mut recent, rng) };
            let mut s = String::new();
            s.push(c);
            s.extend(w.chars().skip(1));
            s
        } else if c.is_ascii_digit() {
            let mut n = c.to_string();
            for _ in 0..(1 + (rng() * 2.0) as usize) {
                if rng() < 0.5 {
                    n.push(c)
                } else {
                    n.push(char::from_digit((rng() * 10.0) as u32 % 10, 10).unwrap())
                }
            }
            n
        } else {
            let src = if words.is_empty() { &common100 } else { &words };
            let mut w = fresh(src, &mut recent, rng);
            w.push(c);
            w
        };
        out.push(w);
        prev = Some(c);
    }
    out.join(" ")
}

/// Words typed with one hand only on this layout: (words, their keys, weak keys to favour).
pub fn hand_words(st: &State, course: &[Lesson], layout: &Layout, hand: &str) -> (Vec<String>, BTreeSet<char>, Vec<char>) {
    let learned = known_chars(st, course);
    let mut set: BTreeSet<char> = [' '].into();
    for c in layout.script().alphabet().chars() {
        if layout.hand_of(c) == Some(hand) {
            set.insert(c);
        }
    }
    let mut all: BTreeSet<String> = dictionary(course).into_iter().collect();
    if layout.script() == Script::Ukrainian && layout.hand_of('\'') == Some(hand) {
        set.insert('\'');
    }
    all.extend(content_for(layout.script()).hand_words.iter().cloned());
    let pool: Vec<String> = all.into_iter().filter(|w| w.chars().count() > 1 && w.chars().all(|c| set.contains(&c))).collect();
    let known: BTreeSet<char> = set.iter().copied().filter(|c| learned.contains(c)).collect();
    let usable: Vec<String> = pool.iter().filter(|w| w.chars().all(|c| known.contains(&c))).cloned().collect();
    let focus: Vec<char> = weak_keys_in(st, layout.script(), 8).iter().flat_map(|k| k.c.to_lowercase()).filter(|c| set.contains(c)).collect();
    (if usable.len() >= 10 { usable } else { pool }, set, focus)
}

/// "Choose keys" drill. "only": every character is a picked key. "focus": real words that contain them.
pub fn pick_drill(st: &State, course: &[Lesson], count: usize, rng: Rng) -> String {
    let script = course_script(course);
    let picked: BTreeSet<char> = st.settings.pick_keys.chars().filter(|c| script.fits(*c)).collect();
    if picked.is_empty() {
        return String::new();
    }
    let letters: Vec<char> = picked.iter().copied().filter(|c| is_word_letter(*c)).collect();
    let other: Vec<char> = picked.iter().copied().filter(|c| !is_word_letter(*c)).collect();
    let mut all: BTreeSet<String> = dictionary(course).into_iter().collect();
    all.extend(content_for(script).hand_words.iter().cloned());
    let words: Vec<String> = all.into_iter().filter(|w| w.chars().count() > 1).collect();
    if st.settings.pick_mode == "focus" {
        let pool: Vec<String> = words.iter().filter(|w| w.chars().any(|c| picked.contains(&c))).cloned().collect();
        let src = if pool.len() >= 5 { &pool } else { &words };
        let t = make_drill(src, &allowed_chars(course, 12), &letters, count, rng);
        if other.is_empty() {
            return t;
        }
        return t
            .split(' ')
            .enumerate()
            .map(|(i, w)| if i % 3 == 2 { format!("{w}{}", other[i % other.len()]) } else { w.to_string() })
            .collect::<Vec<_>>()
            .join(" ");
    }
    let mut allowed = picked.clone();
    allowed.insert(' ');
    let pool: Vec<String> = words.iter().filter(|w| w.chars().all(|c| allowed.contains(&c))).cloned().collect();
    let keys: Vec<char> = picked.iter().copied().collect();
    let mut out = vec![];
    for _ in 0..count {
        if pool.len() >= 6 && rng() < 0.75 {
            out.push(pick(&pool, rng).clone());
        } else {
            let n = 2 + (rng() * 3.0) as usize;
            out.push((0..n).map(|_| *pick(&keys, rng)).collect());
        }
    }
    out.join(" ")
}

// ───────────── Weak words ─────────────

pub struct WordLogInfo {
    pub recent: String,
    pub bad: usize,
    pub days: usize,
}

/// The last 10 results of a word on all devices. `after`: a time you removed the word; then only
/// days with mistakes after that day count.
pub fn word_log(st: &State, f: &str, after: Option<f64>, day: &dyn Fn(f64) -> String) -> WordLogInfo {
    let mut entries: Vec<&WordLog> = st.word_log_by_dev.values().filter_map(|m| m.get(f)).collect();
    entries.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let all: String = entries.iter().map(|e| e.0.as_str()).collect();
    let recent: String = all.chars().rev().take(WORD_LOG).collect::<Vec<_>>().into_iter().rev().collect();
    let from = after.map(|t| day(t)).unwrap_or_default();
    let mut days = BTreeSet::new();
    for e in &entries {
        for d in e.2.split(',').filter(|d| !d.is_empty() && *d > from.as_str()) {
            days.insert(d.to_string());
        }
    }
    WordLogInfo { bad: recent.chars().filter(|c| *c == 'x').count(), recent, days: days.len() }
}

/// A word you removed stays out until it is marked weak again later.
pub fn is_removed(st: &State, f: &str) -> bool {
    match st.weak_removed.get(f) {
        Some(r) => *r >= st.weak_marked.get(f).copied().unwrap_or(0.0),
        None => false,
    }
}

/// Learned after it was (last) marked weak. Adding a learned word again makes it weak again.
pub fn is_learned(st: &State, f: &str) -> bool {
    match st.learned_words.get(f) {
        Some(l) => *l >= st.weak_marked.get(f).copied().unwrap_or(0.0),
        None => false,
    }
}

/// Weak-word rule: 3+ letters; of the last 10 typings at least 5 known and 2+ with a mistake;
/// those mistakes on at least 2 different days. (Slips only on weak keys are not logged.)
pub fn is_weak_by_rule(st: &State, f: &str, day: &dyn Fn(f64) -> String) -> bool {
    if f.chars().filter(|c| *c != '\'').count().saturating_sub(2) < WEAK_MIN_LEN {
        return false;
    }
    let l = word_log(st, f, st.weak_removed.get(f).copied(), day);
    l.recent.len() >= WEAK_MIN_TYPED && l.bad >= WEAK_MIN_BAD && l.days >= WEAK_MIN_DAYS
}

/// Good days: different days in the last 14 days, since the word was (last) marked weak.
pub fn word_streak(st: &State, f: &str, cx: &Ctx) -> usize {
    let since = (cx.day)(st.weak_marked.get(f).copied().unwrap_or(0.0).max(cx.now - (LEARN_WINDOW - 1.0) * DAY_MS));
    st.word_days.get(f).map(|v| v.iter().filter(|d| d.as_str() >= since.as_str()).collect::<BTreeSet<_>>().len()).unwrap_or(0)
}

pub fn word_done_today(st: &State, f: &str, cx: &Ctx) -> bool {
    let today = cx.today();
    st.word_days.get(f).map(|v| v.contains(&today)).unwrap_or(false)
}

#[derive(Debug, Clone)]
pub struct WeakWord {
    pub w: String,
    pub ok: f64,
    pub bad: f64,
    pub score: f64,
    pub streak: usize,
    pub today: bool,
}

/// Weak words this keyboard layout can type, weakest first. They stay weak until learned or removed.
pub fn weak_words(st: &State, cx: &Ctx) -> Vec<WeakWord> {
    let tot = sum_pairs(&st.words_by_dev);
    let mut v: Vec<WeakWord> = st
        .weak_marked
        .keys()
        .filter(|k| !is_learned(st, k) && !is_removed(st, k) && k[2..].chars().all(|c| cx.layout.script().fits(c)))
        .map(|k| {
            let [ok, bad] = tot.get(k).copied().unwrap_or([0.0, 0.0]);
            WeakWord { w: k[2..].to_string(), ok, bad, score: (bad + 0.5) / (ok + bad + 2.0), streak: word_streak(st, k, cx), today: word_done_today(st, k, cx) }
        })
        .collect();
    v.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal).then(b.bad.partial_cmp(&a.bad).unwrap_or(std::cmp::Ordering::Equal)));
    v
}

/// Strong learned words, newest first.
pub fn learned_list(st: &State) -> Vec<String> {
    let mut v: Vec<(&String, f64)> = st.learned_words.iter().filter(|(k, _)| is_learned(st, k)).map(|(k, t)| (k, *t)).collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    v.into_iter().map(|(k, _)| k[2..].to_string()).collect()
}

/// Drill order: words not done today first, then those closest to strong, then the weakest.
pub fn drill_words(st: &State, cx: &Ctx) -> Vec<WeakWord> {
    let mut v = weak_words(st, cx);
    v.sort_by(|a, b| {
        (a.today as u8)
            .cmp(&(b.today as u8))
            .then(b.streak.cmp(&a.streak))
            .then(b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal))
    });
    v
}

/// Every weak word is in the drill. Untimed: each word 7 times, all mixed. Timed: rounds that hold
/// every word once, for as long as the time lasts. A common word after every 3 weak words.
pub fn weak_words_drill(st: &State, cx: &Ctx, count: usize, timed: bool, rng: Rng) -> String {
    let weak = drill_words(st, cx);
    if weak.is_empty() {
        return String::new();
    }
    let mut pool: Vec<String> = vec![];
    if !timed {
        for x in &weak {
            for _ in 0..LEARN_RUN {
                pool.push(x.w.clone());
            }
        }
        shuffle(&mut pool, rng);
        // avoid the same word twice in a row where possible
        for i in 1..pool.len() {
            if pool[i] == pool[i - 1] {
                let j = (i + 1..pool.len()).find(|&k| pool[k] != pool[i] && pool[k - 1] != pool[k] && pool.get(k + 1).map(|n| n != &pool[i - 1]).unwrap_or(true));
                if let Some(j) = j {
                    pool.swap(i, j);
                }
            }
        }
    } else {
        let words: Vec<String> = weak.iter().map(|x| x.w.clone()).collect();
        let mut r = 0;
        while pool.len() < count {
            let mut round = words.clone();
            if r > 0 {
                shuffle(&mut round, rng);
            }
            if round.len() > 1 && pool.last() == Some(&round[0]) {
                round.rotate_left(1);
            }
            pool.extend(round);
            r += 1;
        }
        pool.truncate(count.max(words.len()));
    }
    let known = known_chars(st, cx.course);
    let weak_set: BTreeSet<&str> = weak.iter().map(|x| x.w.as_str()).collect();
    let fill: Vec<&String> = content_for(cx.layout.script()).common.iter().take(200).filter(|w| w.chars().count() > 1 && !weak_set.contains(w.as_str()) && w.chars().all(|c| known.contains(&c))).collect();
    let mut fillers: Vec<String> = if fill.is_empty() { vec![] } else { (0..pool.len() / 3).map(|_| (*pick(&fill, rng)).clone()).collect() };
    let mut out = vec![];
    for (i, w) in pool.into_iter().enumerate() {
        out.push(w);
        if i % 3 == 2 {
            if let Some(f) = fillers.pop() {
                out.push(f);
            }
        }
    }
    out.join(" ")
}

/// How a word is stored: English words without the apostrophe (dont), Ukrainian ones with it (п'ять).
pub fn word_key(w: &str) -> String {
    let w: String = w.chars().map(crate::layout::plain_char).collect();
    if w.chars().any(is_cyrillic) { w } else { w.replace('\'', "") }
}

/// Add words to Your weak words by hand. Only words of the alphabet you type now. Returns (added, skipped).
pub fn add_weak_words(st: &mut State, input: &str, script: Script, now: f64) -> (Vec<String>, Vec<String>) {
    let (mut added, mut skipped, mut seen) = (vec![], vec![], BTreeSet::new());
    for raw in input.to_lowercase().split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        if raw.is_empty() {
            continue;
        }
        let w = word_key(raw);
        let w = w.trim_matches(|c: char| !is_word_letter(c)).to_string();
        if seen.contains(&w) {
            continue;
        }
        if w.is_empty() || !w.chars().all(|c| is_word_letter(c) && script.fits(c) || c == '\'') {
            skipped.push(raw.to_string());
            continue;
        }
        seen.insert(w.clone());
        let f = format!("w_{w}");
        if st.weak_marked.contains_key(&f) && !is_learned(st, &f) && !is_removed(st, &f) {
            continue; // already weak
        }
        st.weak_marked.insert(f, now);
        added.push(w);
    }
    (added, skipped)
}

// ───────────── Recording an exercise ─────────────

/// Per word in one exercise: right, with a mistake, current run, best run, log ('o'/'x').
#[derive(Debug, Clone, Default)]
pub struct WordStat {
    pub ok: u32,
    pub bad: u32,
    pub run: u32,
    pub best_run: u32,
    pub log: String,
}

#[derive(Debug, Clone, Default)]
pub struct SessionStats {
    pub wpm: f64,
    pub acc: f64,
    pub ms: f64,
    pub chars: usize,
    pub hits: BTreeMap<char, u32>,
    pub misses: BTreeMap<char, u32>,
    pub time_up: bool,
    /// None: the words don't count for weak words (hand drills).
    pub words: Option<BTreeMap<String, WordStat>>,
}

/// Save a finished exercise: history, practice time, key and word statistics.
/// Returns words that just became strong.
pub fn record_session(st: &mut State, cx: &Ctx, kind: &str, r: &str, title: &str, s: &SessionStats, id: String) -> Vec<String> {
    let now = cx.now;
    let secs = (s.ms / 1000.0).round().max(1.0);
    st.history.push(Hist { id, t: now, k: kind.into(), r: r.into(), title: title.into(), w: round1(s.wpm), a: round1(s.acc), c: s.chars as f64, d: secs });
    if st.history.len() > HISTORY_CAP {
        let n = st.history.len() - HISTORY_CAP;
        st.history.drain(..n);
    }
    let day = cx.today();
    let d = st.daily_by_dev.entry(cx.dev.to_string()).or_default();
    *d.entry(day.clone()).or_insert(0.0) += secs;
    while d.len() > 400 {
        let first = d.keys().next().unwrap().clone();
        d.remove(&first);
    }
    let kb = st.keys_by_dev.entry(cx.dev.to_string()).or_default();
    for (c, n) in &s.hits {
        kb.entry(key_field(*c)).or_insert([0.0, 0.0])[0] += *n as f64;
    }
    for (c, n) in &s.misses {
        kb.entry(key_field(*c)).or_insert([0.0, 0.0])[1] += *n as f64;
    }
    let mut learned_now = vec![];
    if let Some(words) = &s.words {
        let mut runs: BTreeMap<String, u32> = BTreeMap::new();
        {
            let wb = st.words_by_dev.entry(cx.dev.to_string()).or_default();
            let wl = st.word_log_by_dev.entry(cx.dev.to_string()).or_default();
            for (w, x) in words {
                let f = format!("w_{}", word_key(w));
                if f.len() <= 2 || !f[2..].chars().all(|c| is_word_letter(c) || c == '\'') {
                    continue;
                }
                let e = wb.entry(f.clone()).or_insert([0.0, 0.0]);
                e[0] += x.ok as f64;
                e[1] += x.bad as f64;
                let r = runs.entry(f.clone()).or_insert(0);
                *r = (*r).max(x.best_run);
                if !x.log.is_empty() {
                    let prev = wl.get(&f).cloned().unwrap_or_default();
                    let mut bad_days: Vec<String> = prev.2.split(',').filter(|d| !d.is_empty()).map(String::from).collect();
                    if x.log.contains('x') && !bad_days.contains(&day) {
                        bad_days.push(day.clone());
                        if bad_days.len() > 5 {
                            bad_days.remove(0);
                        }
                    }
                    let all = format!("{}{}", prev.0, x.log);
                    let recent: String = all.chars().rev().take(WORD_LOG).collect::<Vec<_>>().into_iter().rev().collect();
                    wl.insert(f.clone(), WordLog(recent, now, bad_days.join(",")));
                }
            }
            if wl.len() > 800 {
                let mut ks: Vec<(String, f64)> = wl.iter().map(|(k, v)| (k.clone(), v.1)).collect();
                ks.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
                for (k, _) in ks.iter().take(wl.len() - 800) {
                    wl.remove(k);
                }
            }
            if wb.len() > 800 {
                let mut ks: Vec<(String, [f64; 2])> = wb.iter().map(|(k, v)| (k.clone(), *v)).collect();
                ks.sort_by(|a, b| (a.1[1]).partial_cmp(&b.1[1]).unwrap().then((a.1[0] + a.1[1]).partial_cmp(&(b.1[0] + b.1[1])).unwrap()));
                for (k, _) in ks.iter().take(wb.len() - 800) {
                    wb.remove(k);
                }
            }
        }
        for (f, run) in runs {
            let marked = st.weak_marked.contains_key(&f);
            if (!marked || is_removed(st, &f)) && !st.learned_words.contains_key(&f) && is_weak_by_rule(st, &f, cx.day) {
                st.weak_marked.insert(f.clone(), now);
            }
            if run >= LEARN_RUN {
                // a good day for a weak word
                if is_learned(st, &f) || !st.weak_marked.contains_key(&f) || is_removed(st, &f) {
                    continue;
                }
                let list = st.word_days.entry(f.clone()).or_default();
                list.retain(|d| *d != day);
                list.push(day.clone());
                list.sort();
                if list.len() > 10 {
                    let n = list.len() - 10;
                    list.drain(..n);
                }
                if word_streak(st, &f, cx) >= LEARN_DAYS {
                    st.learned_words.insert(f.clone(), now);
                    learned_now.push(f[2..].to_string());
                }
            }
        }
    }
    learned_now
}

/// What you finished today: "kind|ref" keys from today's history (works across devices).
pub fn done_today_set(st: &State, cx: &Ctx) -> BTreeSet<String> {
    let today = cx.today();
    let mut out = BTreeSet::new();
    for x in &st.history {
        if (cx.day)(x.t) != today {
            continue;
        }
        out.insert(format!("{}|{}", x.k, x.r));
        out.insert(x.k.clone());
        // a part of a long text or static lesson counts as done for today
        if x.k == "text" && x.r.contains(":p") {
            out.insert(format!("text|{}:p", x.r.split(":p").next().unwrap_or("")));
        }
        if x.k == "library" {
            out.insert(format!("library|{}:*", x.r.split(':').next().unwrap_or("")));
        }
    }
    out
}

// ───────────── Static lessons and texts ─────────────

pub const MY_GROUP: &str = "My lessons";

/// Built-in static lessons for your keyboard layout plus your own (texts with `lib`).
pub fn all_lessons(st: &State) -> Vec<LibraryLesson> {
    let mut v: Vec<LibraryLesson> = content_for(script_of(&st.settings.layout)).library.clone();
    let mut mine: Vec<&Text> = st.texts.values().filter(|t| t.lib).collect();
    mine.sort_by(|a, b| a.created_at.partial_cmp(&b.created_at).unwrap_or(std::cmp::Ordering::Equal));
    v.extend(mine.into_iter().map(|t| LibraryLesson {
        id: t.id.clone(),
        group: if t.group.is_empty() { MY_GROUP.into() } else { t.group.clone() },
        title: t.title.clone(),
        note: t.note.clone(),
        text: t.body.clone(),
    }));
    v
}

/// A text in the other alphabet is split for the layout that can type it.
pub fn parts_of(text: &str, layout: &Layout) -> Vec<String> {
    chunk_words(&clean_text(text, Some(&layout.for_text(text))), PART_WORDS)
}

pub struct LibInfo {
    pub parts: usize,
    pub done: usize,
    pub stars: u8,
    pub best_w: f64,
    pub next: usize,
    pub times: u32,
}

pub fn lib_info(st: &State, l: &LibraryLesson, layout: &Layout) -> LibInfo {
    let parts = parts_of(&l.text, layout).len();
    let rec = st.lessons.get(&format!("lib-{}", l.id));
    let (mut done, mut min_s, mut best_w) = (0, 3.0f64, 0.0f64);
    for i in 0..parts {
        if let Some(r) = rec.and_then(|r| r.ex.get(&(i as u32))) {
            if r.s >= 1.0 {
                done += 1;
                min_s = min_s.min(r.s);
            }
            best_w = best_w.max(r.w);
        }
    }
    let counted = sum_nums(&st.lib_done_by_dev).get(&format!("l_{}", l.id)).copied().unwrap_or(0.0);
    let last_ref = format!("{}:{}", l.id, parts.saturating_sub(1));
    let from_history = st.history.iter().filter(|x| x.k == "library" && x.r == last_ref && x.a >= 90.0).count() as f64;
    let next = match st.text_prog.get(&format!("lib:{}", l.id)) {
        Some(p) => (p.next as usize).min(parts.saturating_sub(1)),
        None => (0..parts).position(|i| !rec.and_then(|r| r.ex.get(&(i as u32))).map(|r| r.s >= 1.0).unwrap_or(false)).unwrap_or(0),
    };
    LibInfo { parts, done, stars: if done == parts && parts > 0 { min_s as u8 } else { 0 }, best_w, next, times: counted.max(from_history) as u32 }
}

/// Times a text was typed to the end, summed over devices.
pub fn text_times(st: &State, id: &str) -> u32 {
    let counted = sum_nums(&st.lib_done_by_dev).get(&format!("t_{id}")).copied().unwrap_or(0.0);
    counted.max(st.text_prog.get(id).map(|p| p.laps).unwrap_or(0.0)) as u32
}

pub fn set_pos(st: &mut State, id: &str, next: usize, now: f64) {
    let p = st.text_prog.entry(id.to_string()).or_default();
    p.next = next as f64;
    p.at = now;
}

pub fn bump_done(st: &mut State, dev: &str, key: &str, at_least: u32) {
    let d = st.lib_done_by_dev.entry(dev.to_string()).or_default();
    let e = d.entry(key.to_string()).or_insert(0.0);
    *e = e.max(at_least as f64) + 1.0;
}

// ───────────── Metronome ─────────────

/// Average speed (WPM) of the last 10 exercises with at least 85% accuracy.
pub fn recent_wpm(st: &State) -> f64 {
    let h: Vec<&Hist> = st.history.iter().filter(|x| x.w > 0.0 && x.a >= 85.0).collect();
    let h = &h[h.len().saturating_sub(10)..];
    if h.is_empty() {
        return 0.0;
    }
    h.iter().map(|x| x.w).sum::<f64>() / h.len() as f64
}

/// Metronome speed in WPM: 0 = off, -1 = your speed + 10%.
pub fn metro_wpm(st: &State) -> f64 {
    let v = st.settings.metronome;
    if v == -1.0 {
        let r = recent_wpm(st);
        return ((if r > 0.0 { r } else { 18.0 }) * 1.1).round().clamp(12.0, 120.0);
    }
    v.max(0.0)
}
