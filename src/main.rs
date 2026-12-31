#![windows_subsystem = "windows"]
//! A small live island at the edge of the screen. One window, drawn on the CPU only when
//! something changed; otherwise the app sleeps. What's different on Windows and on Linux
//! is in `windows/` and `linux/`, which have the same names in them.

mod app;
mod art;
mod audio;
mod controls;
mod draw;
mod island;
mod link;
mod lyrics;
mod marks;
mod media;
mod prefs;
mod settings;
mod sound;
#[cfg(feature = "snapshot")]
mod snapshot;
#[cfg(unix)]
#[path = "linux/mod.rs"]
mod sys;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod sys;
mod toasts;
mod watch;
mod when;

use std::io::Write;

/// The app's name, wherever it's shown.
pub const NAME: &str = "Madara";

pub fn log(text: &str) {
    let dir = settings::dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("log.txt");
    let long = std::fs::metadata(&path).is_ok_and(|m| m.len() > 64 << 10);
    let file = std::fs::OpenOptions::new().create(true).write(true).append(!long).truncate(long).open(path);
    if let Ok(mut file) = file {
        let now = when::now();
        // All at once, since several threads may be writing.
        let line = format!("{} {} {text}\n", when::date(&now, "yyyy-MM-dd"), when::clock(&now));
        let _ = file.write_all(line.as_bytes());
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some(lyrics::HELPER) {
        std::process::exit(lyrics::serve(args));
    }
    if let Some(code) = sys::helper() {
        std::process::exit(code);
    }
    std::panic::set_hook(Box::new(|p| {
        log(&format!("crash: {p}"));
        #[cfg(windows)]
        sys::banners::end();
    }));
    #[cfg(feature = "snapshot")]
    if let [dir, only @ ..] = &std::env::args().skip_while(|a| a != "--snapshot").skip(1).collect::<Vec<_>>()[..] {
        snapshot::run(dir, only.first().map(String::as_str)).expect("snapshot");
        return;
    }
    if let Err(e) = sys::run() {
        log(&format!("stopped: {e}"));
        #[cfg(unix)]
        {
            eprintln!("{NAME} couldn't start, or had to stop: {e}");
            std::process::exit(1);
        }
    }
}
