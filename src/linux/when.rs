//! Dates and times, written in the user's language.

use std::ffi::{CStr, CString};
use std::sync::Once;

use crate::when::{Moment, weekday};

pub fn now() -> Moment {
    unsafe {
        let mut now: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_REALTIME, &mut now);
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now.tv_sec, &mut t);
        Moment {
            day: ((t.tm_year + 1900) as u16, t.tm_mon as u16 + 1, t.tm_mday as u16),
            hour: t.tm_hour as u16,
            minute: t.tm_min as u16,
            second: t.tm_sec as u16,
            ms: (now.tv_nsec / 1_000_000) as u16,
        }
    }
}

fn locale() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        libc::setlocale(libc::LC_TIME, c"".as_ptr());
    });
}

fn write(t: &Moment, format: &str) -> String {
    locale();
    let (year, month, day) = t.day;
    let mut out = [0u8; 160];
    let Ok(format) = CString::new(format) else { return String::new() };
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        (tm.tm_year, tm.tm_mon, tm.tm_mday) = (year as i32 - 1900, month as i32 - 1, day as i32);
        (tm.tm_hour, tm.tm_min) = (t.hour as i32, t.minute as i32);
        // Weeks start on Sunday here.
        tm.tm_wday = if month > 0 { (weekday(year, month, day) as i32 + 1) % 7 } else { 0 };
        let n = libc::strftime(out.as_mut_ptr().cast(), out.len(), format.as_ptr(), &tm);
        String::from_utf8_lossy(&out[..n]).into_owned()
    }
}

pub fn clock(t: &Moment) -> String {
    locale();
    let half = unsafe {
        let format = libc::nl_langinfo(libc::T_FMT);
        let format = if format.is_null() { "".into() } else { CStr::from_ptr(format).to_string_lossy() };
        ["%r", "%I", "%l", "%p"].iter().any(|h| format.contains(h))
    };
    if !half {
        return format!("{:02}:{:02}", t.hour, t.minute);
    }
    format!("{}:{:02} {}", (t.hour + 11) % 12 + 1, t.minute, write(t, "%p")).trim_end().into()
}

/// Reads `format`'s letters as Windows does: `ddd d MMM`, with text in quotes.
pub fn date(t: &Moment, format: &str) -> String {
    let (year, month, day) = t.day;
    let mut out = String::new();
    let mut rest = format.chars().peekable();
    while let Some(c) = rest.next() {
        if c == '\'' {
            out.extend(rest.by_ref().take_while(|c| *c != '\''));
            continue;
        }
        let mut n = 1;
        while matches!(c, 'd' | 'M' | 'y') && rest.next_if_eq(&c).is_some() {
            n += 1;
        }
        out += &match (c, n) {
            ('d', 1) => day.to_string(),
            ('d', 2) => format!("{day:02}"),
            ('d', 3) => write(t, "%a"),
            ('d', _) => write(t, "%A"),
            ('M', 1) => month.to_string(),
            ('M', 2) => format!("{month:02}"),
            ('M', 3) => write(t, "%b"),
            ('M', _) => write(t, "%B"),
            ('y', _) => year.to_string(),
            _ => c.to_string(),
        };
    }
    out
}

/// The weekday weeks start on: 0 is Monday.
pub fn first_weekday() -> u32 {
    let set = |name| std::env::var(name).ok().filter(|v: &String| !v.is_empty());
    let locale = set("LC_ALL").or_else(|| set("LC_TIME")).or_else(|| set("LANG")).unwrap_or_default();
    let country = locale.split(['.', '@']).next().and_then(|l| l.split_once('_')).map_or("", |l| l.1);
    // By country, as Unicode's CLDR has it.
    const SUNDAY: &str = "AG AS BD BR BS BT BW BZ CA CO DM DO ET GT GU HK HN ID IL IN JM JP KE KH KR LA MH MM MO MT MX MZ \
        NI NP PA PE PH PK PR PT PY SA SG SV TH TT TW UM US VE VI WS YE ZA ZW";
    const SATURDAY: &str = "AE AF BH DJ DZ EG IQ IR JO KW LY OM QA SD SY";
    let within = |all: &str| all.split_whitespace().any(|c| c == country);
    if within(SUNDAY) {
        6
    } else if within(SATURDAY) {
        5
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_from_windows_letters() {
        let t = Moment { day: (2026, 12, 5), ..Default::default() };
        assert_eq!(date(&t, "yyyy-MM-dd"), "2026-12-05");
        assert_eq!(date(&t, "'Next:' d"), "Next: 5");
        assert!(date(&t, "ddd d MMM").contains(" 5 "));
    }
}
