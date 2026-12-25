//! The days marked on the calendar and why, kept as `2026-12-25=reason` lines in `days.txt`
//! next to the settings. Also the one-line field the reason is typed in.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// Year, month and day: in order, days compare the way they follow each other.
pub type Day = (u16, u16, u16);

#[derive(Default, Clone, PartialEq, Debug)]
pub struct Marks(BTreeMap<Day, String>);

fn file() -> PathBuf {
    crate::settings::dir().join("days.txt")
}

impl Marks {
    pub fn load() -> Self {
        Self::parse(&std::fs::read_to_string(file()).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let line = |l: &str| {
            let (day, reason) = l.split_once('=')?;
            let mut parts = day.trim().splitn(3, '-').map(|p| p.parse::<u16>().ok());
            let day = (parts.next()??, parts.next()??, parts.next()??);
            let real = (1..=12).contains(&day.1) && (1..=crate::when::month_days(day.0, day.1)).contains(&(day.2 as u32));
            real.then(|| (day, reason.trim().to_string()))
        };
        Self(text.lines().filter_map(line).collect())
    }

    fn text(&self) -> String {
        self.0.iter().map(|((y, m, d), reason)| format!("{y:04}-{m:02}-{d:02}={reason}\n")).collect()
    }

    /// Written beside the old file and then put in its place, so that a crash in between
    /// loses nothing.
    pub fn save(&self) {
        // Those drawn for the design aren't anyone's.
        if cfg!(feature = "snapshot") {
            return;
        }
        let (to, new) = (file(), file().with_extension("new"));
        let _ = std::fs::create_dir_all(crate::settings::dir());
        if let Err(e) = std::fs::write(&new, self.text()).and_then(|_| std::fs::rename(&new, &to)) {
            crate::log(&format!("marked days not saved: {e}"));
        }
    }

    pub fn get(&self, day: Day) -> Option<&str> {
        self.0.get(&day).map(String::as_str)
    }

    pub fn set(&mut self, day: Day, reason: String) {
        self.0.insert(day, reason);
    }

    pub fn remove(&mut self, day: Day) {
        self.0.remove(&day);
    }

    /// The first marked day after `day`.
    pub fn next(&self, day: Day) -> Option<(Day, &str)> {
        self.0.range(day..).find(|(d, _)| **d != day).map(|(d, r)| (*d, r.as_str()))
    }
}

/// As long as a reason can be.
const MOST: usize = 80;

pub struct Field {
    text: Vec<char>,
    pub caret: usize,
}

impl Field {
    pub fn new(text: &str) -> Self {
        let text: Vec<char> = text.chars().collect();
        Self { caret: text.len(), text }
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    pub fn before(&self) -> String {
        self.text[..self.caret].iter().collect()
    }

    /// Types or pastes: a line break becomes a space.
    pub fn insert(&mut self, new: &str) {
        for c in new.chars().map(|c| if c == '\n' || c == '\t' { ' ' } else { c }).filter(|c| !c.is_control()) {
            if self.text.len() >= MOST {
                return;
            }
            self.text.insert(self.caret, c);
            self.caret += 1;
        }
    }

    pub fn erase(&mut self) {
        if self.caret > 0 {
            self.caret -= 1;
            self.text.remove(self.caret);
        }
    }

    pub fn delete(&mut self) {
        if self.caret < self.text.len() {
            self.text.remove(self.caret);
        }
    }

    pub fn step(&mut self, by: i32) {
        self.caret = self.caret.saturating_add_signed(by as isize).min(self.text.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_and_read_again() {
        let mut marks = Marks::default();
        marks.set((2026, 12, 31), "Fête = 🎉".into());
        marks.set((2027, 1, 2), String::new());
        assert_eq!(Marks::parse(&marks.text()), marks);
        assert_eq!(Marks::parse("2026-02-30=no\n2026-13-01=no\nwhat\n2026-1=no\n"), Marks::default());
    }

    #[test]
    fn the_next_one() {
        let marks = Marks::parse("2026-12-25=a\n2027-01-02=b");
        assert_eq!(marks.next((2026, 12, 25)), Some(((2027, 1, 2), "b")));
        assert_eq!(marks.next((2026, 12, 1)).unwrap().1, "a");
        assert_eq!(marks.next((2027, 1, 2)), None);
    }

    #[test]
    fn typing() {
        let mut f = Field::new("ab");
        f.step(-1);
        f.insert("é\n\u{8}");
        assert_eq!((f.text(), f.before()), ("aé b".into(), "aé ".into()));
        f.erase();
        f.erase();
        f.delete();
        assert_eq!(f.text(), "a");
        f.step(-9);
        f.erase();
        f.step(9);
        f.delete();
        assert_eq!((f.text(), f.caret), ("a".into(), 1));
        f.insert(&"x".repeat(200));
        assert_eq!(f.text().chars().count(), MOST);
    }
}
