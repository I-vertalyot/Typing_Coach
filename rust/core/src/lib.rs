//! Typing Coach core: lessons, keyboard layouts, saved progress and how copies from several
//! devices merge, drills and the weak-key / weak-word rules. No UI and no clock: the caller passes
//! the time, the local day and a random source, so everything here is easy to test.

pub mod content;
pub mod course;
pub mod drills;
pub mod files;
pub mod layout;
pub mod modes;
pub mod newline;
pub mod progress;
pub mod state;
pub mod text;
