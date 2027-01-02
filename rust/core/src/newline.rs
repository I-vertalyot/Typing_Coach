//! "New words": a new line for a lesson, made by the same rules as the standard one. First the
//! patterns of the new keys, then words. It uses only characters the lesson may use.

use crate::content::{content_for, course_script, Lesson};
use crate::course::{allowed_chars, num_row_layer};
use crate::drills::{pick, shuffle, Rng};
use crate::layout::{is_word_letter, Layout, Script};
use crate::modes::LINE;
use crate::progress::is_pattern;
use std::collections::{BTreeMap, BTreeSet};

/// Names, and a piece of "don't", that the word lists have in small letters.
const NAMES: &[&str] = &["ada", "anna", "ben", "don", "mary", "nina", "rosa", "tom", "friday", "july", "june", "андрій", "іван", "павло", "тарас", "федір", "юрко", "єва", "дніпро", "дніпрі"];

/// All the words for this alphabet: whole ones, in small letters, without names.
fn words(course: &[Lesson]) -> Vec<String> {
    let c = content_for(course_script(course));
    let latin = course_script(course) == Script::Latin;
    let from_lessons = course.iter().flat_map(|l| &l.ex).flat_map(|e| e.t.split(' ')).map(|w| w.trim_matches(|c: char| !c.is_alphabetic()).to_string());
    c.words.iter().chain(c.common.iter()).cloned().chain(from_lessons)
        .filter(|w| w.chars().all(|c| is_word_letter(c) && c.is_lowercase() || c == '\'' && !latin))
        .filter(|w| w.chars().any(|c| "aeiouyаеєиіїоуюя".contains(c)) && !is_pattern(w) && !NAMES.contains(&w.as_str()))
        .collect()
}

fn len(v: &[String]) -> usize {
    v.iter().map(|w| w.chars().count() + 1).sum()
}

/// Three groups of five from two keys, each key at least twice.
fn groups(a: char, b: char, rng: Rng) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    while out.len() < 3 {
        let twice = rng() < 0.5;
        let mut g = if twice { [a, a, a, b, b] } else { [a, a, b, b, b] };
        shuffle(&mut g, rng);
        let s: String = g.iter().collect();
        let run = [a, b].iter().any(|c| s.contains(&c.to_string().repeat(3)));
        if !run && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// Words in random order; a word comes again only when there are too few of them. Each comes for the letter that had the fewest words so far.
fn words_for(cands: &[String], letters: &[char], room: usize, rng: Rng) -> Vec<String> {
    let mut left: Vec<&String> = cands.iter().collect();
    shuffle(&mut left, rng);
    let mut used: BTreeMap<char, usize> = letters.iter().map(|c| (*c, 0)).collect();
    let mut out: Vec<String> = vec![];
    while len(&out) < room && !cands.is_empty() {
        if left.is_empty() {
            left = cands.iter().collect();
            shuffle(&mut left, rng);
        }
        let mut order: Vec<char> = letters.to_vec();
        order.sort_by_key(|c| used[c]);
        let at = order.iter().find_map(|c| left.iter().position(|w| w.contains(*c))).unwrap_or(0);
        let w = left.swap_remove(at);
        for c in w.chars() {
            if let Some(n) = used.get_mut(&c) {
                *n += 1;
            }
        }
        out.push(w.clone());
    }
    out
}

fn upper_first(w: &str) -> String {
    let mut c = w.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Sentences until the line is full.
fn add_phrases(line: &mut Vec<String>, mut list: Vec<&String>, rng: Rng) {
    shuffle(&mut list, rng);
    for p in list {
        if len(line) + p.chars().count() <= LINE + 10 {
            line.push(p.clone());
        }
    }
}

pub fn new_line(layout: &Layout, course: &[Lesson], idx: usize, rng: Rng) -> String {
    let l = &course[idx];
    let c = content_for(course_script(course));
    let standard = l.ex.first().map(|e| e.t.as_str()).unwrap_or("");
    let allowed = allowed_chars(course, idx as isize);
    let fits = |t: &str| t.chars().all(|c| allowed.contains(&c));
    let has = |t: &str, set: &str| t.chars().any(|c| set.contains(c));
    let phrases: Vec<&String> = c.phrases.iter().filter(|p| fits(p)).collect();
    let all: BTreeSet<String> = words(course).into_iter().chain(c.extra_words.iter().cloned()).filter(|w| w.chars().count() > 1 && fits(w)).collect();
    let all: Vec<String> = all.into_iter().collect();
    // the pairs of keys, taken from the patterns of the standard line
    let mut pairs: Vec<Vec<char>> = vec![];
    for w in standard.split(' ').filter(|w| is_pattern(w)) {
        let p: Vec<char> = w.chars().collect::<BTreeSet<_>>().into_iter().collect();
        if p.len() == 2 && !pairs.contains(&p) {
            pairs.push(p);
        }
    }
    let mut line: Vec<String> = pairs.iter().flat_map(|p| groups(p[0], p[1], rng)).collect();
    let id = l.id.trim_start_matches("ua-");
    if let Some([a, b]) = l.num_row {
        // symbols: each alone and with its number, then in sentences
        let mut keys: Vec<_> = num_row_layer(layout).into_iter().filter(|k| k.pos >= a && k.pos <= b).collect();
        shuffle(&mut keys, rng);
        for k in &keys {
            line.push(k.sym.to_string());
            line.push(k.sym.to_string().repeat(2));
            line.push(if k.shift { format!("{}{}", k.digit, k.sym) } else { format!("{}{}", k.sym, k.digit) });
        }
        let mut syms: Vec<char> = keys.iter().map(|k| k.sym).collect();
        shuffle(&mut syms, rng);
        line.push(syms.iter().collect());
        let mut sentences: Vec<&String> = syms.iter().filter_map(|s| c.symbol_sentences.get(&s.to_string())).flatten().filter(|t| fits(t)).collect::<BTreeSet<_>>().into_iter().collect();
        shuffle(&mut sentences, rng);
        for s in sentences {
            if len(&line) + s.chars().count() <= LINE + 30 {
                line.push(s.clone());
            }
        }
        return line.join(" ");
    }
    match id {
        "st-short" | "st-long" => {
            let (lo, hi) = if id == "st-short" { (2, 4) } else { (8, 99) };
            let w: Vec<String> = all.into_iter().filter(|w| (lo..=hi).contains(&w.chars().count())).collect();
            line = words_for(&w, &[], LINE - 4, rng);
        }
        "st-capitals" => {
            // names of things with a capital, as many different letters as possible
            let mut first: BTreeSet<char> = BTreeSet::new();
            let mut w: Vec<&String> = all.iter().filter(|w| (3..=8).contains(&w.chars().count())).collect();
            shuffle(&mut w, rng);
            for w in w {
                let f = w.chars().next().unwrap_or(' ');
                if len(&line) < LINE * 6 / 10 && f != 'ь' && f != '\'' && first.insert(f) {
                    line.push(format!("{}{}", upper_first(w), if line.len() % 4 == 3 { "." } else { "," }));
                }
            }
            if let Some(x) = line.last_mut() {
                x.pop();
                x.push('.');
            }
            add_phrases(&mut line, phrases, rng);
        }
        "st-marks" => {
            let w: Vec<String> = all.into_iter().filter(|w| (3..=7).contains(&w.chars().count())).collect();
            for (i, w) in words_for(&w, &[], LINE, rng).iter().take(8).enumerate() {
                line.push(match i % 4 {
                    0 => format!("\"{w}\""),
                    1 => format!("{w}:"),
                    2 => format!("\"{}!\"", upper_first(w)),
                    _ => format!("\"{}?\"", upper_first(w)),
                });
            }
            // every new sign at least once
            for c in l.new_chars.chars() {
                let some: Vec<&String> = phrases.iter().copied().filter(|p| p.contains(c)).collect();
                if line.iter().any(|x| x.contains(c)) {
                    continue;
                }
                let words: Vec<&str> = standard.split(' ').filter(|w| w.contains(c)).collect();
                if !some.is_empty() {
                    line.push((*pick(&some, rng)).clone());
                } else if !words.is_empty() {
                    line.push(pick(&words, rng).to_string());
                }
            }
            let marked = phrases.into_iter().filter(|p| !line.contains(p) && (has(p, "?!\":-") || layout.script() == Script::Latin && has(p, "'"))).collect();
            add_phrases(&mut line, marked, rng);
        }
        "st-numbers" => {
            let mut num = |lo: u32, hi: u32| lo + (rng() * (hi - lo + 1) as f64) as u32;
            let mut t: Vec<String> = vec![];
            while len(&line) + len(&t) < LINE - 75 {
                t.push(match num(0, 5) {
                    0 => format!("{}:{:02}", num(0, 23), num(0, 59)),
                    1 => format!("{}.{:02}.{}", num(1, 28), num(1, 12), num(1950, 2035)),
                    2 => num(1000, 9999).to_string(),
                    3 => format!("{}-{}", num(10, 99), num(100, 999)),
                    4 => num(10, 99).to_string(),
                    _ => num(100, 999).to_string(),
                });
            }
            line.extend(t);
            let w: Vec<String> = all.into_iter().filter(|w| (3..=6).contains(&w.chars().count())).collect();
            for w in words_for(&w, &[], 60, rng) {
                line.push((2 + (rng() * 98.0) as u32).to_string());
                line.push(w);
                if len(&line) > LINE - 10 {
                    break;
                }
            }
        }
        "st-exam" => {
            // numbers and quotes first, so that they are always there
            for set in ["0123456789", "\""] {
                let some: Vec<&String> = phrases.iter().copied().filter(|p| has(p, set) && !line.contains(p)).collect();
                if !some.is_empty() {
                    line.push((*pick(&some, rng)).clone());
                }
            }
            let rest = phrases.into_iter().filter(|p| !line.contains(p)).collect();
            add_phrases(&mut line, rest, rng);
            shuffle(&mut line, rng);
        }
        _ => {
            // lessons with new letters
            let new: Vec<char> = l.new_chars.chars().filter(|c| is_word_letter(*c) || *c == '\'').collect();
            let marks: Vec<char> = l.new_chars.chars().filter(|c| ",.?!/".contains(*c)).collect();
            let w: Vec<String> = all.into_iter().filter(|w| (2..=9).contains(&w.chars().count()) && w.chars().any(|c| new.contains(&c))).collect();
            let room = LINE.saturating_sub(len(&line) + 4);
            let got = words_for(&w, &new, room * if marks.is_empty() { 10 } else { 9 } / 10, rng);
            let mut i = 0;
            while i < got.len() {
                if marks.contains(&'/') && i % 5 == 4 && i + 1 < got.len() {
                    line.push(format!("{}/{}", got[i], got[i + 1]));
                    i += 2;
                    continue;
                }
                let m: Vec<char> = marks.iter().copied().filter(|m| *m != '/').collect();
                line.push(if !m.is_empty() && i % 3 != 2 { format!("{}{}", got[i], m[i % m.len()]) } else { got[i].clone() });
                i += 1;
            }
        }
    }
    line.join(" ")
}
