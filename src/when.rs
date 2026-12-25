//! Dates and times.

pub use crate::sys::when::{clock, first_weekday, now};

/// A local date and time.
#[derive(Clone, Copy, Default)]
pub struct Moment {
    /// Year, month, day.
    pub day: (u16, u16, u16),
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub ms: u16,
}

/// `format` in Windows' letters, in the user's language: `ddd d MMM`.
pub fn date(t: &Moment, format: &str) -> String {
    crate::sys::when::date(t, format)
}

pub fn month_days(year: u16, month: u16) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A day's place in the week: 0 is Monday.
pub fn weekday(year: u16, month: u16, day: u16) -> u32 {
    // Sakamoto's method, whose weeks start on Sunday.
    const SHIFT: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = year as u32 - (month < 3) as u32;
    (y + y / 4 - y / 100 + y / 400 + SHIFT[month as usize - 1] + day as u32 + 6) % 7
}

/// A date for [`date`] to write.
pub fn of(day: (u16, u16, u16)) -> Moment {
    Moment { day, ..Default::default() }
}

pub fn span(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

pub fn ago(at: std::time::Instant) -> String {
    match at.elapsed().as_secs() / 60 {
        0 => "now".into(),
        m @ 1..60 => format!("{m}m"),
        m @ 60..1440 => format!("{}h", m / 60),
        m => format!("{}d", m / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months() {
        assert_eq!([month_days(2024, 2), month_days(2026, 2), month_days(1900, 2), month_days(2000, 2)], [29, 28, 28, 29]);
        // Known days: a Friday, a leap day's Thursday, and a Saturday.
        assert_eq!([weekday(2026, 12, 25), weekday(2024, 2, 29), weekday(2000, 1, 1)], [4, 3, 5]);
    }

    #[test]
    fn spans() {
        assert_eq!(span(72.9), "1:12");
        assert_eq!(span(3661.0), "1:01:01");
        assert_eq!(span(-4.0), "0:00");
    }
}
