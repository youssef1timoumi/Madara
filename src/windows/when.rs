//! Dates and times, written the way Windows is set to.

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{HSTRING, PCWSTR};

use crate::when::Moment;

pub fn now() -> Moment {
    let t = unsafe { GetLocalTime() };
    Moment {
        day: (t.wYear, t.wMonth, t.wDay),
        hour: t.wHour,
        minute: t.wMinute,
        second: t.wSecond,
        ms: t.wMilliseconds,
    }
}

fn system(t: &Moment) -> SYSTEMTIME {
    let (year, month, day) = t.day;
    SYSTEMTIME { wYear: year, wMonth: month, wDay: day, wHour: t.hour, wMinute: t.minute, ..Default::default() }
}

pub fn clock(t: &Moment) -> String {
    let mut buf = [0u16; 40];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&system(t)), PCWSTR::null(), Some(&mut buf)) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

pub fn date(t: &Moment, format: &str) -> String {
    let mut buf = [0u16; 80];
    let format = HSTRING::from(format);
    let flags = ENUM_DATE_FORMATS_FLAGS(0);
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), flags, Some(&system(t)), &format, Some(&mut buf), PCWSTR::null()) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

/// The weekday weeks start on: 0 is Monday.
pub fn first_weekday() -> u32 {
    let mut buf = [0u16; 4];
    unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_IFIRSTDAYOFWEEK, Some(&mut buf)) };
    (buf[0] as u32).wrapping_sub('0' as u32) % 7
}
