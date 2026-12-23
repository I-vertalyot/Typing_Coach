//! Physical keyboard, finger zones and layout presets.

use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

#[derive(Debug, Clone, Deserialize)]
pub struct Finger {
    pub name: String,
    pub zone: String,
    pub hand: String,
}

/// One physical key. `sp` = special key label (no character).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysKey {
    pub c: String,
    pub f: String,
    #[serde(default)]
    pub w: Option<f64>,
    #[serde(default)]
    pub sp: Option<String>,
    #[serde(default)]
    pub iso: bool,
    #[serde(default)]
    pub ansi: bool,
    #[serde(default)]
    pub bump: bool,
    #[serde(default)]
    pub r#mod: bool,
    #[serde(default)]
    pub enter_top: bool,
    #[serde(default)]
    pub enter_bottom: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Preset {
    pub name: String,
    pub iso: bool,
    /// code → [unshifted, shifted]. A value like "~´" is a dead key: shown, never typed.
    pub map: BTreeMap<String, [String; 2]>,
}

#[derive(Debug, Deserialize)]
pub struct LayoutData {
    pub fingers: BTreeMap<String, Finger>,
    pub phys: Vec<Vec<PhysKey>>,
    pub order: Vec<String>,
    pub presets: BTreeMap<String, Preset>,
}

/// The Ukrainian layout has its own file: `export-content.js` rewrites `layouts.json`.
#[derive(Deserialize)]
struct ExtraLayout {
    id: String,
    #[serde(flatten)]
    preset: Preset,
}

static DATA: OnceLock<LayoutData> = OnceLock::new();

pub fn data() -> &'static LayoutData {
    DATA.get_or_init(|| {
        let mut d: LayoutData = serde_json::from_str(include_str!("../data/layouts.json")).expect("layouts.json");
        let ua: ExtraLayout = serde_json::from_str(include_str!("../data/layout-ua.json")).expect("layout-ua.json");
        d.order.push(ua.id.clone());
        d.presets.insert(ua.id, ua.preset);
        d
    })
}

pub fn finger(id: &str) -> &'static Finger {
    let d = data();
    d.fingers.get(id).unwrap_or_else(|| &d.fingers["th"])
}

/// Which finger presses a physical key.
pub fn finger_by_code(code: &str) -> &'static str {
    for row in &data().phys {
        for k in row {
            if k.c == code {
                return &k.f;
            }
        }
    }
    "th"
}

pub fn is_dead(s: &str) -> bool {
    s.starts_with('~') && s.chars().count() > 1
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyRef {
    pub code: &'static str,
    pub shift: bool,
}

/// The alphabet a layout types. Lessons, word lists and drills follow it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Latin,
    Ukrainian,
}

pub fn is_cyrillic(c: char) -> bool {
    ('\u{0400}'..='\u{052f}').contains(&c)
}

/// A letter that words are made of (lowercase): a–z or а–я with ґ, є, і, ї.
pub fn is_word_letter(c: char) -> bool {
    c.is_ascii_lowercase() || (is_cyrillic(c) && c.is_lowercase())
}

/// The Mac types the Ukrainian apostrophe as ʼ (U+02BC); texts often have ’. All count as '.
pub fn plain_char(c: char) -> char {
    match c {
        '\u{02bc}' | '’' => '\'',
        c => c,
    }
}

impl Script {
    pub fn alphabet(self) -> &'static str {
        match self {
            Script::Latin => "abcdefghijklmnopqrstuvwxyz",
            Script::Ukrainian => "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя",
        }
    }

    /// A letter of another alphabet cannot be typed here; signs and digits fit everywhere.
    pub fn fits(self, c: char) -> bool {
        !c.is_alphabetic() || is_cyrillic(c) == (self == Script::Ukrainian)
    }

    /// The alphabet most letters of a text belong to (None: no letters).
    pub fn of_text(text: &str) -> Option<Script> {
        let (mut cyr, mut lat) = (0, 0);
        for c in text.chars().filter(|c| c.is_alphabetic()) {
            if is_cyrillic(c) {
                cyr += 1
            } else {
                lat += 1
            }
        }
        match (cyr, lat) {
            (0, 0) => None,
            _ if cyr > lat => Some(Script::Ukrainian),
            _ => Some(Script::Latin),
        }
    }
}

pub fn script_of(id: &str) -> Script {
    if id == "ua" { Script::Ukrainian } else { Script::Latin }
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub id: String,
    /// The Latin layout to use for a Latin text while this one is Ukrainian.
    pub latin: String,
    pub name: String,
    pub iso: bool,
    pub map: &'static BTreeMap<String, [String; 2]>,
    pub char_to_key: HashMap<char, KeyRef>,
}

impl Layout {
    pub fn build(id: &str) -> Layout {
        let d = data();
        let (id, p) = match d.presets.get(id) {
            Some(p) => (id.to_string(), p),
            None => ("us".to_string(), &d.presets["us"]),
        };
        let mut char_to_key = HashMap::new();
        // Unshifted first so they win over shifted duplicates.
        for shift in [false, true] {
            for (code, pair) in p.map.iter() {
                let s = &pair[if shift { 1 } else { 0 }];
                if s.is_empty() || is_dead(s) {
                    continue;
                }
                let mut cs = s.chars();
                if let (Some(ch), None) = (cs.next(), cs.next()) {
                    char_to_key.entry(ch).or_insert(KeyRef { code: code.as_str(), shift });
                }
            }
        }
        char_to_key.insert(' ', KeyRef { code: "Space", shift: false });
        let latin = if script_of(&id) == Script::Latin { id.clone() } else { "us".to_string() };
        Layout { id, latin, name: p.name.clone(), iso: p.iso, map: &p.map, char_to_key }
    }

    pub fn script(&self) -> Script {
        script_of(&self.id)
    }

    /// The layout a text needs: this one, or the one for the other alphabet.
    pub fn for_text(&self, text: &str) -> Layout {
        match Script::of_text(text) {
            Some(s) if s != self.script() => match s {
                Script::Ukrainian => Layout { latin: self.id.clone(), ..Layout::build("ua") },
                Script::Latin => Layout::build(&self.latin),
            },
            _ => self.clone(),
        }
    }

    pub fn has(&self, c: char) -> bool {
        self.char_to_key.contains_key(&c)
    }

    /// What the learner has to do for one character.
    pub fn key_for(&self, c: char) -> Option<Target> {
        let k = self.char_to_key.get(&c)?;
        let f = finger_by_code(k.code);
        let shift_code = if k.shift {
            Some(if finger(f).hand == "L" { "ShiftRight" } else { "ShiftLeft" })
        } else {
            None
        };
        Some(Target {
            code: k.code,
            shift: k.shift,
            shift_code,
            finger: f,
            shift_finger: shift_code.map(|s| if s == "ShiftLeft" { "lp" } else { "rp" }),
        })
    }

    /// Hand ("L"/"R") that types a lowercase letter, if any.
    pub fn hand_of(&self, c: char) -> Option<&'static str> {
        self.key_for(c).map(|t| finger(t.finger).hand.as_str()).filter(|h| !h.is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub code: &'static str,
    pub shift: bool,
    pub shift_code: Option<&'static str>,
    pub finger: &'static str,
    pub shift_finger: Option<&'static str>,
}

/// Which presets agree with what the learner's keyboard really produced.
/// `obs`: "KeyY|0" → "z".
pub fn match_presets(obs: &BTreeMap<String, String>) -> BTreeMap<String, (u32, u32)> {
    let d = data();
    let mut res = BTreeMap::new();
    for id in &d.order {
        let map = &d.presets[id].map;
        let (mut ok, mut bad) = (0, 0);
        for (k, v) in obs {
            let mut it = k.split('|');
            let (code, sh) = (it.next().unwrap_or(""), it.next().unwrap_or("0"));
            let Some(entry) = map.get(code) else { continue };
            let want = &entry[if sh == "1" { 1 } else { 0 }];
            if want.is_empty() || is_dead(want) {
                continue;
            }
            if want == v {
                ok += 1;
            } else {
                bad += 1;
            }
        }
        res.insert(id.clone(), (ok, bad));
    }
    res
}

pub fn preset_name(id: &str) -> String {
    data().presets.get(id).map(|p| p.name.clone()).unwrap_or_default()
}
