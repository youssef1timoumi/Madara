//! What plays, in any app: what the systems' own ways of telling have in common.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::art::Art;
pub use crate::sys::media::start;

#[derive(Clone)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    /// Seconds in, at `at`.
    pub pos: f64,
    pub at: Instant,
    /// How many seconds of the song pass in one: a player can play faster or slower.
    pub rate: f64,
    pub dur: f64,
    pub can_seek: bool,
    pub art: Option<Arc<Art>>,
}

impl Track {
    pub fn now(&self) -> f64 {
        let gone = if self.playing { self.at.elapsed().as_secs_f64() * self.rate } else { 0.0 };
        (self.pos + gone).clamp(0.0, self.dur.max(0.0))
    }
}

impl Track {
    /// Whether nothing one could see differs: the position is where it was expected.
    pub fn looks_like(&self, new: &Track) -> bool {
        let art = |t: &Track| t.art.as_ref().map(Arc::as_ptr);
        self.title == new.title
            && self.artist == new.artist
            && self.app == new.app
            && self.playing == new.playing
            && self.can_seek == new.can_seek
            && (self.dur - new.dur).abs() < 0.5
            // The lyrics show it if it's off by more.
            && (self.now() - new.now()).abs() < 0.12
            && (self.rate - new.rate).abs() < 0.005
            && art(self) == art(new)
    }
}

pub enum Cmd {
    /// Players came or went.
    Sessions,
    /// The song or its cover changed.
    #[cfg(windows)]
    Song,
    /// Playing or paused.
    #[cfg(windows)]
    State,
    /// The position, which some players send all the time.
    #[cfg(windows)]
    Time,
    Toggle,
    Next,
    Prev,
    Seek(f64),
}

pub static TRACK: Mutex<Option<Track>> = Mutex::new(None);

/// In a second.
pub const TICKS: f64 = 1e7;
/// How long the shown player has to be stopped before another one takes its place.
pub const GRACE: Duration = Duration::from_millis(1200);
/// How often the position is read while playing, in case a player forgot to tell.
pub const CHECK: Duration = Duration::from_secs(5);

/// Which of `players` (is it the one shown, is it playing) to show, or `None` to wait.
///
/// The island stays with a player for as long as it plays, whatever else starts. Once it
/// stopped for good (`settled`), another that's playing takes over; without one it stays.
pub fn choose(players: &[(bool, bool)], settled: bool) -> Option<usize> {
    let find = |shown: Option<bool>, playing: bool| {
        players.iter().position(|p| shown.is_none_or(|s| p.0 == s) && (p.1 || !playing))
    };
    if let Some(i) = find(Some(true), true) {
        return Some(i);
    }
    match (find(None, true), find(Some(true), false)) {
        // Between two songs a player is stopped for a moment.
        (Some(_), shown) if !settled => shown,
        (Some(other), _) => Some(other),
        (None, shown) => shown.or(find(None, false)),
    }
}

/// How fast a player's position moves.
pub struct Pace {
    /// When the last position was right, counted in [`TICKS`], and what it was.
    pub stamp: i64,
    pos: f64,
    /// The last speed measured, which counts once the next one agrees: a jump in the song
    /// looks like a speed, too.
    seen: f64,
    pub rate: f64,
}

impl Default for Pace {
    fn default() -> Self {
        Self { stamp: 0, pos: 0.0, seen: 1.0, rate: 1.0 }
    }
}

impl Pace {
    /// For another song, whose first position isn't there yet.
    #[cfg(windows)]
    pub fn after(stamp: i64) -> Self {
        Self { stamp, ..Self::default() }
    }

    pub fn read(&mut self, stamp: i64, pos: f64, playing: bool) {
        let gone = (stamp - self.stamp) as f64 / TICKS;
        if playing && self.stamp > 0 && self.pos > 0.0 && gone > 2.0 {
            let speed = (pos - self.pos) / gone;
            if (0.4..2.5).contains(&speed) {
                if (speed - self.seen).abs() < 0.02 {
                    self.rate = if (speed - 1.0).abs() < 0.02 { 1.0 } else { speed };
                }
                self.seen = speed;
            }
        }
        (self.stamp, self.pos) = (stamp, pos);
    }
}

pub fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3))
}

/// A name out of an id like `Spotify.exe` or `C:\Apps\reiners-music.exe`.
pub fn tidy(id: &str) -> String {
    let id = id.rsplit(['\\', '/']).next().unwrap_or(id);
    let id = id.split('!').next().unwrap_or(id).split('_').next().unwrap_or(id);
    let id = id.strip_suffix(".exe").unwrap_or(id).replace(['-', '.'], " ");
    let mut chars = id.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_ids() {
        assert_eq!(tidy("Spotify.exe"), "Spotify");
        assert_eq!(tidy(r"C:\Apps\reiners-music.exe"), "Reiners music");
        assert_eq!(tidy("Vendor.Player_abc123!App"), "Vendor Player");
        assert_eq!(tidy(""), "");
    }

    #[test]
    fn stays_with_the_first_player() {
        const SHOWN: bool = true;
        const OTHER: bool = false;
        // Another one starts: no change.
        assert_eq!(choose(&[(OTHER, true), (SHOWN, true)], true), Some(1));
        // The shown one stops: it stays for a moment, then the one playing takes over.
        assert_eq!(choose(&[(OTHER, true), (SHOWN, false)], false), Some(1));
        assert_eq!(choose(&[(OTHER, true), (SHOWN, false)], true), Some(0));
        // Nothing else plays, or it's gone.
        assert_eq!(choose(&[(OTHER, false), (SHOWN, false)], true), Some(1));
        assert_eq!(choose(&[(OTHER, true)], false), None);
        assert_eq!(choose(&[(OTHER, false), (OTHER, true)], true), Some(1));
        assert_eq!(choose(&[], true), None);
    }

    #[test]
    fn position_stops_at_the_end_and_when_paused() {
        let at = Instant::now().checked_sub(Duration::from_secs(5)).unwrap();
        let mut t = Track {
            title: String::new(),
            artist: String::new(),
            app: String::new(),
            playing: true,
            pos: 10.0,
            at,
            rate: 1.0,
            dur: 12.0,
            can_seek: true,
            art: None,
        };
        assert_eq!(t.now(), 12.0);
        (t.dur, t.rate) = (100.0, 0.8);
        assert!((t.now() - 14.0).abs() < 0.1);
        t.playing = false;
        assert_eq!(t.now(), 10.0);
    }

    #[test]
    fn speed_shows_from_positions() {
        let mut p = Pace::default();
        let mut at = |s: f64, pos: f64, playing| {
            p.read((s * TICKS) as i64, pos, playing);
            p.rate
        };
        assert_eq!(at(100.0, 1.0, false), 1.0);
        assert_eq!(at(110.0, 9.0, true), 1.0); // Once could be a jump.
        assert!((at(120.0, 17.0, true) - 0.8).abs() < 1e-9);
        assert!((at(130.0, 60.0, true) - 0.8).abs() < 1e-9); // A jump.
        assert!((at(200.0, 60.0, false) - 0.8).abs() < 1e-9); // Was paused.
        at(210.0, 70.05, true);
        assert_eq!(at(220.0, 80.0, true), 1.0);
    }
}
