//! The desktop's notifications, heard on their way over D-Bus: apps send them to the
//! desktop, which goes on to show them as always.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use dbus::arg::{PropMap, RefArg};
use dbus::blocking::LocalConnection;
use dbus::{Message, MessageType};

use super::media::file;
use crate::toasts::{DENIED, NEW, ON, Toast};

pub fn start(arrived: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = run(arrived) {
            crate::log(&format!("notifications: {e}"));
            DENIED.store(true, Ordering::Relaxed);
        }
    });
}

fn run(arrived: impl Fn()) -> Result<(), dbus::Error> {
    // A connection of its own: from here on it can only listen.
    let bus = LocalConnection::new_session()?;
    let rules = vec![
        "type='method_call',interface='org.freedesktop.Notifications',member='Notify'",
        "type='method_call',interface='org.gtk.Notifications',member='AddNotification'",
    ];
    let desk = bus.with_proxy("org.freedesktop.DBus", "/org/freedesktop/DBus", Duration::from_secs(5));
    let _: () = desk.method_call("org.freedesktop.DBus.Monitoring", "BecomeMonitor", (rules, 0u32))?;
    let bus = bus.channel();
    loop {
        bus.read_write(None).map_err(|_| dbus::Error::new_failed("the bus is gone"))?;
        let mut any = false;
        while let Some(message) = bus.pop_message() {
            if message.msg_type() != MessageType::MethodCall || !ON.load(Ordering::Relaxed) {
                continue;
            }
            let toast = match message.member().as_deref() {
                Some("Notify") => notify(&message),
                Some("AddNotification") => add(&message),
                _ => None,
            };
            if let Some(toast) = toast {
                NEW.lock().unwrap().push(toast);
                any = true;
            }
        }
        if any {
            arrived();
        }
    }
}

fn notify(message: &Message) -> Option<Toast> {
    let mut args = message.iter_init();
    let app: String = args.read().ok()?;
    let _: u32 = args.read().ok()?;
    let icon: String = args.read().ok()?;
    let title: String = args.read().ok()?;
    let body: String = args.read().ok()?;
    let _: Vec<String> = args.read().ok()?;
    let hints: PropMap = args.read().ok()?;
    // The desktop's own bubbles for the volume or the brightness, one after the other.
    if hints.keys().any(|k| k.ends_with("synchronous")) {
        return None;
    }
    let hint = |name: &str| hints.get(name).and_then(|v| v.0.as_str()).map(String::from);
    let entry = hint("desktop-entry").unwrap_or_default();
    let known = Entry::find(&entry);
    let picture = ["image-data", "image_data", "icon_data"].iter().find_map(|n| pixels(&*hints.get(*n)?.0));
    let named = hint("image-path").or_else(|| hint("image_path")).into_iter().chain([icon]).chain(known.as_ref().map(|k| k.icon.clone()));
    let picture = picture.or_else(|| named.filter(|n| !n.is_empty()).find_map(|n| std::fs::read(find_icon(&n)?).ok()));
    let app = if app.is_empty() || app == "notify-send" { known.map_or(app, |k| k.name) } else { app };
    toast(app, entry, title, body, picture)
}

/// GNOME's own way, for its apps.
fn add(message: &Message) -> Option<Toast> {
    let mut args = message.iter_init();
    let id: String = args.read().ok()?;
    let _: String = args.read().ok()?;
    let what: PropMap = args.read().ok()?;
    let text = |name: &str| what.get(name).and_then(|v| v.0.as_str()).unwrap_or_default().to_string();
    let known = Entry::find(&id);
    let picture = known.as_ref().and_then(|k| std::fs::read(find_icon(&k.icon)?).ok());
    let app = known.map_or_else(|| id.rsplit('.').next().unwrap_or(&id).to_string(), |k| k.name);
    toast(app, id, text("title"), text("body"), picture)
}

fn toast(app: String, app_id: String, title: String, body: String, picture: Option<Vec<u8>>) -> Option<Toast> {
    let line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (title, body) = (line(&title), line(&plain(&body)));
    if title.is_empty() && body.is_empty() {
        return None;
    }
    let (title, body) = if title.is_empty() { (body, title) } else { (title, body) };
    let icon = picture.and_then(|p| crate::art::decode(&p)).map(Arc::new);
    Some(Toast { app, app_id, title, body, icon, at: Instant::now(), new: true })
}

/// The text without its markup, which only the body can have.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(['<', '&']) {
        out += &rest[..i];
        rest = &rest[i..];
        let tag = rest.strip_prefix('<').is_some_and(|t| t.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/'));
        if tag && let Some(end) = rest.find('>') {
            rest = &rest[end + 1..];
            continue;
        }
        let known = [("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'")];
        match known.iter().find(|k| rest.starts_with(k.0)) {
            Some((code, to)) => (out += to, rest = &rest[code.len()..]).0,
            None => (out.push_str(&rest[..1]), rest = &rest[1..]).0,
        }
    }
    out + rest
}

/// A picture sent as its pixels: width, height, bytes in a row, see-through or not, bits,
/// channels and the bytes.
fn pixels(value: &dyn RefArg) -> Option<Vec<u8>> {
    let mut parts = value.as_iter()?;
    // The value may still be wrapped.
    let first = parts.next()?;
    if first.as_i64().is_none() {
        return pixels(first);
    }
    let mut next = || parts.next()?.as_i64();
    let (w, h, row) = (first.as_i64()? as usize, next()? as usize, next()? as usize);
    let (_, _, channels) = (next(), next()?, next()? as usize);
    let bytes: Vec<u8> = parts.next()?.as_iter()?.filter_map(|b| b.as_u64()).map(|b| b as u8).collect();
    if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) || !(3..=4).contains(&channels) || row < w * channels {
        return None;
    }
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for p in bytes.get(y * row..y * row + w * channels)?.chunks(channels) {
            out.extend([p[0], p[1], p[2], p.get(3).copied().unwrap_or(255)]);
        }
    }
    super::art::file(out, w as u32, h as u32)
}

/// Where apps and icons are, the user's own first.
fn shares() -> Vec<PathBuf> {
    let set = |name| std::env::var(name).ok().filter(|v: &String| !v.is_empty());
    let own = set("XDG_DATA_HOME").unwrap_or_else(|| format!("{}/.local/share", set("HOME").unwrap_or_default()));
    let all = set("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let flatpak = [format!("{own}/flatpak/exports/share"), "/var/lib/flatpak/exports/share".into()];
    [own].into_iter().chain(all.split(':').map(String::from)).chain(flatpak).map(PathBuf::from).collect()
}

/// An installed app.
pub(super) struct Entry {
    name: String,
    pub icon: String,
}

impl Entry {
    pub fn find(id: &str) -> Option<Self> {
        if id.is_empty() || id.contains('/') {
            return None;
        }
        let text = shares().iter().find_map(|s| std::fs::read_to_string(s.join(format!("applications/{id}.desktop"))).ok())?;
        let main = text.split("\n[").next()?;
        let of = |key: &str| main.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).unwrap_or_default().to_string();
        Some(Self { name: of("Name"), icon: of("Icon") })
    }
}

/// An icon's file, by its path or its name.
pub(super) fn find_icon(name: &str) -> Option<PathBuf> {
    if let Some(path) = file(name) {
        return Some(path);
    }
    if name.contains('/') {
        return None;
    }
    let shares = shares();
    let named = |dir: &Path| Some(dir.join(format!("{name}.png"))).filter(|p| p.exists());
    ["128x128", "96x96", "64x64", "256x256", "48x48", "512x512"]
        .iter()
        .flat_map(|size| shares.iter().map(move |s| s.join(format!("icons/hicolor/{size}/apps"))))
        .find_map(|dir| named(&dir))
        .or_else(|| shares.iter().find_map(|s| named(&s.join("pixmaps"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_taken_out() {
        assert_eq!(plain("<b>Hi</b> you &amp; me"), "Hi you & me");
        assert_eq!(plain("1 < 2 & 3 é <a href=\"x\">link</a>"), "1 < 2 & 3 é link");
        assert_eq!(plain("&lt;3"), "<3");
        assert_eq!(plain("a <b"), "a <b");
    }
}
