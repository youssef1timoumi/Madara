//! Everything that's Linux' own, or another Unix' with the same desktops.

pub mod art;
pub mod audio;
pub mod controls;
pub mod draw;
mod icons;
mod keys;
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

pub use net::helper;
pub use window::*;

use crate::island::Power;

/// A part of the screen or of a window, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// How the settings name starting by itself.
pub const START: &str = "Start at login";
/// Why there are no notifications.
pub const DENIED: (&str, &str) = ("Can't read notifications", "The desktop doesn't let apps see them");

pub fn animations() -> bool {
    true
}

pub fn power() -> Power {
    let mut power = Power::default();
    let read = |path: std::path::PathBuf| std::fs::read_to_string(path).map(|s| s.trim().to_string()).unwrap_or_default();
    for supply in std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten() {
        let of = |name: &str| read(supply.path().join(name));
        // Mice and headsets have batteries too.
        if of("type") == "Battery" && of("scope") != "Device" && !power.battery {
            power.battery = true;
            power.percent = of("capacity").parse().unwrap_or(0).min(100);
            power.plugged = matches!(of("status").as_str(), "Charging" | "Full" | "Not charging");
        }
    }
    power.saver = read("/sys/firmware/acpi/platform_profile".into()) == "low-power";
    power
}

fn run_apart(program: &str, args: &[&str]) {
    let child = std::process::Command::new(program).args(args).stdout(std::process::Stdio::null()).spawn();
    if let Ok(mut child) = child {
        std::thread::spawn(move || child.wait());
    }
}

/// Starts an app from its id.
pub fn open_app(id: String) {
    run_apart("gtk-launch", &[&id]);
}

/// Where headphones and the like are paired: in the desktop's own settings, or any there are.
pub fn open_bluetooth() {
    let mut all = [("gnome-control-center", "bluetooth"), ("systemsettings", "kcm_bluetooth"), ("blueman-manager", "")];
    if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE")) {
        all.swap(0, 1);
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let there = |name: &str| std::env::split_paths(&path).any(|p| p.join(name).is_file());
    if let Some((name, page)) = all.into_iter().find(|a| there(a.0)) {
        run_apart(name, if page.is_empty() { &[] } else { std::slice::from_ref(&page) });
    }
}

/// Opens a link.
pub fn open(link: String) {
    run_apart("xdg-open", &[&link]);
}
