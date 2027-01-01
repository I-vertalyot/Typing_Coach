//! The other ways to type on the Learn page: phrases, letters from phrases and all symbols.
//! Every run is one line of about 300 characters, without breaks.

use crate::drills::{pick, shuffle, Rng};
use crate::layout::Layout;

pub const LINE: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Phrases,
    Letters,
    Symbols,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Phrases, Mode::Letters, Mode::Symbols];

    pub fn id(self) -> &'static str {
        match self {
            Mode::Phrases => "phrases",
            Mode::Letters => "letters",
            Mode::Symbols => "symbols",
        }
    }
}

/// Phrases in random order, up to about `LINE` characters. `seen` keeps the ones you typed, so none
/// comes again before you have typed them all.
pub fn phrases(all: &[String], seen: &mut Vec<usize>, rng: Rng) -> String {
    seen.retain(|i| *i < all.len());
    let mut out: Vec<usize> = vec![];
    let len = |v: &[usize]| v.iter().map(|i| all[*i].chars().count() + 1).sum::<usize>();
    while !all.is_empty() && out.len() < all.len() {
        let mut left: Vec<usize> = (0..all.len()).filter(|i| !seen.contains(i) && !out.contains(i)).collect();
        if left.is_empty() {
            // all typed: a new round
            seen.clear();
            left = (0..all.len()).filter(|i| !out.contains(i)).collect();
        }
        let i = *pick(&left, rng);
        if !out.is_empty() && len(&out) + all[i].chars().count() > LINE + 15 {
            break;
        }
        out.push(i);
        seen.push(i);
    }
    out.iter().map(|i| all[*i].as_str()).collect::<Vec<_>>().join(" ")
}

/// The same characters in random places. The spaces stay, so the "words" keep their length.
pub fn letters(text: &str, rng: Rng) -> String {
    let mut cs: Vec<char> = text.chars().filter(|c| *c != ' ').collect();
    shuffle(&mut cs, rng);
    let mut it = cs.into_iter();
    text.chars().map(|c| if c == ' ' { ' ' } else { it.next().unwrap_or(' ') }).collect()
}

/// Every character of the keyboard, each as often as the others, in groups of five.
pub fn symbols(layout: &Layout, rng: Rng) -> String {
    let mut keys: Vec<char> = layout.char_to_key.keys().copied().filter(|c| !c.is_whitespace()).collect();
    keys.sort_unstable();
    let mut bag: Vec<char> = vec![];
    let mut out = String::new();
    for i in 0..LINE / 6 {
        if i > 0 {
            out.push(' ');
        }
        for _ in 0..5 {
            if bag.is_empty() {
                bag = keys.clone();
                shuffle(&mut bag, rng);
            }
            out.extend(bag.pop());
        }
    }
    out
}
