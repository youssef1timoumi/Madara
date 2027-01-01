//! Windows' notifications.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use windows::Foundation::Size;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus as Access};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{Interface, Result};

use super::banners;
use crate::toasts::{DENIED, NEW, ON, Toast};

/// How often to see whether anything came in, which takes microseconds (see [`Store`]).
const LOOK: Duration = Duration::from_millis(700);
/// Going through the notifications takes Windows some 100 ms of work, so without news
/// that's only done this often, in case the store was missed.
const ANYWAY: Duration = Duration::from_secs(300);
/// The same when the store can't be read at all.
const BLIND: Duration = Duration::from_secs(5);

pub fn start(arrived: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Err(e) = run(arrived) {
            crate::log(&format!("notifications: {e}"));
            DENIED.store(true, Ordering::Relaxed);
            // Nothing shows them here now.
            banners::keep(false);
        }
    });
}

fn run(arrived: impl Fn()) -> Result<()> {
    let listener = UserNotificationListener::Current()?;
    if listener.RequestAccessAsync()?.join()? != Access::Allowed {
        crate::log("notifications: not allowed in Windows' privacy settings");
        DENIED.store(true, Ordering::Relaxed);
        banners::keep(false);
        while listener.GetAccessStatus()? != Access::Allowed {
            std::thread::sleep(BLIND);
        }
        DENIED.store(false, Ordering::Relaxed);
    }
    let mut store = Store::new();
    let mut seen: Option<HashSet<u32>> = None;
    loop {
        let (on, away) = (ON.load(Ordering::Relaxed), banners::AWAY.load(Ordering::Relaxed));
        banners::keep(on);
        if on {
            let now = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
            let ids: HashSet<u32> = (&now).into_iter().filter_map(|n| n.Id().ok()).collect();
            // Those from before the app started aren't news.
            if let Some(seen) = &seen {
                let fresh: Vec<Toast> = (&now)
                    .into_iter()
                    .filter(|n| n.Id().is_ok_and(|id| !seen.contains(&id)))
                    .filter_map(|n| toast(&n).ok())
                    .collect();
                if !fresh.is_empty() {
                    NEW.lock().unwrap().extend(fresh);
                    arrived();
                }
            }
            seen = Some(ids);
        } else {
            seen = None;
        }
        let listed = Instant::now();
        loop {
            std::thread::sleep(LOOK);
            let late = if store.known() { ANYWAY } else { BLIND };
            let changed = ON.load(Ordering::Relaxed) != on || banners::AWAY.load(Ordering::Relaxed) != away;
            if changed || (on && (store.changed() || listed.elapsed() > late)) {
                break;
            }
        }
    }
}

/// Windows raises the listener's own event for Store apps only, and tells of changes to
/// its notification database's files late or never. But that database (SQLite, in WAL
/// mode) counts its changes at the start of its `-shm` file, for its own readers. Only
/// that counter is read, never locked.
struct Store {
    path: PathBuf,
    file: Option<File>,
    last: Option<[u8; 24]>,
}

impl Store {
    fn new() -> Self {
        let dir = std::env::var_os("LOCALAPPDATA").unwrap_or_default();
        let path = PathBuf::from(dir).join(r"Microsoft\Windows\Notifications\wpndatabase.db-shm");
        let mut store = Self { path, file: None, last: None };
        store.changed();
        store
    }

    fn known(&self) -> bool {
        self.last.is_some()
    }

    fn changed(&mut self) -> bool {
        if self.file.is_none() {
            self.file = File::open(&self.path).ok();
        }
        let mut head = [0; 24];
        let read = self.file.as_mut().map(|f| f.seek(SeekFrom::Start(0)).and_then(|_| f.read_exact(&mut head)));
        if !matches!(read, Some(Ok(()))) {
            // Made anew, perhaps: opened again the next time.
            self.file = None;
            return self.last.take().is_some();
        }
        self.last.replace(head).is_some_and(|last| last != head)
    }
}

fn toast(n: &UserNotification) -> Result<Toast> {
    let binding = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    let mut lines = binding
        .GetTextElements()?
        .into_iter()
        .filter_map(|t| t.Text().ok())
        .map(|t| t.to_string().split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty());
    let info = n.AppInfo().ok();
    let shown = info.as_ref().and_then(|i| i.DisplayInfo().ok());
    let app = shown.as_ref().and_then(|d| d.DisplayName().ok()).unwrap_or_default().to_string();
    let app_id = info.and_then(|i| i.AppUserModelId().ok()).unwrap_or_default().to_string();
    let icon = shown
        .and_then(|d| d.GetLogo(Size { Width: 48.0, Height: 48.0 }).ok())
        .and_then(|logo| logo.cast().ok())
        .and_then(|logo| super::art::read(&logo).ok())
        .and_then(|bytes| crate::art::decode(&bytes))
        // Some apps have none for their notifications, but one in the start menu.
        .or_else(|| (!app_id.is_empty()).then(|| super::art::of_app(&format!("shell:AppsFolder\\{app_id}")))?)
        .map(Arc::new);
    Ok(Toast {
        title: lines.next().unwrap_or_else(|| app.clone()),
        body: lines.collect::<Vec<_>>().join(" · "),
        app_id,
        app,
        icon,
        at: Instant::now(),
        new: true,
    })
}
