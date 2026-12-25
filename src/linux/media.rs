//! Players that speak MPRIS over D-Bus, followed by their signals.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dbus::arg::{PropMap, RefArg, prop_cast};
use dbus::blocking::{BlockingSender, LocalConnection, Proxy, stdintf::org_freedesktop_dbus::Properties};
use dbus::message::MatchRule;
use dbus::{Message, Path};

use crate::art::{self, Art};
use crate::media::{CHECK, Cmd, GRACE, Pace, TICKS, TRACK, Track, choose, fnv, tidy};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// A stuck player must not hold up the rest for long.
const PATIENCE: Duration = Duration::from_millis(400);

/// The shown player's name on the bus, and its song's: what the buttons go to.
static SHOWN: Mutex<Option<(String, String)>> = Mutex::new(None);
/// Read everything anew.
static ANEW: AtomicBool = AtomicBool::new(false);
/// The cover that was last got from the web, and what came.
static GOT: Mutex<Option<(String, Vec<u8>)>> = Mutex::new(None);

/// `changed` is called after each change of [`TRACK`].
pub fn start(changed: impl Fn() + Send + 'static) -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        if let Err(e) = follow(changed) {
            crate::log(&format!("media: {e}"));
        }
    });
    std::thread::spawn(move || {
        if let Err(e) = control(rx) {
            crate::log(&format!("media buttons: {e}"));
        }
    });
    tx
}

/// Passes the buttons on to the player.
fn control(rx: Receiver<Cmd>) -> Result<(), dbus::Error> {
    let bus = LocalConnection::new_session()?;
    for cmd in rx {
        if matches!(cmd, Cmd::Sessions) {
            ANEW.store(true, Ordering::Relaxed);
            continue;
        }
        let Some((name, song)) = SHOWN.lock().unwrap().clone() else { continue };
        let call = |method: &str| Message::new_method_call(&name, PATH, PLAYER, method).ok();
        let message = match cmd {
            Cmd::Toggle => call("PlayPause"),
            Cmd::Next => call("Next"),
            Cmd::Prev => call("Previous"),
            Cmd::Seek(to) => Path::new(song).ok().and_then(|id| Some(call("SetPosition")?.append2(id, (to * 1e6) as i64))),
            _ => None,
        };
        if let Some(message) = message {
            let _ = bus.send_with_reply_and_block(message, PATIENCE);
        }
    }
    Ok(())
}

struct Player {
    name: String,
    playing: bool,
    /// What it's called.
    app: String,
}

fn follow(changed: impl Fn()) -> Result<(), dbus::Error> {
    let bus = LocalConnection::new_session()?;
    let news = std::rc::Rc::new(std::cell::Cell::new((true, true)));
    let owners = news.clone();
    bus.add_match(MatchRule::new_signal("org.freedesktop.DBus", "NameOwnerChanged"), move |names: (String,), _, _| {
        if names.0.starts_with(PREFIX) {
            owners.set((true, true));
        }
        true
    })?;
    for (interface, member) in [("org.freedesktop.DBus.Properties", "PropertiesChanged"), (PLAYER, "Seeked")] {
        let news = news.clone();
        bus.add_match(MatchRule::new_signal(interface, member).with_path(PATH), move |_: (), _, _| {
            news.set((true, news.get().1));
            true
        })?;
    }

    let mut players: Vec<Player> = Vec::new();
    let mut shown = String::new();
    let mut memory = Memory::default();
    // Since when the shown player is stopped while another one plays.
    let mut stopped: Option<Instant> = None;
    let mut read = Instant::now();
    loop {
        // The position is counted on here, and only looked at in case a player forgot to tell.
        let playing = TRACK.lock().unwrap().as_ref().is_some_and(|t| t.playing);
        let waiting = stopped.is_some() || memory.asked.is_some();
        bus.process(Duration::from_millis(if waiting { 150 } else { 1000 }))?;
        let anew = ANEW.swap(false, Ordering::Relaxed);
        let due = playing && read.elapsed() > CHECK;
        if news.get() == (false, false) && !(anew || due || waiting) {
            continue;
        }
        // A new song is several signals at once.
        while news.replace((false, news.get().1)).0 {
            bus.process(Duration::from_millis(25))?;
        }
        if news.take().1 {
            players = list(&bus)?;
        }
        read = Instant::now();
        for p in &mut players {
            let status = player(&bus, &p.name).get::<String>(PLAYER, "PlaybackStatus");
            p.playing = status.is_ok_and(|s| s == "Playing");
        }
        let states: Vec<_> = players.iter().map(|p| (p.name == shown, p.playing)).collect();
        let handover = !shown.is_empty() && states.iter().any(|p| p.1) && !states.contains(&(true, true));
        stopped = if handover { stopped.or_else(|| Some(Instant::now())) } else { None };
        let settled = !handover || stopped.is_some_and(|at| at.elapsed() >= GRACE);
        // One without a song isn't worth showing.
        let song = match choose(&states, settled).map(|i| &players[i]) {
            Some(p) => match track(&bus, p, p.name == shown, &mut memory) {
                Ok(track) => track.map(|t| (p.name.clone(), t)),
                // It closed in the middle, which is a signal of its own.
                Err(_) => continue,
            },
            None if !settled => continue,
            None => None,
        };
        if settled {
            stopped = None;
        }
        let id = memory.id.clone();
        *SHOWN.lock().unwrap() = song.as_ref().map(|s| (s.0.clone(), id));
        let track = song.map(|(name, track)| {
            shown = name;
            track
        });
        if track.is_none() {
            shown.clear();
        }
        let mut now = TRACK.lock().unwrap();
        let same = match (&*now, &track) {
            (Some(a), Some(b)) => a.looks_like(b),
            (a, b) => a.is_none() && b.is_none(),
        };
        if !same {
            *now = track;
            drop(now);
            changed();
        }
    }
}

fn player<'a>(bus: &'a LocalConnection, name: &'a str) -> Proxy<'a, &'a LocalConnection> {
    bus.with_proxy(name, PATH, PATIENCE)
}

fn list(bus: &LocalConnection) -> Result<Vec<Player>, dbus::Error> {
    let names = bus.with_proxy("org.freedesktop.DBus", "/", Duration::from_secs(5));
    let (names,): (Vec<String>,) = names.method_call("org.freedesktop.DBus", "ListNames", ())?;
    Ok(names
        .into_iter()
        // This one only repeats the others.
        .filter(|n| n.strip_prefix(PREFIX).is_some_and(|n| n != "playerctld"))
        .map(|name| {
            let app = player(bus, &name).get::<String>("org.mpris.MediaPlayer2", "Identity");
            let app = app.ok().filter(|a| !a.is_empty());
            Player { app: app.unwrap_or_else(|| tidy(&name[PREFIX.len()..])), playing: false, name }
        })
        .collect())
}

type Cover = ((String, u64), Option<Arc<Art>>);

/// What's kept from one reading of the shown player to the next.
#[derive(Default)]
struct Memory {
    /// The song's own name on the bus.
    id: String,
    pace: Pace,
    /// The position it said last.
    said: Option<i64>,
    /// The picture last shown, by where it's from and how large it's needed.
    cover: Option<Cover>,
    /// The one that's being got from the web.
    asked: Option<String>,
}

fn track(bus: &LocalConnection, p: &Player, same: bool, memory: &mut Memory) -> Result<Option<Track>, dbus::Error> {
    let all = player(bus, &p.name).get_all(PLAYER)?;
    let empty = PropMap::new();
    let song = all.get("Metadata").and_then(|m| map(&*m.0)).unwrap_or(empty);
    let title = song.get("xesam:title").and_then(|t| t.0.as_str()).unwrap_or_default().trim().to_string();
    if title.is_empty() {
        return Ok(None);
    }
    let artists: Vec<String> = song.get("xesam:artist").and_then(|a| a.0.as_iter()).into_iter().flatten().flat_map(texts).collect();
    let artist = artists.join(", ");
    let whole = |v: &dyn RefArg| v.as_i64().or_else(|| v.as_u64().map(|v| v as i64)).or_else(|| v.as_f64().map(|v| v as i64));
    let dur = song.get("mpris:length").and_then(|l| whole(&*l.0)).unwrap_or(0).max(0) as f64 / 1e6;
    let id = song.get("mpris:trackid").and_then(|t| t.0.as_str()).unwrap_or_default().to_string();
    let rate = prop_cast::<f64>(&all, "Rate").copied().unwrap_or(1.0);
    let can_seek = prop_cast::<bool>(&all, "CanSeek").copied().unwrap_or(false) && dur > 0.0 && id.starts_with('/');
    let said = prop_cast::<i64>(&all, "Position").copied();

    let old = TRACK.lock().unwrap().clone().filter(|t| same && t.title == title && t.artist == artist);
    if old.is_none() {
        (memory.pace, memory.said) = (Pace::default(), None);
    }
    let stamp = now();
    let old_pos = old.as_ref().map(|t| t.now());
    let was_playing = old.as_ref().is_some_and(|t| t.playing);
    // Some players only say where the song was when it started or was moved. As long as that
    // stays the same, it's counted on here.
    let stuck = said == memory.said && p.playing;
    let pos = match (said, old_pos) {
        (Some(_), Some(old)) if stuck => old,
        (Some(said), _) => {
            let pos = said as f64 / 1e6;
            memory.pace.read(stamp, pos, was_playing);
            pos
        }
        (None, old) => old.unwrap_or(0.0),
    };
    memory.said = said;
    memory.id = id;
    let rate = if (0.2..=4.0).contains(&rate) && rate != 1.0 { rate } else { memory.pace.rate };
    let link = song.get("mpris:artUrl").and_then(|a| a.0.as_str()).unwrap_or_default();
    let art = cover(link, memory);
    let app = p.app.clone();
    Ok(Some(Track { title, artist, app, playing: p.playing, pos, at: Instant::now(), rate, dur, can_seek, art }))
}

/// In [`TICKS`].
fn now() -> i64 {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (at.as_secs_f64() * TICKS) as i64
}

/// A map inside of a value.
fn map(value: &dyn RefArg) -> Option<PropMap> {
    let mut parts = value.as_iter()?;
    let mut out = PropMap::new();
    while let (Some(key), Some(value)) = (parts.next(), parts.next()) {
        out.insert(key.as_str()?.to_string(), dbus::arg::Variant(value.box_clone()));
    }
    Some(out)
}

/// The texts in a value, however deep.
fn texts(value: &dyn RefArg) -> Vec<String> {
    match value.as_str() {
        Some(s) => vec![s.to_string()],
        None => value.as_iter().into_iter().flatten().flat_map(texts).collect(),
    }
}

fn cover(link: &str, memory: &mut Memory) -> Option<Arc<Art>> {
    // Another scale needs other copies of it. A file can change under the same name.
    let path = file(link);
    let changed = path.as_ref().and_then(|p| std::fs::metadata(p).ok()?.modified().ok());
    let changed = changed.and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
    let key = (link.to_string(), fnv(&changed.to_le_bytes()) ^ art::pixels(1000.0) as u64);
    if let Some((_, art)) = memory.cover.as_ref().filter(|c| c.0 == key) {
        return art.clone();
    }
    let bytes = if let Some(path) = path {
        std::fs::read(path).unwrap_or_default()
    } else if let Some((_, data)) = link.strip_prefix("data:").and_then(|d| d.split_once(";base64,")) {
        base64(data)
    } else if link.starts_with("https://") || link.starts_with("http://") {
        let got = GOT.lock().unwrap().clone().filter(|g| g.0 == link);
        match got {
            Some((_, bytes)) => bytes,
            None => {
                if memory.asked.as_deref() != Some(link) {
                    memory.asked = Some(link.into());
                    let link = link.to_string();
                    std::thread::spawn(move || {
                        let bytes = super::net::cover(&link).unwrap_or_default();
                        *GOT.lock().unwrap() = Some((link, bytes));
                    });
                }
                return None;
            }
        }
    } else {
        Vec::new()
    };
    memory.asked = None;
    let art = art::decode(&bytes).map(Arc::new);
    memory.cover = Some((key, art.clone()));
    art
}

/// The path in a `file://` link, or a plain one.
pub fn file(link: &str) -> Option<std::path::PathBuf> {
    let path = link.strip_prefix("file://").unwrap_or(link);
    // With the computer's name before it, or without.
    let path = &path[path.find('/')?..];
    if link.contains("://") && !link.starts_with("file://") {
        return None;
    }
    if !link.starts_with("file://") {
        return link.starts_with('/').then(|| link.into());
    }
    let (mut out, mut rest) = (Vec::new(), path.as_bytes());
    while let [first, tail @ ..] = rest {
        let hex = |b: &[u8]| u8::from_str_radix(std::str::from_utf8(b).ok()?, 16).ok();
        match tail.get(..2).filter(|_| *first == b'%').and_then(hex) {
            Some(b) => (out.push(b), rest = &tail[2..]).0,
            None => (out.push(*first), rest = tail).0,
        }
    }
    Some(String::from_utf8_lossy(&out).into_owned().into())
}

fn base64(text: &str) -> Vec<u8> {
    let (mut out, mut held, mut bits) = (Vec::with_capacity(text.len() * 3 / 4), 0u32, 0);
    for b in text.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        held = held << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_from_links() {
        assert_eq!(file("file:///tmp/a%20b%C3%A9.png"), Some("/tmp/a bé.png".into()));
        assert_eq!(file("file://host/tmp/a"), Some("/tmp/a".into()));
        assert_eq!(file("/tmp/100%"), Some("/tmp/100%".into()));
        assert_eq!(file("https://a.b/c"), None);
        assert_eq!(file("data:image/png;base64,AA/A"), None);
    }

    #[test]
    fn base64_text() {
        assert_eq!(base64("aGVsbG8="), b"hello");
        assert_eq!(base64("aGVs\nbG8h"), b"hello!");
    }
}
