//! Text preparation and scoring.

use crate::layout::Layout;
use unicode_normalization::UnicodeNormalization;

/// Make any pasted text typeable on the chosen layout: typographic quotes and dashes become
/// keyboard characters, white space collapses, and accents are dropped where the layout lacks them.
pub fn clean_text(text: &str, layout: Option<&Layout>) -> String {
    let mut s = String::with_capacity(text.len());
    for ch in text.nfc() {
        match ch {
            '‘' | '’' | '‚' | '‛' | '′' | '´' | '\u{02bc}' => s.push('\''),
            '“' | '”' | '„' | '‟' | '″' | '«' | '»' => s.push('"'),
            '\u{2010}'..='\u{2015}' | '−' => s.push('-'),
            '…' => s.push_str("..."),
            '\u{00a0}' | '\u{2000}'..='\u{200b}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => s.push(' '),
            c => s.push(c),
        }
    }
    let s = collapse_ws(&s);
    let Some(layout) = layout else { return s };
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if layout.has(ch) {
            out.push(ch);
            continue;
        }
        // drop the accent, keep the base letter when the layout has it
        for b in ch.to_string().nfd() {
            if ('\u{0300}'..='\u{036f}').contains(&b) {
                continue;
            }
            if layout.has(b) {
                out.push(b);
            }
        }
    }
    collapse_spaces(&out)
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for c in s.chars() {
        if c == ' ' {
            if !prev_space {
                out.push(c);
            }
            prev_space = true;
        } else {
            out.push(c);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn ends_sentence(w: &str) -> bool {
    let t = w.trim_end_matches(|c| matches!(c, '"' | '\'' | ')' | ']'));
    t.ends_with(['.', '!', '?']) && t.len() < w.len() + 1
}

/// Split a long text into parts of about `max` words. A part ends at the end of a sentence when one
/// falls in the last fifth of the part, else after exactly `max` words. The last part is never
/// shorter than a quarter of `max`: it joins the part before.
pub fn chunk_words(text: &str, max: usize) -> Vec<String> {
    let max = max.max(1);
    let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
    if words.len() <= max {
        return if words.is_empty() { vec![] } else { vec![words.join(" ")] };
    }
    let mut parts: Vec<Vec<&str>> = vec![];
    let mut i = 0;
    while i < words.len() {
        let mut end = (i + max).min(words.len());
        if end < words.len() {
            let lo = i + (max as f64 * 0.8).floor() as usize;
            let mut k = end;
            while k > lo {
                if ends_sentence(words[k - 1]) {
                    end = k;
                    break;
                }
                k -= 1;
            }
        }
        parts.push(words[i..end].to_vec());
        i = end;
    }
    if parts.len() > 1 && (parts.last().unwrap().len() as f64) < max as f64 / 4.0 {
        let tail = parts.pop().unwrap();
        parts.last_mut().unwrap().extend(tail);
    }
    parts.into_iter().map(|p| p.join(" ")).collect()
}

/// Words per minute: 5 characters = 1 word.
pub fn wpm(chars: usize, ms: f64) -> f64 {
    if ms < 1.0 {
        return 0.0;
    }
    ((chars as f64 / 5.0) / (ms / 60000.0)).max(0.0)
}

/// Stars: below 90% accuracy 0, below 95% 1, 97% and the target speed 3, else 2.
pub fn stars(acc: f64, wpm: f64, target: f64) -> u8 {
    if acc < 90.0 {
        0
    } else if acc < 95.0 {
        1
    } else if acc >= 97.0 && wpm >= target {
        3
    } else {
        2
    }
}

pub fn fmt_time(sec: f64) -> String {
    let sec = sec.round() as i64;
    if sec < 60 {
        return format!("{sec} s");
    }
    let m = sec / 60;
    if m < 60 {
        return format!("{m} min");
    }
    format!("{} h {} min", m / 60, m % 60)
}

pub fn count_words(s: &str) -> usize {
    s.split_whitespace().count()
}

pub fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}
