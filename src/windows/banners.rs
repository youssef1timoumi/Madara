//! Windows' own pop-ups, put away while the island shows the notifications. That's each
//! app's "Show notification banners" in Windows' settings: without it an app's sound still
//! plays, and its notifications still reach the notification center, and so the island.
//! What each app had is kept in a file until it's put back, also after a crash.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// Whether the user wants them away.
pub static AWAY: AtomicBool = AtomicBool::new(false);
static KEPT: Mutex<Option<Banners>> = Mutex::new(None);
static OVER: AtomicBool = AtomicBool::new(false);

const APPS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const BANNER: PCWSTR = w!("ShowBanner");
/// An alarm or a call rings until it's answered on its pop-up: these keep theirs.
const NEEDED: [&str; 2] = ["Microsoft.WindowsAlarms_", "Microsoft.YourPhone_"];

/// Puts them away or back, as the user wants. Apps that are new since are put away too.
pub fn keep(shown_here: bool) {
    let mut kept = KEPT.lock().unwrap();
    if OVER.load(Ordering::Relaxed) {
        return;
    }
    let kept = kept.get_or_insert_with(|| Banners::load(APPS, crate::settings::dir().join("banners.txt")));
    if shown_here && AWAY.load(Ordering::Relaxed) { kept.hide() } else { kept.show() }
}

/// Puts them back for good, as the app ends.
pub fn end() {
    // Nothing to wait for if it's this that crashed.
    let Ok(mut kept) = KEPT.try_lock() else { return };
    OVER.store(true, Ordering::Relaxed);
    if let Some(kept) = kept.as_mut() {
        kept.show();
    }
}

struct Banners {
    apps: &'static str,
    file: PathBuf,
    /// The apps put away, and what each had: nothing, mostly.
    away: Vec<(String, Option<u32>)>,
}

impl Banners {
    fn load(apps: &'static str, file: PathBuf) -> Self {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let line = |l: &str| l.split_once('\t').map(|(had, app)| (app.to_string(), had.parse().ok()));
        Self { apps, away: text.lines().filter_map(line).collect(), file }
    }

    fn save(&self) -> std::io::Result<()> {
        let had = |had: Option<u32>| had.map_or("-".into(), |v| v.to_string());
        let text: String = self.away.iter().map(|(app, v)| format!("{}\t{app}\n", had(*v))).collect();
        std::fs::create_dir_all(self.file.parent().unwrap_or(&self.file))?;
        std::fs::write(&self.file, text)
    }

    /// An app that's put away already is left alone: the user may have turned its pop-ups on
    /// again in Windows' settings.
    fn hide(&mut self) {
        let old = self.away.len();
        for app in apps(self.apps) {
            let had = self.get(&app);
            let skip = had == Some(0) || NEEDED.iter().any(|n| app.starts_with(n));
            if !skip && !self.away.iter().any(|a| a.0 == app) {
                self.away.push((app, had));
            }
        }
        if self.away.len() == old {
            return;
        }
        // Written down first, or a crash would leave them away.
        if let Err(e) = self.save() {
            crate::log(&format!("pop-ups: {e}"));
            self.away.truncate(old);
            return;
        }
        for (app, _) in &self.away[old..] {
            self.set(app, Some(0));
        }
    }

    fn show(&mut self) {
        if self.away.is_empty() {
            return;
        }
        for (app, had) in std::mem::take(&mut self.away) {
            if self.get(&app) == Some(0) {
                self.set(&app, had);
            }
        }
        let _ = std::fs::remove_file(&self.file);
    }

    fn key(&self, app: &str) -> HSTRING {
        HSTRING::from(format!(r"{}\{app}", self.apps))
    }

    fn get(&self, app: &str) -> Option<u32> {
        let (mut value, mut size) = (0u32, 4u32);
        let to = Some((&raw mut value).cast());
        let got = unsafe { RegGetValueW(HKEY_CURRENT_USER, &self.key(app), BANNER, RRF_RT_REG_DWORD, None, to, Some(&mut size)) };
        got.is_ok().then_some(value)
    }

    fn set(&self, app: &str, value: Option<u32>) {
        let done = unsafe {
            match &value {
                Some(v) => RegSetKeyValueW(HKEY_CURRENT_USER, &self.key(app), BANNER, REG_DWORD.0, Some((&raw const *v).cast()), 4),
                None => RegDeleteKeyValueW(HKEY_CURRENT_USER, &self.key(app), BANNER),
            }
        };
        if let Err(e) = done.ok() {
            crate::log(&format!("pop-ups of {app}: {e}"));
        }
    }
}

/// The apps that have notified so far. An app's id can have backslashes, which makes it a key
/// within others; those have no values of their own.
fn apps(root: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut left = vec![String::new()];
    while let Some(app) = left.pop() {
        let path = if app.is_empty() { root.to_string() } else { format!(r"{root}\{app}") };
        let mut key = HKEY::default();
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), None, KEY_READ, &mut key).is_err() {
                continue;
            }
            // A key's name has 255 characters at most.
            let mut name = [0u16; 256];
            for i in 0.. {
                let mut n = name.len() as u32;
                if RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                    break;
                }
                let name = String::from_utf16_lossy(&name[..n as usize]);
                left.push(if app.is_empty() { name } else { format!(r"{app}\{name}") });
            }
            let mut values = 0;
            let _ = RegQueryInfoKeyW(key, None, None, None, None, None, None, Some(&mut values), None, None, None, None);
            let _ = RegCloseKey(key);
            if values > 0 && !app.is_empty() {
                found.push(app);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_away_and_back() {
        const ROOT: &str = r"Software\MadaraTest";
        let clear = || unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(ROOT));
        };
        clear();
        let file = std::env::temp_dir().join("madara-test-banners.txt");
        let _ = std::fs::remove_file(&file);
        let load = || Banners::load(ROOT, file.clone());
        let mut b = load();
        let alarm = "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App";
        let used = |b: &Banners, app: &str| unsafe {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &b.key(app), w!("Used"), REG_DWORD.0, Some((&1u32 as *const u32).cast()), 4);
        };
        for app in ["Chat", r"{1}\Shell\sh.exe", "Quiet", "Loud", "Picked", alarm] {
            used(&b, app);
        }
        b.set("Quiet", Some(0));
        b.set("Loud", Some(1));
        let all = |b: &Banners| ["Chat", r"{1}\Shell\sh.exe", "Quiet", "Loud", "Picked", alarm].map(|a| b.get(a));
        let before = all(&b);
        b.hide();
        assert_eq!(all(&b), [Some(0), Some(0), Some(0), Some(0), Some(0), None]);
        // The keys above an id with backslashes aren't apps.
        assert_eq!((b.away.len(), b.get("{1}")), (4, None));

        // After a crash, with an app that's new, and one the user turned on again.
        let mut b = load();
        b.set("Picked", Some(1));
        used(&b, "New");
        b.hide();
        assert_eq!((b.get("Picked"), b.get("New")), (Some(1), Some(0)));
        let mut b = load();
        b.show();
        assert_eq!(all(&b)[..4], before[..4]);
        assert_eq!((b.get("Picked"), b.get("New"), file.exists()), (Some(1), None, false));
        clear();
    }
}
