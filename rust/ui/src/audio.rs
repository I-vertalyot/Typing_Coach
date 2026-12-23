//! Sounds (Web Audio, created on the first key press) and the metronome.

use typing_core::layout::Script;
use crate::dom::{clear_interval, perf_now, set_interval, set_timeout};
use std::cell::RefCell;
use std::rc::Rc;
use web_sys::{AudioContext, AudioContextState, OscillatorType};

thread_local! {
    static CTX: RefCell<Option<AudioContext>> = const { RefCell::new(None) };
    static METRO: RefCell<Metro> = RefCell::new(Metro::default());
}

fn ctx() -> Option<AudioContext> {
    CTX.with(|c| {
        if c.borrow().is_none() {
            *c.borrow_mut() = AudioContext::new().ok();
        }
        c.borrow().clone()
    })
}

fn tone_at(ctx: &AudioContext, at: f64, freq: f32, dur: f64, kind: OscillatorType, vol: f32) {
    let (Ok(o), Ok(g)) = (ctx.create_oscillator(), ctx.create_gain()) else { return };
    o.set_type(kind);
    o.frequency().set_value(freq);
    let gain = g.gain();
    let _ = gain.set_value_at_time(0.0001, at);
    let _ = gain.exponential_ramp_to_value_at_time(vol, at + 0.004);
    let _ = gain.exponential_ramp_to_value_at_time(0.0001, at + dur);
    let _ = o.connect_with_audio_node(&g);
    let _ = g.connect_with_audio_node(&ctx.destination());
    let _ = o.start_with_when(at);
    let _ = o.stop_with_when(at + dur + 0.02);
}

fn tone(freq: f32, dur: f64, kind: OscillatorType, vol: f32) {
    let Some(c) = ctx() else { return };
    if c.state() == AudioContextState::Suspended {
        let _ = c.resume();
    }
    tone_at(&c, c.current_time(), freq, dur, kind, vol);
}

pub fn click() {
    tone(1900.0, 0.025, OscillatorType::Triangle, 0.035);
}
pub fn error() {
    tone(170.0, 0.12, OscillatorType::Sine, 0.12);
}

/// One beat per key. Every 5th beat is accented, like one word.
#[derive(Default)]
struct Metro {
    timer: Option<i32>,
    next: f64,
    n: u64,
    wpm: f64,
    on_beat: Option<Rc<dyn Fn(bool)>>,
}

pub fn metro_start(wpm: f64, on_beat: Rc<dyn Fn(bool)>) {
    metro_stop();
    if wpm <= 0.0 {
        return;
    }
    let c = ctx();
    if let Some(c) = &c {
        if c.state() == AudioContextState::Suspended {
            let _ = c.resume();
        }
    }
    METRO.with(|m| {
        let mut m = m.borrow_mut();
        m.wpm = wpm;
        m.n = 0;
        m.next = perf_now() + 50.0;
        m.on_beat = Some(on_beat);
    });
    // Look ahead 100 ms: beat times come from one steady clock; the sound is scheduled on the
    // audio clock at the same moment, so the rhythm stays even.
    let tick = move || {
        let now = perf_now();
        let mut beats = vec![];
        METRO.with(|m| {
            let mut m = m.borrow_mut();
            let step = 60000.0 / (m.wpm * 5.0);
            while m.next < now + 100.0 {
                beats.push((m.n % 5 == 0, (m.next - now).max(0.0)));
                m.next += step;
                m.n += 1;
            }
        });
        let cb = METRO.with(|m| m.borrow().on_beat.clone());
        for (accent, delay) in beats {
            if let Some(c) = &c {
                if c.state() == AudioContextState::Running {
                    let (f, v) = if accent { (1560.0, 0.09) } else { (1040.0, 0.05) };
                    tone_at(c, c.current_time() + delay / 1000.0, f, 0.03, OscillatorType::Square, v);
                }
            }
            if let Some(cb) = cb.clone() {
                set_timeout(delay as i32, move || cb(accent));
            }
        }
    };
    tick();
    let id = set_interval(25, tick);
    METRO.with(|m| m.borrow_mut().timer = Some(id));
}

pub fn metro_set_wpm(wpm: f64) {
    if metro_running() {
        if wpm <= 0.0 {
            metro_stop();
        } else {
            METRO.with(|m| m.borrow_mut().wpm = wpm);
        }
    }
}

pub fn metro_stop() {
    METRO.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(t) = m.timer.take() {
            clear_interval(t);
        }
        m.on_beat = None;
    });
}

pub fn metro_running() -> bool {
    METRO.with(|m| m.borrow().timer.is_some())
}
pub fn metro_beats() -> u64 {
    METRO.with(|m| m.borrow().n)
}
pub fn metro_current_wpm() -> f64 {
    METRO.with(|m| m.borrow().wpm)
}

/// Read a text aloud with the system voice.
pub fn speak(text: &str) {
    let Some(s) = crate::dom::window().speech_synthesis().ok() else { return };
    s.cancel();
    if let Ok(u) = web_sys::SpeechSynthesisUtterance::new_with_text(text) {
        u.set_lang(if Script::of_text(text) == Some(Script::Ukrainian) { "uk-UA" } else { "en-US" });
        s.speak(&u);
    }
}
pub fn stop_speaking() {
    if let Ok(s) = crate::dom::window().speech_synthesis() {
        s.cancel();
    }
}
