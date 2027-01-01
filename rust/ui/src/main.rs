//! Typing Coach interface, written in Rust and compiled to WebAssembly. It runs inside the Tauri
//! app on the Mac, and in any browser for tests.

mod app;
mod audio;
mod background;
mod cards;
mod dom;
mod keys;
mod learn;
mod options;
mod platform;
mod practice;
mod progress_view;
mod sessions;
mod typing;
mod widgets;

fn main() {
    app::start();
}
