//! The speakers' volume, and how loud they are right now.

pub use crate::sys::audio::Audio;

/// A change of the speakers' volume, or of the speakers.
#[derive(Clone, Copy)]
pub enum Event {
    Volume { ours: bool },
    Device,
}

pub type Tell = std::sync::Arc<dyn Fn(Event) + Send + Sync>;
