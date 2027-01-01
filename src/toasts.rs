//! The system's notifications, as they come in. They stay in memory only.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::art::Art;
pub use crate::sys::toasts::start;

#[derive(Clone)]
pub struct Toast {
    pub app: String,
    /// To open the app with; empty when it isn't known.
    pub app_id: String,
    pub title: String,
    pub body: String,
    pub icon: Option<Arc<Art>>,
    pub at: Instant,
    /// Not seen yet on the page.
    pub new: bool,
}

/// New ones, until the window takes them.
pub static NEW: Mutex<Vec<Toast>> = Mutex::new(Vec::new());
pub static ON: AtomicBool = AtomicBool::new(true);
/// The system doesn't let the app read notifications.
pub static DENIED: AtomicBool = AtomicBool::new(false);
