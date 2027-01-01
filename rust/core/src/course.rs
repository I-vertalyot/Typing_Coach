//! The course for one keyboard layout, and which characters a learner knows.

use crate::content::{content_for, Exercise, Lesson};
use crate::layout::{is_dead, Layout, Script};
use std::collections::BTreeSet;

pub struct NumKey {
    pub pos: u8,
    pub digit: char,
    pub sym: char,
    pub shift: bool,
}

/// "The other layer" of each digit key: the character on it that is not the digit — with Shift on
/// English and German keyboards, without Shift on Czech ones.
pub fn num_row_layer(layout: &Layout) -> Vec<NumKey> {
    let mut out = vec![];
    for i in 1..=10u8 {
        let d = char::from_digit((i % 10) as u32, 10).unwrap();
        let Some(m) = layout.map.get(&format!("Digit{d}")) else { continue };
        for (k, s) in m.iter().enumerate() {
            if s.is_empty() || is_dead(s) {
                continue;
            }
            let mut cs = s.chars();
            let (Some(c), None) = (cs.next(), cs.next()) else { continue };
            if c != d {
                out.push(NumKey { pos: i, digit: d, sym: c, shift: k == 1 });
                break;
            }
        }
    }
    out
}

/// Characters a learner knows after the lessons up to index `up_to` (inclusive).
pub fn allowed_chars(course: &[Lesson], up_to: isize) -> BTreeSet<char> {
    let mut set: BTreeSet<char> = [' '].into();
    if up_to < 0 {
        return set;
    }
    for l in course.iter().take(up_to as usize + 1) {
        if l.part != 1 {
            set.extend("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,?!'\":-".chars());
            continue;
        }
        set.extend(l.new_chars.chars());
    }
    set
}

/// The course with the number-row lessons filled in for this layout.
pub fn resolve_course(layout: &Layout) -> Vec<Lesson> {
    let content = content_for(layout.script());
    let mut course: Vec<Lesson> = content.course.clone();
    let layer = num_row_layer(layout);
    let czech_top = layer.iter().any(|x| !x.shift);
    for idx in 0..course.len() {
        let Some([a, b]) = course[idx].num_row else { continue };
        let mine: Vec<&NumKey> = layer.iter().filter(|x| x.pos >= a && x.pos <= b).collect();
        let before = allowed_chars(&course, idx as isize - 1);
        let syms: Vec<char> = mine.iter().map(|x| x.sym).collect();
        let mut allowed = before.clone();
        allowed.extend(syms.iter().copied());
        let list = syms.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
        let pair = |x: &NumKey| if czech_top { format!("{}{}", x.sym, x.digit) } else { format!("{}{}", x.digit, x.sym) };
        let drill1 = mine.iter().map(|x| format!("{} {}{} {}", x.sym, x.sym, x.sym, pair(x))).collect::<Vec<_>>().join(" ");
        let joined: String = syms.iter().collect();
        let rev: Vec<char> = syms.iter().rev().copied().collect();
        let rev_joined: String = rev.iter().collect();
        let drill2 = if b - a > 5 {
            format!("{} {} {}", joined, rev_joined, mine.iter().map(|x| pair(x)).collect::<Vec<_>>().join(" "))
        } else {
            let sp = |v: &[char]| v.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
            format!("{} {} {} {}", sp(&syms), sp(&rev), joined, rev_joined)
        };
        let fits = |t: &str| t.chars().all(|c| allowed.contains(&c));
        let sentences = |k: usize| {
            let mut seen: Vec<String> = vec![];
            for c in &syms {
                let list: Vec<&String> = content.symbol_sentences.get(&c.to_string()).map(|v| v.iter().filter(|t| fits(t)).collect()).unwrap_or_default();
                if list.is_empty() {
                    continue;
                }
                let t = list[k % list.len()].clone();
                if !seen.contains(&t) {
                    seen.push(t);
                }
            }
            seen.join(" ")
        };
        let l = &mut course[idx];
        l.new_chars = syms.iter().filter(|c| !before.contains(c)).collect();
        l.show = syms.iter().map(|c| c.to_string()).collect();
        l.intro = if czech_top {
            format!("On a Czech keyboard the top row types these letters without Shift: {list}. Use the same finger as for the number on that key.")
        } else {
            format!("Hold Shift and press a number key to type its symbol: {list}. Use the same finger as for the number, and the little finger of the other hand for Shift.")
        };
        // one line: each symbol alone, all of them together, then in sentences
        let (s0, s1) = (sentences(0), sentences(1));
        let mut line = format!("{drill1} {drill2}");
        for s in [&s0, &s1] {
            if !s.is_empty() && !line.contains(s.as_str()) && line.chars().count() + s.chars().count() < 340 {
                line.push(' ');
                line.push_str(s);
            }
        }
        l.ex = vec![Exercise { t: line, n: Some("Say each symbol as you type it.".into()) }];
    }
    // the texts about the keys describe a US keyboard; on other ones the picture shows the places
    if layout.script() == Script::Latin {
        let us = Layout::build("us");
        let place = |lay: &Layout, c: char| lay.key_for(c).map(|k| (k.code.to_string(), k.shift));
        for l in course.iter_mut().filter(|l| l.num_row.is_none() && !l.new_chars.is_empty()) {
            if l.new_chars.chars().any(|c| place(layout, c) != place(&us, c)) {
                l.intro = "The picture shows where the new keys are on your keyboard and which finger to use. Come back to the home row after every key.".into();
            }
        }
    }
    course
}
