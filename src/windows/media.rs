//! Windows' own media sessions, followed by events. The thread
//! sleeps until one comes.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::ApplicationModel::AppInfo;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::core::{HSTRING, Result};

use crate::art::{self, Art};
use crate::media::{CHECK, Cmd, GRACE, Pace, TICKS, TRACK, Track, choose, fnv, tidy};

/// `changed` is called after each change of [`TRACK`].
pub fn start(changed: impl Fn() + Send + 'static) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let events = tx.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        if let Err(e) = run(events, rx, changed) {
            crate::log(&format!("media: {e}"));
        }
    });
    tx
}

struct Followed {
    session: Session,
    /// An app can have several, so its name isn't enough to tell them apart.
    number: u32,
    tokens: [Option<i64>; 3],
}

impl Followed {
    fn new(session: Session, number: u32, tx: &Sender<Cmd>) -> Self {
        let (a, b, c) = (tx.clone(), tx.clone(), tx.clone());
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = a.send(Cmd::Song);
                Ok(())
            })),
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = b.send(Cmd::State);
                Ok(())
            })),
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = c.send(Cmd::Time);
                Ok(())
            })),
        ]
        .map(|t| t.ok());
        Self { session, number, tokens }
    }

    fn playing(&self) -> bool {
        self.session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)
    }

    fn title(&self) -> Option<String> {
        Some(self.session.TryGetMediaPropertiesAsync().ok()?.join().ok()?.Title().ok()?.to_string())
    }

    fn id(&self) -> HSTRING {
        self.session.SourceAppUserModelId().unwrap_or_default()
    }
}

impl Drop for Followed {
    fn drop(&mut self) {
        let [a, b, c] = self.tokens;
        a.map(|t| self.session.RemoveMediaPropertiesChanged(t));
        b.map(|t| self.session.RemovePlaybackInfoChanged(t));
        c.map(|t| self.session.RemoveTimelinePropertiesChanged(t));
    }
}

fn run(tx: Sender<Cmd>, rx: Receiver<Cmd>, changed: impl Fn()) -> Result<()> {
    let manager = Manager::RequestAsync()?.join()?;
    let (a, b) = (tx.clone(), tx.clone());
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = a.send(Cmd::Sessions);
        Ok(())
    }))?;
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = b.send(Cmd::Sessions);
        Ok(())
    }))?;

    let mut followed: Vec<Followed> = Vec::new();
    // The app and which of its players are shown, and how that's going.
    let mut last_app = HSTRING::new();
    let (mut shown, mut count) = (0, 0);
    let mut pace = Pace::default();
    // Since when the shown player is stopped while another one plays.
    let mut stopped: Option<Instant> = None;
    let mut cover: Option<(u64, Option<Arc<Art>>)> = None;
    let _ = tx.send(Cmd::Sessions);

    loop {
        let first = match stopped {
            // See to it once the grace is over, if nothing happens before.
            Some(at) => rx.recv_timeout(GRACE.saturating_sub(at.elapsed())).or_else(|e| match e {
                RecvTimeoutError::Timeout => Ok(Cmd::State),
                gone => Err(gone),
            }),
            None if TRACK.lock().unwrap().as_ref().is_some_and(|t| t.playing) => match rx.recv_timeout(CHECK) {
                Err(RecvTimeoutError::Timeout) => Ok(Cmd::Time),
                other => other,
            },
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let Ok(first) = first else { return Ok(()) };
        let (mut sessions, mut song, mut state) = (false, false, false);
        let mut cmd = Some(first);
        let mut events = false;
        while let Some(c) = cmd {
            match c {
                Cmd::Sessions => (sessions, song, events) = (true, true, true),
                Cmd::Song => (song, events) = (true, true),
                Cmd::State => (state, events) = (true, true),
                Cmd::Time => events = true,
                other => {
                    // The one that's shown, which is what the button was pressed for.
                    if let Some(f) = followed.iter().find(|f| f.number == shown) {
                        control(&f.session, other);
                    }
                }
            }
            // A new song is several events at once: read it one time, not for each.
            // The position can wait longer, as it's counted on here meanwhile.
            let wait = Duration::from_millis(if song || state { 25 } else { 500 });
            cmd = if events { rx.recv_timeout(wait).ok() } else { rx.try_recv().ok() };
        }
        if !events {
            continue;
        }
        if sessions {
            followed.clear();
            if let Ok(all) = manager.GetSessions() {
                followed.extend(all.into_iter().map(|s| {
                    count += 1;
                    Followed::new(s, count, &tx)
                }));
            }
            // The one that's shown is a new object now: with the song, or else playing.
            let title = TRACK.lock().unwrap().as_ref().map(|t| t.title.clone());
            let mut own: Vec<_> = followed.iter().filter(|f| f.id() == last_app).collect();
            if own.len() > 1 {
                own.sort_by_key(|f| (f.title() != title, !f.playing()));
            }
            let old = std::mem::replace(&mut shown, own.first().map_or(0, |f| f.number));
            if old == 0 || shown == 0 {
                pace = Pace::default();
            }
        }
        // The one Windows calls current goes first where there's a choice.
        let current = manager.GetCurrentSession().and_then(|s| s.SourceAppUserModelId()).unwrap_or_default();
        followed.sort_by_key(|f| f.id() != current);
        let players: Vec<_> = followed.iter().map(|f| (f.number == shown, f.playing())).collect();
        let handover = !last_app.is_empty()
            && players.iter().any(|p| p.1)
            && !players.contains(&(true, true));
        stopped = if handover { stopped.or_else(|| Some(Instant::now())) } else { None };
        let settled = !handover || stopped.is_some_and(|at| at.elapsed() >= GRACE);
        let Some(f) = choose(&players, settled).map(|i| &followed[i]) else {
            if !settled {
                continue; // Its player went away, perhaps only to load the next page.
            }
            last_app = HSTRING::new();
            shown = 0;
            if TRACK.lock().unwrap().take().is_some() {
                changed();
            }
            continue;
        };
        let app = f.id();
        let same = f.number == shown;
        if !same {
            pace = Pace::default();
        }
        let old = TRACK.lock().unwrap().clone().filter(|_| same);
        // An app that closes mid-read fails here: its going is an event of its own.
        let Ok(track) = read(&f.session, &app, old, song || !same, &mut pace, &mut cover) else {
            continue;
        };
        if settled {
            stopped = None;
        }
        (last_app, shown) = (app, f.number);
        let mut now = TRACK.lock().unwrap();
        if !matches!((&*now, &track), (Some(a), Some(b)) if a.looks_like(b)) {
            *now = track;
            drop(now);
            changed();
        }
    }
}

fn control(session: &Session, cmd: Cmd) {
    // Not waited for: a stuck player must not stop the thread.
    let _ = match cmd {
        Cmd::Toggle => session.TryTogglePlayPauseAsync(),
        Cmd::Next => session.TrySkipNextAsync(),
        Cmd::Prev => session.TrySkipPreviousAsync(),
        Cmd::Seek(to) => session.TryChangePlaybackPositionAsync((to * TICKS) as i64),
        _ => return,
    };
}

fn read(
    session: &Session,
    app: &HSTRING,
    old: Option<Track>,
    song: bool,
    pace: &mut Pace,
    cover: &mut Option<(u64, Option<Arc<Art>>)>,
) -> Result<Option<Track>> {
    let info = session.GetPlaybackInfo()?;
    let playing = info.PlaybackStatus()? == Status::Playing;
    let can_seek = info.Controls().and_then(|c| c.IsPlaybackPositionEnabled()).unwrap_or(false);

    let was_playing = old.as_ref().is_some_and(|t| t.playing);
    let mut fresh = old.is_none();
    let mut track = match old {
        Some(old) if !song => old,
        old => {
            let props = session.TryGetMediaPropertiesAsync()?.join()?;
            let title = props.Title()?.to_string();
            if title.is_empty() {
                return Ok(None);
            }
            let bytes = props.Thumbnail().and_then(|t| super::art::read(&t)).unwrap_or_default();
            // Another scale needs other copies of it.
            let hash = fnv(&bytes) ^ art::pixels(1000.0) as u64;
            if cover.as_ref().is_none_or(|(h, _)| *h != hash) {
                *cover = Some((hash, art::decode(&bytes).map(Arc::new)));
            }
            let art = cover.as_ref().and_then(|c| c.1.clone());
            let artist = props.Artist()?.to_string();
            match old {
                Some(old) if old.title == title && old.artist == artist => Track { art, ..old },
                old => {
                    // The next song: some players tell its name before its position.
                    let pos = old.map_or(0.0, |o| if o.now() < 8.0 { o.now() } else { 0.0 });
                    *pace = Pace::after(pace.stamp);
                    Track {
                    title,
                    artist,
                    app: app_name(app),
                    playing,
                    pos,
                    at: Instant::now(),
                    rate: 1.0,
                    dur: 0.0,
                    can_seek,
                    art,
                    }
                }
            }
        }
    };

    let time = session.GetTimelineProperties()?;
    let stamp = time.LastUpdatedTime()?.UniversalTime;
    track.dur = (time.EndTime()?.Duration - time.StartTime()?.Duration).max(0) as f64 / TICKS;
    fresh |= stamp != pace.stamp;
    // Some players say how fast they play. For others it shows from one position to the next.
    let told = info.PlaybackRate().and_then(|r| r.Value()).ok().filter(|r| playing && (0.2..=4.0).contains(r));
    if fresh {
        let mut pos = (time.Position()?.Duration - time.StartTime()?.Duration) as f64 / TICKS;
        pace.read(stamp, pos, was_playing);
        let rate = told.unwrap_or(pace.rate);
        if playing && stamp > 0 {
            let now = unsafe { GetSystemTimeAsFileTime() };
            let now = ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64;
            pos += ((now - stamp) as f64 / TICKS).max(0.0) * rate;
        }
        track.pos = pos.max(0.0);
    } else {
        // Paused or resumed without a new position: go on from where it was counted to.
        track.pos = track.now();
    }
    track.rate = told.unwrap_or(pace.rate);
    track.at = Instant::now();
    track.playing = playing;
    track.can_seek = can_seek && track.dur > 0.0;
    Ok(Some(track))
}

pub(super) fn app_name(id: &HSTRING) -> String {
    let named = AppInfo::GetFromAppUserModelId(id).and_then(|a| a.DisplayInfo()?.DisplayName());
    match named {
        Ok(name) if !name.is_empty() => name.to_string(),
        _ => tidy(&id.to_string()),
    }
}
