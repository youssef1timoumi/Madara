//! Everything that's Windows' own.

pub mod art;
pub mod audio;
pub mod banners;
pub mod controls;
pub mod draw;
mod front;
pub mod media;
pub mod net;
pub mod prefs;
pub mod share;
pub mod sound;
pub mod start;
pub mod toasts;
pub mod watch;
pub mod when;
mod window;

pub use windows::Win32::Foundation::{POINT as Point, RECT as Rect};

pub use window::*;

/// Where headphones and the like are paired.
pub fn open_bluetooth() {
    open("ms-settings:bluetooth".into());
}

/// How the settings name starting by itself.
pub const START: &str = "Start with Windows";
/// Why there are no notifications, and where to change that.
pub const DENIED: (&str, &str) = ("Windows doesn't allow it", "Settings › Privacy & security › Notifications");
