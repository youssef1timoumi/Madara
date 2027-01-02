//! Files in and out of the island. The page for the phone isn't on Linux yet, so there's
//! no clipboard and nothing can be dropped.

use std::path::{Path, PathBuf};

use crate::art::Art;

pub fn downloads() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Downloads")
}

pub fn picture(path: &Path) -> Option<Art> {
    let small = std::fs::metadata(path).is_ok_and(|m| m.len() < 24 << 20);
    small.then(|| std::fs::read(path).ok()).flatten().and_then(|b| crate::art::decode(&b))
}

pub fn reveal(path: PathBuf) {
    if let Some(folder) = path.parent() {
        super::open(folder.to_string_lossy().into_owned());
    }
}

pub fn screenshot() {}

pub fn clip_count() -> u32 {
    0
}

pub fn has_picture() -> bool {
    false
}

pub enum Clip {
    #[allow(dead_code)]
    Files(Vec<PathBuf>),
    #[allow(dead_code)]
    Picture(Vec<u8>),
    #[allow(dead_code)]
    Text(String),
}

pub fn clipboard() -> Option<Clip> {
    None
}

pub fn copy_file(_: &super::Window, _: &Path) -> bool {
    false
}

pub fn copy_text(_: &super::Window, _: &str) -> bool {
    false
}
