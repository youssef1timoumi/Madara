//! Who has a camera open. The kernel tells when a camera's file is opened or closed, and
//! then its processes' open files say by whom. (Who listens comes from the sound server:
//! see [`super::audio`].)

use std::ffi::CString;
use std::path::PathBuf;
use std::time::Duration;

use crate::watch::{CHANGED, set};

pub fn start(changed: impl Fn() + Send + Sync + 'static) {
    let _ = CHANGED.set(Box::new(changed));
    std::thread::spawn(follow);
}

fn cameras() -> Vec<PathBuf> {
    let all = std::fs::read_dir("/dev").into_iter().flatten().flatten().map(|e| e.path());
    all.filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("video"))).collect()
}

fn follow() {
    let news = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
    if news < 0 {
        return;
    }
    let watch = |path: PathBuf, what: u32| {
        if let Ok(path) = CString::new(path.into_os_string().into_encoded_bytes()) {
            // Watching the same file again changes nothing.
            unsafe { libc::inotify_add_watch(news, path.as_ptr(), what) };
        }
    };
    // Cameras come and go, and may be allowed to the user a moment later.
    watch("/dev".into(), libc::IN_CREATE | libc::IN_DELETE | libc::IN_ATTRIB);
    let mut some = [0u8; 4096];
    loop {
        cameras().into_iter().for_each(|c| watch(c, libc::IN_OPEN | libc::IN_CLOSE));
        let cam = watchers();
        set(|now| now.cam = cam);
        if unsafe { libc::read(news, some.as_mut_ptr().cast(), some.len()) } <= 0 {
            return;
        }
        // Opened only to see what it can do, mostly.
        std::thread::sleep(Duration::from_millis(400));
    }
}

/// The user's processes that have a camera open.
fn watchers() -> Vec<String> {
    let cameras = cameras();
    if cameras.is_empty() {
        return Vec::new();
    }
    let watches = |process: &PathBuf| {
        let files = std::fs::read_dir(process.join("fd")).into_iter().flatten().flatten();
        files.filter_map(|f| std::fs::read_link(f.path()).ok()).any(|f| cameras.contains(&f))
    };
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten().map(|e| e.path());
    all.filter(|p| p.file_name().is_some_and(|n| n.as_encoded_bytes()[0].is_ascii_digit()))
        .filter(watches)
        .filter_map(|p| std::fs::read_to_string(p.join("comm")).ok())
        .map(|name| name.trim().to_string())
        .collect()
}
