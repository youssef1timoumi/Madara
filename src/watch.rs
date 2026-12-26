//! Which apps have the microphone or a camera open right now.

use std::sync::{Mutex, OnceLock};

pub use crate::sys::watch::start;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Use {
    /// The apps' names.
    pub mic: Vec<String>,
    pub cam: Vec<String>,
    /// The microphones in use are muted, all of them.
    pub muted: bool,
}

pub static NOW: Mutex<Use> = Mutex::new(Use { mic: Vec::new(), cam: Vec::new(), muted: false });
pub static CHANGED: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Writes down what's used now, and tells the window if that's news.
pub fn set(f: impl FnOnce(&mut Use)) {
    let news = {
        let mut now = NOW.lock().unwrap();
        let now = &mut *now;
        let old = now.clone();
        f(now);
        for names in [&mut now.mic, &mut now.cam] {
            names.sort();
            names.dedup();
        }
        *now != old
    };
    if news && let Some(changed) = CHANGED.get() {
        changed();
    }
}
