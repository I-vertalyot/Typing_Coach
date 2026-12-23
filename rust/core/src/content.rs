//! Lesson content: the course, word lists and the fixed (static) lessons.
//! The data lives in `data/content.json` (exported from the original app by `export-content.js`).

use crate::layout::Script;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Deserialize)]
pub struct Tip {
    pub h: String,
    #[serde(default)]
    pub p: String,
    #[serde(default)]
    pub list: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Exercise {
    pub t: String,
    #[serde(default)]
    pub n: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lesson {
    pub id: String,
    pub part: u8,
    /// Number-row lessons: digit positions `[from, to]` (1–10 = keys 1…0). Their keys and texts
    /// depend on the keyboard layout and are filled by [`crate::course::resolve_course`].
    #[serde(default)]
    pub num_row: Option<[u8; 2]>,
    pub title: String,
    #[serde(default)]
    pub new_chars: String,
    #[serde(default)]
    pub show: Vec<String>,
    pub wpm: f64,
    #[serde(default)]
    pub intro: String,
    pub en: Tip,
    #[serde(default)]
    pub ex: Vec<Exercise>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryLesson {
    pub id: String,
    pub group: String,
    pub title: String,
    #[serde(default)]
    pub note: String,
    pub text: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    pub course: Vec<Lesson>,
    pub symbol_sentences: BTreeMap<String, Vec<String>>,
    pub hand_words: Vec<String>,
    pub common: Vec<String>,
    pub words: Vec<String>,
    pub library: Vec<LibraryLesson>,
}

static CONTENT: OnceLock<Content> = OnceLock::new();

static CONTENT_UA: OnceLock<Content> = OnceLock::new();

/// The Ukrainian course, words and static lessons.
pub fn content_ua() -> &'static Content {
    CONTENT_UA.get_or_init(|| serde_json::from_str(include_str!("../data/content-ua.json")).expect("content-ua.json"))
}

pub fn content_for(script: Script) -> &'static Content {
    match script {
        Script::Latin => content(),
        Script::Ukrainian => content_ua(),
    }
}

/// Which alphabet a course teaches.
pub fn course_script(course: &[Lesson]) -> Script {
    if course.first().is_some_and(|l| l.id.starts_with("ua-")) { Script::Ukrainian } else { Script::Latin }
}

/// The built-in English content (parsed once).
pub fn content() -> &'static Content {
    CONTENT.get_or_init(|| serde_json::from_str(include_str!("../data/content.json")).expect("content.json"))
}
