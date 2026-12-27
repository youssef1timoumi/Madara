//! The radios are the kernel's switches, which network managers follow, and connect again by
//! themselves. The brightness is the built-in screen's. (No hotspot: it's each manager's own.)

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use dbus::blocking::LocalConnection;

use crate::controls::{Switches, What};

const RADIOS: &str = "/sys/class/rfkill";
const TURN: &str = "/dev/rfkill";
const SCREENS: &str = "/sys/class/backlight";

pub struct Controls;

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(path).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn within(dir: &str) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}

/// The screen's name, how bright it is, and can be.
fn screen() -> Option<(PathBuf, u32, u32)> {
    let number = |path: PathBuf| read(path).parse::<u32>().ok();
    let all = within(SCREENS).filter_map(|p| Some((p.clone(), number(p.join("brightness"))?, number(p.join("max_brightness"))?)));
    // Some have a second one with fewer steps for the same screen.
    all.filter(|s| s.2 > 1).max_by_key(|s| s.2)
}

impl Controls {
    pub fn new() -> Self {
        Self
    }

    pub fn look(&self) -> Switches {
        let radios: Vec<_> = within(RADIOS)
            .map(|p| (read(p.join("type")), read(p.join("soft")) == "0" && read(p.join("hard")) != "1"))
            .collect();
        let on = |kind: &str| {
            let mut all = radios.iter().filter(|r| r.0 == kind).peekable();
            all.peek().is_some().then(|| all.any(|r| r.1))
        };
        Switches {
            wifi: on("wlan"),
            bluetooth: on("bluetooth"),
            light: screen().map(|(_, now, most)| now as f32 / most as f32),
            ..Switches::default()
        }
    }

    pub fn turn(&self, what: What, on: bool) -> Result<(), &'static str> {
        let kind = match what {
            What::Wifi => 1,
            What::Bluetooth => 2,
            What::Hotspot | What::Flight => return Ok(()),
        };
        // From linux/rfkill.h: no single one, the kind, change all, blocked, and not by a key.
        let event = [0, 0, 0, 0, kind, 3, !on as u8, 0];
        let done = std::fs::OpenOptions::new().write(true).open(TURN).and_then(|mut f| f.write_all(&event));
        done.map_err(|e| {
            crate::log(&format!("turning {what:?} {}: {e}", if on { "on" } else { "off" }));
            "Not allowed"
        })
    }

    /// There's no one switch for it here.
    pub fn flight(&self) -> Option<bool> {
        None
    }

    /// Whoever manages the network does.
    pub fn join(&self) {}

    pub fn set_light(&self, part: f32) {
        let Some((path, _, most)) = screen() else { return };
        let to = ((part * most as f32).round() as u32).max(1);
        if std::fs::write(path.join("brightness"), to.to_string()).is_ok() {
            return;
        }
        // Only the system may, and does it for who sits in front of the screen.
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let asked = LocalConnection::new_system().and_then(|bus| {
            let session = bus.with_proxy("org.freedesktop.login1", "/org/freedesktop/login1/session/auto", Duration::from_secs(2));
            session.method_call::<(), _, _, _>("org.freedesktop.login1.Session", "SetBrightness", ("backlight", name, to))
        });
        if let Err(e) = asked {
            crate::log(&format!("brightness: {e}"));
        }
    }
}
