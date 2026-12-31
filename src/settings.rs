//! The settings, kept as `key=value` lines in a file of the user's.
//! Starting by itself is kept by the system instead.

use std::collections::BTreeMap;

pub use crate::sys::start::dir;

/// A setting. Its number is its place in [`Settings`]' values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum K {
    Floating,
    Size,
    Gap,
    Tint,
    Clock,
    Edge,
    Click,
    FullScreen,
    Toasts,
    Songs,
    Volume,
    Power,
    Inbox,
    Month,
    /// The button in the player, not in the settings window.
    Lyrics,
    /// How much later the lyrics come, for the song that plays: see [`ON_TIME`]. Kept in
    /// [`Timings`].
    Timing,
    /// Only the island shows notifications, not Windows too.
    Alone,
    /// Who uses the microphone and the camera.
    Eyes,
    /// The page with the outputs.
    Sound,
    /// The battery's charge as a number in it.
    Percent,
    /// A hello now and then while nothing plays.
    Hello,
    /// Wi-Fi and the other switches.
    Controls,
    /// Whether things move: as the system says, always or never.
    Motion,
    /// The page for the iPhone.
    Phone,
    /// How often the face does something by itself: never, sometimes, often.
    Tricks,
    /// Not kept in the file.
    Start,
    /// A button, not a setting.
    Center,
    /// Another: the face does its next trick.
    Try,
}

const KEPT: usize = 25;
/// The timing that changes nothing: it counts tenths of a second from here.
pub const ON_TIME: i32 = 150;
/// Name in the file, value at first, and the most it can be.
const ALL: [(K, &str, i32, i32); KEPT] = [
    (K::Floating, "floating", 0, 1),
    (K::Size, "size", 1, 2),
    (K::Gap, "gap", 3, 24),
    (K::Tint, "cover_colors", 1, 1),
    (K::Clock, "clock", 0, 1),
    (K::Edge, "edge", 0, 3),
    (K::Click, "open_on_click", 0, 1),
    (K::FullScreen, "hide_in_full_screen", 1, 1),
    (K::Toasts, "notifications", 1, 1),
    (K::Songs, "song_changes", 1, 1),
    (K::Volume, "volume", 1, 1),
    (K::Power, "charging", 1, 1),
    (K::Inbox, "notifications_page", 1, 1),
    (K::Month, "calendar_page", 1, 1),
    (K::Lyrics, "lyrics", 0, 1),
    (K::Timing, "timing", ON_TIME, 2 * ON_TIME),
    (K::Alone, "hide_windows_popups", 0, 1),
    (K::Eyes, "microphone_and_camera", 1, 1),
    (K::Sound, "sound_page", 1, 1),
    (K::Percent, "battery_percentage", 0, 1),
    (K::Hello, "say_hi", 1, 1),
    (K::Controls, "quick_controls", 1, 1),
    (K::Motion, "animations", 0, 2),
    (K::Phone, "iphone_page", 1, 1),
    (K::Tricks, "eyes_play", 1, 2),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];

    pub fn side(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    values: [i32; KEPT],
    /// Where along its edge the island is: 0 to 1.
    pub along: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { values: ALL.map(|s| s.2), along: 0.5 }
    }
}

impl Settings {
    pub fn get(&self, k: K) -> i32 {
        self.values.get(k as usize).copied().unwrap_or(0)
    }

    pub fn on(&self, k: K) -> bool {
        self.get(k) != 0
    }

    pub fn set(&mut self, k: K, value: i32) {
        if let Some(v) = self.values.get_mut(k as usize) {
            *v = value.clamp(0, ALL[k as usize].3);
        }
    }

    pub fn edge(&self) -> Edge {
        Edge::ALL[self.get(K::Edge) as usize]
    }

    /// How much larger than drawn everything is shown.
    pub fn zoom(&self) -> f32 {
        [0.88, 1.0, 1.18][self.get(K::Size) as usize]
    }

    /// Between the island and the edge: a notch hangs from it.
    pub fn gap(&self) -> f32 {
        if self.on(K::Floating) { self.get(K::Gap) as f32 } else { 0.0 }
    }

    pub fn load() -> Self {
        Self::parse(&std::fs::read_to_string(dir().join("settings.ini")).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let mut set = Self::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let (key, value) = (key.trim(), value.trim());
            if key == "along" {
                set.along = value.parse().ok().filter(|v: &f32| v.is_finite()).unwrap_or(0.5).clamp(0.0, 1.0);
            }
            let number = match value {
                "on" => Some(1),
                "off" => Some(0),
                n => n.parse().ok(),
            };
            if let (Some(s), Some(n)) = (ALL.iter().find(|s| s.1 == key), number) {
                set.set(s.0, n);
            }
        }
        set
    }

    fn text(&self) -> String {
        let line = |s: &(K, &str, i32, i32)| match (s.3, self.get(s.0)) {
            (1, v) => format!("{}={}\n", s.1, if v == 0 { "off" } else { "on" }),
            (_, v) => format!("{}={v}\n", s.1),
        };
        ALL.iter().filter(|s| s.0 != K::Timing).map(line).chain([format!("along={:.4}\n", self.along)]).collect()
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(dir());
        let _ = std::fs::write(dir().join("settings.ini"), self.text());
    }
}

/// The songs whose lyrics come at another time than their source says, as
/// `value<tab>title<tab>artist` lines in `timing.txt`.
#[derive(Default, PartialEq, Debug)]
pub struct Timings(BTreeMap<String, i32>);

impl Timings {
    pub fn load() -> Self {
        Self::parse(&std::fs::read_to_string(dir().join("timing.txt")).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let line = |l: &str| l.split_once('\t').and_then(|(v, song)| Some((song.to_string(), v.parse().ok()?)));
        Self(text.lines().filter_map(line).collect())
    }

    fn text(&self) -> String {
        self.0.iter().map(|(song, v)| format!("{v}\t{song}\n")).collect()
    }

    fn key(title: &str, artist: &str) -> String {
        let plain = |s: &str| s.replace(char::is_control, " ");
        format!("{}\t{}", plain(title), plain(artist))
    }

    pub fn get(&self, title: &str, artist: &str) -> i32 {
        self.0.get(&Self::key(title, artist)).copied().unwrap_or(ON_TIME)
    }

    pub fn set(&mut self, title: &str, artist: &str, value: i32) {
        let key = Self::key(title, artist);
        if value == ON_TIME {
            self.0.remove(&key);
        } else {
            self.0.insert(key, value);
        }
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(dir());
        let _ = std::fs::write(dir().join("timing.txt"), self.text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_its_place() {
        ALL.iter().enumerate().for_each(|(i, s)| assert_eq!(s.0 as usize, i));
    }

    #[test]
    fn timings_are_by_song() {
        let mut all = Timings::default();
        all.set("A\tb", "C", 153);
        all.set("A", "C", 140);
        assert_eq!((all.get("A\tb", "C"), all.get("A", "C"), all.get("A", "D")), (153, 140, ON_TIME));
        assert_eq!(Timings::parse(&all.text()), all);
        all.set("A", "C", ON_TIME);
        assert_eq!(all.0.len(), 1);
    }

    #[test]
    fn saved_and_read_again() {
        let mut set = Settings::default();
        set.set(K::Edge, 3);
        set.set(K::Gap, 99);
        set.set(K::Floating, 1);
        set.set(K::Tint, 0);
        set.along = 0.25;
        assert_eq!(set.get(K::Gap), 24);
        assert_eq!(Settings::parse(&set.text()), set);
        // The first version's file, and nonsense.
        let old = Settings::parse("floating=on\nnotifications=on\nsize=lots\nalong=NaN\nwhat\n");
        assert!(old.on(K::Floating) && old.get(K::Size) == 1 && old.along == 0.5);
    }
}
