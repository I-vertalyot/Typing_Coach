//! Saved progress and settings, and how two copies merge (one per device, synced through iCloud).
//! The JSON shape matches the web version, so a backup from the web version can be restored.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Map<V> = BTreeMap<String, V>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub layout: String,
    pub on_error: String,
    pub show_kb: bool,
    pub show_hands: bool,
    pub sound: String,
    pub size: String,
    pub goal: f64,
    pub speed: f64,
    pub pick_keys: String,
    pub pick_mode: String,
    pub text_view: String,
    pub drill_time: f64,
    pub type_font: String,
    pub common_count: f64,
    pub theme: String,
    pub metronome: f64,
    pub show_today: bool,
    /// Look for a newer build when the Mac app opens.
    pub check_updates: bool,
    /// The layout for Latin texts while the Ukrainian one is chosen.
    pub latin_layout: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            layout: String::new(),
            on_error: "stop".into(),
            show_kb: true,
            show_hands: true,
            sound: "errors".into(),
            size: "m".into(),
            goal: 10.0,
            speed: 1.0,
            pick_keys: String::new(),
            pick_mode: "only".into(),
            text_view: "line".into(),
            drill_time: 0.0,
            type_font: "sans".into(),
            common_count: 200.0,
            theme: "auto".into(),
            metronome: 0.0,
            show_today: true,
            check_updates: true,
            latin_layout: String::new(),
        }
    }
}

/// Best result of one exercise: stars, words per minute, accuracy.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ExRec {
    pub s: f64,
    pub w: f64,
    pub a: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LessonRec {
    pub ex: BTreeMap<u32, ExRec>,
}

/// One finished exercise.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Hist {
    pub id: String,
    pub t: f64,
    pub k: String,
    pub r: String,
    pub title: String,
    pub w: f64,
    pub a: f64,
    pub c: f64,
    pub d: f64,
}

/// Where a long text or static lesson continues (`next` part), when that was set, best speed, laps.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TextProg {
    pub next: f64,
    pub at: f64,
    pub best: f64,
    pub laps: f64,
}

/// Last 10 results of a word ('o' right, 'x' mistake), last time, days with a mistake.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct WordLog(pub String, pub f64, pub String);

/// "Reset today": results from `from` (the day's midnight) to `at` are dropped on every device,
/// and the day's minutes count from what each device had at `at` (`base`: device → seconds).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DayReset {
    pub from: f64,
    pub at: f64,
    pub base: Map<f64>,
}

/// A text of your own. `lib` = shown with the static lessons.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Text {
    pub id: String,
    pub title: String,
    pub body: String,
    pub created_at: f64,
    pub updated_at: f64,
    pub src: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lib: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub v: u32,
    pub settings: Settings,
    pub settings_at: f64,
    pub lessons: Map<LessonRec>,
    pub history: Vec<Hist>,
    /// dev → { "k<code point>": [hits, misses] }
    pub keys_by_dev: Map<Map<[f64; 2]>>,
    /// dev → { "YYYY-MM-DD": seconds }
    pub daily_by_dev: Map<Map<f64>>,
    pub text_prog: Map<TextProg>,
    pub dismissed: Map<serde_json::Value>,
    pub reset_at: f64,
    pub keys_reset_at: f64,
    /// dev → { "w_word": [typed without a mistake, typed with a mistake] }
    pub words_by_dev: Map<Map<[f64; 2]>>,
    pub words_reset_at: f64,
    /// "w_word" → days when the word was typed right 7 times in a row
    pub word_days: Map<Vec<String>>,
    pub word_log_by_dev: Map<Map<WordLog>>,
    pub learned_words: Map<f64>,
    pub weak_marked: Map<f64>,
    pub weak_removed: Map<f64>,
    /// dev → { "l_<static lesson>" / "t_<text>": times finished }
    pub lib_done_by_dev: Map<Map<f64>>,
    /// Your texts and static lessons (in the web version they were stored apart).
    pub texts: Map<Text>,
    /// Deleted texts: id → time of deletion.
    pub texts_deleted: Map<f64>,
    /// Days reset with "Reset today": "YYYY-MM-DD" → the reset.
    pub day_resets: Map<DayReset>,
}

impl Default for State {
    fn default() -> Self {
        State {
            v: 2,
            settings: Settings::default(),
            settings_at: 0.0,
            lessons: Map::new(),
            history: vec![],
            keys_by_dev: Map::new(),
            daily_by_dev: Map::new(),
            text_prog: Map::new(),
            dismissed: Map::new(),
            reset_at: 0.0,
            keys_reset_at: 0.0,
            words_by_dev: Map::new(),
            words_reset_at: 0.0,
            word_days: Map::new(),
            word_log_by_dev: Map::new(),
            learned_words: Map::new(),
            weak_marked: Map::new(),
            weak_removed: Map::new(),
            lib_done_by_dev: Map::new(),
            texts: Map::new(),
            texts_deleted: Map::new(),
            day_resets: Map::new(),
        }
    }
}

pub const HISTORY_CAP: usize = 400;

pub struct Merged {
    pub state: State,
    /// The merged copy has something the other copy lacks (so it should be written).
    pub changed_vs_remote: bool,
    /// The merged copy has something this device lacked (so the screen should update).
    pub changed_vs_local: bool,
}

/// Sum per-device counters.
pub fn sum_pairs(by_dev: &Map<Map<[f64; 2]>>) -> Map<[f64; 2]> {
    let mut out: Map<[f64; 2]> = Map::new();
    for m in by_dev.values() {
        for (k, v) in m {
            let e = out.entry(k.clone()).or_insert([0.0, 0.0]);
            e[0] += v[0];
            e[1] += v[1];
        }
    }
    out
}

pub fn sum_nums(by_dev: &Map<Map<f64>>) -> Map<f64> {
    let mut out: Map<f64> = Map::new();
    for m in by_dev.values() {
        for (k, v) in m {
            *out.entry(k.clone()).or_insert(0.0) += v;
        }
    }
    out
}

/// Seconds practised per day on all devices, counting each reset day from its reset.
pub fn daily_totals(st: &State) -> Map<f64> {
    let mut out = sum_nums(&st.daily_by_dev);
    for (day, r) in &st.day_resets {
        let before: f64 = st.daily_by_dev.iter().map(|(dev, m)| m.get(day).copied().unwrap_or(0.0).min(r.base.get(dev).copied().unwrap_or(0.0))).sum();
        if let Some(v) = out.get_mut(day) {
            *v = (*v - before).max(0.0);
        }
    }
    out.retain(|_, v| *v > 0.0);
    out
}

fn in_reset(st_resets: &Map<DayReset>, t: f64) -> bool {
    st_resets.values().any(|r| t >= r.from && t <= r.at)
}

/// "Reset today": drop today's results and start today's minutes from zero, on every device.
/// `from` is when today's training day began (6:00), `now` the time of the reset.
pub fn reset_day(st: &mut State, day: &str, from: f64, now: f64) {
    let base: Map<f64> = st.daily_by_dev.iter().filter_map(|(dev, m)| m.get(day).map(|v| (dev.clone(), *v))).collect();
    st.day_resets.insert(day.to_string(), DayReset { from, at: now, base });
    let resets = st.day_resets.clone();
    st.history.retain(|h| !in_reset(&resets, h.t));
}

fn wipe_progress(x: &mut State, rs: f64) {
    x.lessons.clear();
    x.history.retain(|h| h.t >= rs);
    x.keys_by_dev.clear();
    x.daily_by_dev.clear();
    x.words_by_dev.clear();
    x.word_log_by_dev.clear();
    x.word_days.clear();
    x.learned_words.clear();
    x.weak_marked.clear();
    x.weak_removed.clear();
    x.lib_done_by_dev.clear();
    x.text_prog.clear();
    x.day_resets.clear();
    x.reset_at = rs;
}

fn wipe_words(x: &mut State, ws: f64) {
    x.words_by_dev.clear();
    x.word_log_by_dev.clear();
    x.word_days.clear();
    x.weak_marked.clear();
    x.weak_removed.clear();
    x.words_reset_at = ws;
}

/// Merge two copies of the progress. `my_dev` is this device: its own counters come from `local`.
pub fn merge(local: &State, remote: &State, my_dev: &str) -> Merged {
    let mut l = local.clone();
    let mut r = remote.clone();
    let mut s = State::default();
    let mut vs_remote = false;
    let mut vs_local = false;

    // A reset on any device wins over older progress everywhere.
    let rs = l.reset_at.max(r.reset_at);
    if l.reset_at < rs {
        wipe_progress(&mut l, rs);
        vs_local = true;
    }
    if r.reset_at < rs {
        wipe_progress(&mut r, rs);
        vs_remote = true;
    }
    s.reset_at = rs;
    let ks = l.keys_reset_at.max(r.keys_reset_at);
    if l.keys_reset_at < ks {
        l.keys_by_dev.clear();
        l.keys_reset_at = ks;
        vs_local = true;
    }
    if r.keys_reset_at < ks {
        r.keys_by_dev.clear();
        r.keys_reset_at = ks;
        vs_remote = true;
    }
    s.keys_reset_at = ks;
    let ws = l.words_reset_at.max(r.words_reset_at);
    if l.words_reset_at < ws {
        wipe_words(&mut l, ws);
        vs_local = true;
    }
    if r.words_reset_at < ws {
        wipe_words(&mut r, ws);
        vs_remote = true;
    }
    s.words_reset_at = ws;

    // settings: newest wins
    if l.settings_at >= r.settings_at {
        s.settings = l.settings.clone();
        s.settings_at = l.settings_at;
        if l.settings_at > r.settings_at {
            vs_remote = true;
        }
    } else {
        s.settings = r.settings.clone();
        s.settings_at = r.settings_at;
        vs_local = true;
    }

    // lessons: best of each exercise
    let ids: BTreeSet<&String> = l.lessons.keys().chain(r.lessons.keys()).collect();
    for id in ids {
        let empty = LessonRec::default();
        let le = l.lessons.get(id).unwrap_or(&empty);
        let re = r.lessons.get(id).unwrap_or(&empty);
        let mut ex = BTreeMap::new();
        let idx: BTreeSet<&u32> = le.ex.keys().chain(re.ex.keys()).collect();
        for i in idx {
            match (le.ex.get(i), re.ex.get(i)) {
                (Some(a), None) => {
                    ex.insert(*i, *a);
                    vs_remote = true;
                }
                (None, Some(b)) => {
                    ex.insert(*i, *b);
                    vs_local = true;
                }
                (Some(a), Some(b)) => {
                    let m = ExRec { s: a.s.max(b.s), w: a.w.max(b.w), a: a.a.max(b.a) };
                    if m != *b {
                        vs_remote = true;
                    }
                    if m != *a {
                        vs_local = true;
                    }
                    ex.insert(*i, m);
                }
                (None, None) => {}
            }
        }
        s.lessons.insert(id.clone(), LessonRec { ex });
    }

    // history: union by id
    let mut seen: BTreeMap<String, Hist> = BTreeMap::new();
    for h in &r.history {
        if !h.id.is_empty() {
            seen.insert(h.id.clone(), h.clone());
        }
    }
    let remote_ids: BTreeSet<String> = seen.keys().cloned().collect();
    let local_ids: BTreeSet<String> = l.history.iter().map(|h| h.id.clone()).collect();
    for h in &l.history {
        if h.id.is_empty() {
            continue;
        }
        if !remote_ids.contains(&h.id) {
            vs_remote = true;
        }
        seen.insert(h.id.clone(), h.clone());
    }
    if remote_ids.iter().any(|id| !local_ids.contains(id)) {
        vs_local = true;
    }
    // "Reset today": the newest reset of each day wins, and results it covers are dropped
    let days: BTreeSet<&String> = l.day_resets.keys().chain(r.day_resets.keys()).collect();
    for day in days {
        let pick = match (l.day_resets.get(day), r.day_resets.get(day)) {
            (Some(a), Some(b)) => if a.at >= b.at { a } else { b },
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => continue,
        };
        if pick.at >= s.reset_at {
            s.day_resets.insert(day.clone(), pick.clone());
        }
    }
    if s.day_resets != l.day_resets {
        vs_local = true;
    }
    if s.day_resets != r.day_resets {
        vs_remote = true;
    }
    let before = seen.len();
    seen.retain(|_, h| !in_reset(&s.day_resets, h.t));
    if seen.len() != before {
        if l.history.iter().any(|h| in_reset(&s.day_resets, h.t)) {
            vs_local = true;
        }
        if r.history.iter().any(|h| in_reset(&s.day_resets, h.t)) {
            vs_remote = true;
        }
    }
    let mut hist: Vec<Hist> = seen.into_values().collect();
    hist.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    if hist.len() > HISTORY_CAP {
        hist.drain(..hist.len() - HISTORY_CAP);
    }
    s.history = hist;

    // per-device counters: my device from local, other devices from remote (local if remote lacks it)
    fn per_dev<V: Clone + PartialEq>(lm: &Map<V>, rm: &Map<V>, my: &str, vr: &mut bool, vl: &mut bool) -> Map<V> {
        let mut out = Map::new();
        let devs: BTreeSet<&String> = lm.keys().chain(rm.keys()).collect();
        for dev in devs {
            let (lv, rv) = (lm.get(dev), rm.get(dev));
            let pick = if dev == my { lv.or(rv) } else { rv.or(lv) }.unwrap().clone();
            if Some(&pick) != rv {
                *vr = true;
            }
            if Some(&pick) != lv {
                *vl = true;
            }
            out.insert(dev.clone(), pick);
        }
        out
    }
    s.keys_by_dev = per_dev(&l.keys_by_dev, &r.keys_by_dev, my_dev, &mut vs_remote, &mut vs_local);
    s.daily_by_dev = per_dev(&l.daily_by_dev, &r.daily_by_dev, my_dev, &mut vs_remote, &mut vs_local);
    s.words_by_dev = per_dev(&l.words_by_dev, &r.words_by_dev, my_dev, &mut vs_remote, &mut vs_local);
    s.word_log_by_dev = per_dev(&l.word_log_by_dev, &r.word_log_by_dev, my_dev, &mut vs_remote, &mut vs_local);
    s.lib_done_by_dev = per_dev(&l.lib_done_by_dev, &r.lib_done_by_dev, my_dev, &mut vs_remote, &mut vs_local);

    // text progress: the newest position wins; best speed and laps: the highest
    let tids: BTreeSet<&String> = l.text_prog.keys().chain(r.text_prog.keys()).collect();
    for id in tids {
        match (l.text_prog.get(id), r.text_prog.get(id)) {
            (Some(a), None) => {
                s.text_prog.insert(id.clone(), *a);
                vs_remote = true;
            }
            (None, Some(b)) => {
                s.text_prog.insert(id.clone(), *b);
                vs_local = true;
            }
            (Some(a), Some(b)) => {
                let newer = if a.at >= b.at { a } else { b };
                let m = TextProg {
                    next: if a.at > 0.0 || b.at > 0.0 { newer.next } else { a.next.max(b.next) },
                    at: a.at.max(b.at),
                    best: a.best.max(b.best),
                    laps: a.laps.max(b.laps),
                };
                if m != *b {
                    vs_remote = true;
                }
                if m != *a {
                    vs_local = true;
                }
                s.text_prog.insert(id.clone(), m);
            }
            (None, None) => {}
        }
    }

    // word days: union per word (last 10 days)
    let wkeys: BTreeSet<&String> = l.word_days.keys().chain(r.word_days.keys()).collect();
    for k in wkeys {
        let a = l.word_days.get(k).cloned().unwrap_or_default();
        let b = r.word_days.get(k).cloned().unwrap_or_default();
        let mut u: Vec<String> = a.iter().chain(b.iter()).cloned().collect::<BTreeSet<_>>().into_iter().collect();
        if u.len() > 10 {
            u.drain(..u.len() - 10);
        }
        let mut sa = a.clone();
        sa.sort();
        let mut sb = b.clone();
        sb.sort();
        if u != sa {
            vs_local = true;
        }
        if u != sb {
            vs_remote = true;
        }
        s.word_days.insert(k.clone(), u);
    }
    // times: the latest wins (weak marked, removed, learned)
    fn max_map(lm: &Map<f64>, rm: &Map<f64>, vr: &mut bool, vl: &mut bool) -> Map<f64> {
        let mut out = rm.clone();
        for (k, v) in lm {
            let e = out.entry(k.clone()).or_insert(0.0);
            if *e < *v {
                *e = *v;
                *vr = true;
            }
        }
        for (k, v) in &out {
            if lm.get(k).copied().unwrap_or(0.0) < *v {
                *vl = true;
            }
        }
        out
    }
    s.weak_marked = max_map(&l.weak_marked, &r.weak_marked, &mut vs_remote, &mut vs_local);
    s.weak_removed = max_map(&l.weak_removed, &r.weak_removed, &mut vs_remote, &mut vs_local);
    s.learned_words = max_map(&l.learned_words, &r.learned_words, &mut vs_remote, &mut vs_local);
    s.texts_deleted = max_map(&l.texts_deleted, &r.texts_deleted, &mut vs_remote, &mut vs_local);

    // texts: the newest edit wins; a deletion newer than the last edit removes the text everywhere
    let tids: BTreeSet<&String> = l.texts.keys().chain(r.texts.keys()).collect();
    for id in tids {
        let pick = match (l.texts.get(id), r.texts.get(id)) {
            (Some(a), Some(b)) => {
                if a.updated_at >= b.updated_at {
                    a
                } else {
                    b
                }
            }
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => continue,
        };
        if s.texts_deleted.get(id).copied().unwrap_or(-1.0) >= pick.updated_at {
            continue;
        }
        s.texts.insert(id.clone(), pick.clone());
    }
    if s.texts != l.texts {
        vs_local = true;
    }
    if s.texts != r.texts {
        vs_remote = true;
    }

    s.dismissed = r.dismissed.clone();
    for (k, v) in &l.dismissed {
        s.dismissed.insert(k.clone(), v.clone());
    }
    Merged { state: s, changed_vs_remote: vs_remote, changed_vs_local: vs_local }
}

/// Current streak of days with at least 30 seconds of practice (today or yesterday must count).
/// `day(ms)` gives the local day key of a time.
pub fn streak(daily: &Map<f64>, now: f64, day: &dyn Fn(f64) -> String) -> u32 {
    let has = |t: f64| daily.get(&day(t)).copied().unwrap_or(0.0) >= 30.0;
    let mut t = now;
    if !has(t) {
        t -= 86_400_000.0;
    }
    let mut n = 0;
    while has(t) && n < 3650 {
        n += 1;
        t -= 86_400_000.0;
    }
    n
}

/// A backup from the web version: `{ app: "type-and-talk", state, texts }`.
pub fn parse_backup(json: &str) -> Option<State> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    if v.get("app")?.as_str()? != "type-and-talk" {
        return None;
    }
    let mut st: State = serde_json::from_value(v.get("state")?.clone()).ok()?;
    if let Some(texts) = v.get("texts").and_then(|t| t.as_object()) {
        for (id, t) in texts {
            if let Ok(mut t) = serde_json::from_value::<Text>(t.clone()) {
                t.id = id.clone();
                st.texts.entry(id.clone()).or_insert(t);
            }
        }
    }
    Some(st)
}

pub fn backup_json(st: &State) -> String {
    serde_json::json!({ "app": "type-and-talk", "v": 2, "state": st, "texts": st.texts }).to_string()
}
