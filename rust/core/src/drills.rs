//! Random drills from word lists.

use std::collections::BTreeSet;

/// A source of random numbers in [0, 1).
pub type Rng<'a> = &'a mut dyn FnMut() -> f64;

/// A small, fast generator for drills (not for anything secret).
pub struct XorShift(pub u64);
impl XorShift {
    pub fn new(seed: u64) -> Self {
        XorShift(seed.max(1))
    }
    pub fn next_f64(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
}

pub fn pick<'a, T>(v: &'a [T], rng: Rng) -> &'a T {
    &v[((rng() * v.len() as f64) as usize).min(v.len() - 1)]
}

pub fn shuffle<T>(v: &mut [T], rng: Rng) {
    for i in (1..v.len()).rev() {
        let j = ((rng() * (i + 1) as f64) as usize).min(i);
        v.swap(i, j);
    }
}

/// Random drill from a word list, using only allowed characters, favouring focus characters.
pub fn make_drill(words: &[String], allowed: &BTreeSet<char>, focus: &[char], count: usize, rng: Rng) -> String {
    let mut seen = BTreeSet::new();
    let ok: Vec<&String> = words
        .iter()
        .filter(|w| !w.is_empty() && w.chars().all(|c| allowed.contains(&c)) && seen.insert(w.as_str()))
        .collect();
    if ok.is_empty() {
        return String::new();
    }
    let focus: BTreeSet<char> = focus.iter().copied().filter(|c| allowed.contains(c)).collect();
    let weighted: Vec<(&String, f64)> = ok
        .iter()
        .map(|w| {
            let wt = if focus.is_empty() {
                1.0
            } else {
                let hits = w.chars().filter(|c| focus.contains(c)).count();
                if hits > 0 { 1.0 + hits as f64 * 3.0 } else { 0.35 }
            };
            (*w, wt)
        })
        .collect();
    let total: f64 = weighted.iter().map(|x| x.1).sum();
    let mut out: Vec<&str> = vec![];
    let mut prev = "";
    let mut guard = 0;
    while out.len() < count && guard < count * 50 {
        guard += 1;
        let mut r = rng() * total;
        let mut choice = weighted[0].0.as_str();
        for (w, wt) in &weighted {
            r -= wt;
            if r <= 0.0 {
                choice = w.as_str();
                break;
            }
        }
        if choice == prev && ok.len() > 1 {
            continue;
        }
        out.push(choice);
        prev = choice;
    }
    out.join(" ")
}
