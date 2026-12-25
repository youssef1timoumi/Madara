//! Everything that's Windows' own.

pub mod art;
pub mod audio;
pub mod draw;
pub mod media;
pub mod net;
pub mod prefs;
pub mod start;
pub mod toasts;
pub mod when;
mod window;

pub use windows::Win32::Foundation::{POINT as Point, RECT as Rect};

pub use window::*;

/// How the settings name starting by itself.
pub const START: &str = "Start with Windows";
/// Why there are no notifications, and where to change that.
pub const DENIED: (&str, &str) = ("Windows doesn't allow it", "Settings › Privacy & security › Notifications");
