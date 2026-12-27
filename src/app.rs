//! What happens when: the timers, the pointer, the keyboard and the news from the other
//! threads, for the island's window. The window itself is the system's.

use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::time::Instant;

use crate::island::{self, Ask, CANVAS, Island, Page, Peek, View};
use crate::settings::{K, Settings};
use crate::sys::{self, Point, Rect, Window};
use crate::{art, controls, draw, lyrics, media, prefs, sound, toasts, when};

pub const T_CLOCK: usize = 1;
pub const T_BARS: usize = 2;
pub const T_PEEK: usize = 3;
pub const T_ENTER: usize = 4;
pub const T_LEAVE: usize = 5;
pub const T_FULL: usize = 6;
pub const T_LYRICS: usize = 7;
pub const T_PAUSED: usize = 8;
pub const T_HELLO: usize = 9;
pub const T_NEWS: usize = 10;
pub const T_BLINK: usize = 11;

/// News from another thread.
#[derive(Clone, Copy)]
pub enum Wake {
    Track,
    Toasts,
    Lyrics,
    Volume { ours: bool },
    Device,
    /// Who uses the microphone or a camera.
    Eyes,
    /// What plays where.
    Sounds,
    /// Wi-Fi and the other switches.
    Controls,
}

/// What the keyboard does while a reason is typed.
pub enum Typed {
    Left,
    Right,
    Home,
    End,
    Delete,
    Back,
    Enter,
    Escape,
    Text(String),
}

pub struct App {
    pub win: Window,
    pub island: Island,
    media: Sender<media::Cmd>,
    screen: Rect,
    /// Where the button went down on the island, until it moves enough to drag it.
    grab: Option<Point>,
    dragging: bool,
    /// Today's mark, if it has one, is still to be shown.
    remind: bool,
    /// Another app fills the screen: the island is out of the way.
    pub hidden: bool,
    /// The system said so. It doesn't for every app, so the island also looks by itself.
    pub told: bool,
    tracking: bool,
    bars: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app, unless it's already running: the system can call back into the window
/// from inside some of the calls made here.
pub fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Makes the island, and starts following what plays and what's told.
pub fn start(win: Window) -> Result<(), String> {
    let to = win;
    // Before the sound, which knows who listens.
    crate::watch::start(move || to.send(Wake::Eyes));
    let audio = crate::audio::Audio::new(std::sync::Arc::new(move |e| {
        to.send(match e {
            crate::audio::Event::Volume { ours } => Wake::Volume { ours },
            crate::audio::Event::Device => Wake::Device,
        })
    }));
    let (screen, work, scale) = sys::screen();
    let set = Settings::load();
    let scale = scale * set.zoom();
    let painter = draw::Painter::new(CANVAS.0, CANVAS.1, scale).map_err(|e| e.to_string())?;
    art::SCALE.store((scale * 1000.0) as u32, Ordering::Relaxed);
    let mut island = Island::new(painter, set, audio);
    island.work = work;
    island.settle();
    island.power = sys::power();
    island.marks = crate::marks::Marks::load();
    follow(&island.set);
    let media = media::start(move || to.send(Wake::Track));
    toasts::start(move || to.send(Wake::Toasts));
    sound::start(move || to.send(Wake::Sounds));
    controls::start(move || to.send(Wake::Controls));
    let app = App {
        win,
        island,
        media,
        screen,
        grab: None,
        dragging: false,
        remind: true,
        hidden: false,
        told: false,
        tracking: false,
        bars: false,
    };
    APP.with(|a| *a.borrow_mut() = Some(app));
    with(|a| {
        a.read_animations();
        a.arm_clock();
        a.win.timer(T_FULL, Some(1000));
        // Once it's known what plays.
        a.win.timer(T_HELLO, Some(2500));
        a.draw();
    });
    Ok(())
}

pub fn stop() {
    #[cfg(windows)]
    sys::banners::end();
    APP.with(|a| a.borrow_mut().take());
}

/// Hides the island while an app fills the screen, and brings it back after. Also shows
/// what waited for it to be seen.
pub fn step_aside() {
    let changed = with(|a| {
        let hide = a.island.set.on(K::FullScreen) && sys::filled(&a.screen, a.told);
        (hide != a.hidden).then(|| {
            a.set_hidden(hide);
            (a.win, hide)
        })
    });
    if let Some(Some((win, hide))) = changed {
        win.show(!hide);
    }
}

/// The button went down: whether the pointer has to be followed outside the window, too.
pub fn pressed(at: (f32, f32)) -> bool {
    with(|a| {
        a.island.press(at);
        if a.island.grabs() {
            a.grab = sys::cursor();
        }
        a.island.drag.is_some() || a.grab.is_some()
    }) == Some(true)
}

/// The button went up.
pub fn released(at: (f32, f32)) {
    let ask = with(|a| {
        a.grab = None;
        if a.let_go() { None } else { a.island.release(at) }
    });
    match ask {
        Some(Some(Ask::Media(cmd))) => {
            with(|a| a.media.send(cmd));
        }
        Some(Some(Ask::OpenApp(id))) if !id.is_empty() => sys::open_app(id),
        Some(Some(Ask::Link(link))) => sys::open(link),
        Some(Some(Ask::Settings)) => open_settings(),
        Some(Some(Ask::Bluetooth)) => sys::open_bluetooth(),
        Some(Some(Ask::Type)) => sys::take_keyboard(),
        Some(Some(Ask::Typed)) => give_keyboard_back(),
        _ => {}
    }
}

/// A key for the reason that's typed.
pub fn typed(key: Typed) {
    if with(|a| a.typed(key)) == Some(true) {
        give_keyboard_back();
    }
}

fn give_keyboard_back() {
    // Long enough to see the day marked.
    with(|a| a.win.timer(T_LEAVE, Some(1600)));
    sys::give_keyboard_back();
}

/// The keyboard went to another window: what was typed is kept.
pub fn keyboard_left() {
    with(|a| {
        if a.island.typing() {
            a.island.finish_typing(true);
            a.win.timer(T_LEAVE, Some(280));
        }
    });
}

pub fn open_settings() {
    let (screen, _, scale) = sys::screen();
    // All of it has to fit, also on a small screen with everything large.
    let scale = scale.min((screen.bottom - screen.top) as f32 * 0.9 / prefs::SIZE.1);
    if let Err(e) = sys::prefs::open(screen, scale) {
        crate::log(&format!("settings: {e}"));
    }
}

impl App {
    pub fn tell_time(&mut self) {
        self.remind |= self.island.tell_time();
    }

    /// Says once a day, as soon as it can be seen, that today is marked.
    pub fn remind(&mut self) {
        if self.remind && !self.hidden && self.island.view() == View::Pill && self.grab.is_none() {
            self.remind = false;
            if self.island.marked_today() {
                self.peek(Peek::Day);
            }
        }
    }

    /// Says hello, if it's time to and nobody is disturbed.
    fn greet(&mut self) {
        if !self.hidden && self.grab.is_none() && self.island.may_greet() {
            self.island.greet();
            self.after_peek();
        }
    }

    /// Looks whether somebody is at the computer. Its face is awake as long as they are.
    pub fn look_around(&mut self) {
        let here = sys::idle().map(|ms| ms < island::IDLE);
        if self.island.notice(here) {
            self.greet();
        }
    }

    /// The clock only wakes the app as the minute turns.
    pub fn arm_clock(&self) {
        let now = when::now();
        self.win.timer(T_CLOCK, Some(60_050 - now.second as u32 * 1000 - now.ms as u32));
    }

    pub fn read_animations(&mut self) {
        self.island.animate = match self.island.set.get(K::Motion) {
            0 => sys::animations(),
            on => on == 1,
        };
    }

    /// Draws what changed: whether it's still moving.
    pub fn draw(&mut self) -> bool {
        if self.hidden {
            return false;
        }
        let lively = self.island.lively();
        if lively != self.bars {
            self.bars = lively;
            self.win.timer(T_BARS, lively.then_some(50));
            if !lively {
                self.island.still_bars();
                self.island.dirty = true;
            }
        }
        if let Some(area) = self.island.frame() {
            self.win.reach(self.island.reach());
            self.win.present(&self.island.p, self.island.at(), area);
            // Between two lines nothing wakes the app for them.
            self.win.timer(T_LYRICS, self.island.next_beat());
            self.win.timer(T_PAUSED, self.island.stays());
            self.win.timer(T_BLINK, self.island.next_blink());
        }
        if let Some(song) = self.island.missing_lyrics() {
            let to = self.win;
            lyrics::ask(song, move || to.send(Wake::Lyrics));
        }
        self.island.moving()
    }

    pub fn after_peek(&mut self) {
        match self.island.peek_until {
            Some(t) => {
                let left = t.saturating_duration_since(Instant::now()).as_millis() as u32;
                self.win.timer(T_PEEK, Some(left.max(10)));
            }
            None => self.win.timer(T_PEEK, None),
        }
    }

    pub fn peek(&mut self, peek: Peek) {
        self.island.peek(peek);
        self.after_peek();
    }

    /// Whether the pointer really is over the island.
    fn pointed(&self) -> bool {
        let (s, at) = (self.island.p.scale, self.island.at());
        sys::cursor().is_some_and(|p| self.island.covers(((p.x - at.x) as f32 / s, (p.y - at.y) as f32 / s)))
    }

    pub fn on_timer(&mut self, id: usize) {
        match id {
            T_CLOCK => {
                self.arm_clock();
                self.tell_time();
                self.greet();
            }
            T_PAUSED => {
                self.win.timer(T_PAUSED, None);
                self.island.put_away();
            }
            T_HELLO => {
                self.win.timer(T_HELLO, None);
                self.greet();
            }
            T_BLINK => {
                self.win.timer(T_BLINK, None);
                self.island.blink();
            }
            T_NEWS => {
                if self.island.tell_news() && !self.hidden {
                    self.peek(Peek::Song);
                }
                self.win.timer(T_NEWS, self.island.news_wait());
            }
            T_LYRICS => {
                if self.hidden {
                    self.win.timer(T_LYRICS, None);
                    return;
                }
                if let Some(area) = self.island.frame_words() {
                    self.win.present(&self.island.p, self.island.at(), area);
                }
                self.win.timer(T_LYRICS, self.island.next_beat());
            }
            T_BARS => {
                self.island.dance();
                if let Some(area) = self.island.frame_bars() {
                    self.win.present(&self.island.p, self.island.at(), area);
                }
            }
            T_PEEK => {
                self.win.timer(T_PEEK, None);
                self.island.peek_until = None;
                if matches!(self.island.view(), View::Peek(_)) {
                    if self.pointed() {
                        // Being read: ask again in a while.
                        self.win.timer(T_PEEK, Some(700));
                    } else {
                        self.island.show(View::Pill);
                    }
                }
            }
            T_ENTER => {
                self.win.timer(T_ENTER, None);
                let toast = self.island.view() == View::Peek(Peek::Toast);
                if self.pointed() && !toast && self.grab.is_none() && !matches!(self.island.view(), View::Open(_)) {
                    let page = if self.island.track.is_some() { self.island.page } else { self.idle_page() };
                    self.island.show(View::Open(page));
                }
            }
            T_LEAVE => {
                self.win.timer(T_LEAVE, None);
                let held = self.island.drag.is_some() || self.grab.is_some() || self.island.typing();
                if !held && !self.pointed() && matches!(self.island.view(), View::Open(_)) {
                    self.island.show(View::Pill);
                }
            }
            _ => {}
        }
    }

    /// Moves the island with the pointer, once that went far enough not to be a click.
    fn drag(&mut self) {
        let (Some(from), Some(p)) = (self.grab, sys::cursor()) else { return };
        if !self.dragging {
            if (p.x - from.x).abs().max((p.y - from.y).abs()) < 6 {
                return;
            }
            self.dragging = true;
            self.win.timer(T_ENTER, None);
            self.win.timer(T_PEEK, None);
            self.island.peek_until = None;
            self.island.hover(None);
            self.island.show(View::Pill);
        }
        self.island.drag_to(p.x as f32, p.y as f32);
    }

    /// Ends the dragging: whether there was any.
    fn let_go(&mut self) -> bool {
        let was = std::mem::take(&mut self.dragging);
        if was {
            self.island.drop_it();
            self.island.set.save();
            prefs::refresh();
        }
        was
    }

    /// With nothing playing the music page has nothing to say.
    fn idle_page(&self) -> Page {
        let pages = self.island.pages();
        match self.island.page {
            Page::Music if !self.island.inbox.is_empty() && pages.contains(&Page::Inbox) => Page::Inbox,
            Page::Music if pages.contains(&Page::Month) => Page::Month,
            other => other,
        }
    }

    fn set_hidden(&mut self, hidden: bool) {
        if hidden == self.hidden {
            return;
        }
        self.hidden = hidden;
        if hidden {
            self.bars = false;
            self.win.timer(T_BARS, None);
            self.island.show(View::Pill);
        }
        self.island.put_away();
        self.island.settle();
    }

    pub fn move_to_screen(&mut self) {
        let (rect, work, scale) = sys::screen();
        let scale = scale * self.island.set.zoom();
        self.screen = rect;
        self.island.work = work;
        if scale != self.island.p.scale
            && let Ok(p) = draw::Painter::new(CANVAS.0, CANVAS.1, scale)
        {
            // Pictures belong to the painter that made them.
            let (track, inbox) = (self.island.track.take(), std::mem::take(&mut self.island.inbox));
            let sounds = self.island.take_sounds();
            self.island.set_track(None);
            self.island.add_toasts(Vec::new());
            self.island.p = p;
            self.island.set_track(track);
            self.island.add_toasts(inbox.into_iter().rev().collect());
            self.island.set_sounds(sounds);
            // The cover again, at its new size.
            art::SCALE.store((scale * 1000.0) as u32, Ordering::Relaxed);
            let _ = self.media.send(media::Cmd::Sessions);
        }
        self.island.settle();
    }
}

impl App {
    /// A key while a reason is typed: whether that ended it.
    fn typed(&mut self, key: Typed) -> bool {
        if !self.island.typing() {
            return false;
        }
        match key {
            Typed::Enter => {
                self.island.save_typing();
                return true;
            }
            Typed::Escape => {
                self.island.finish_typing(false);
                return true;
            }
            _ => {}
        }
        let Some(field) = self.island.field() else { return false };
        match key {
            Typed::Left => field.step(-1),
            Typed::Right => field.step(1),
            Typed::Home => field.step(-1000),
            Typed::End => field.step(1000),
            Typed::Delete => field.delete(),
            Typed::Back => field.erase(),
            Typed::Text(text) => field.insert(&text),
            Typed::Enter | Typed::Escape => {}
        }
        false
    }

    pub fn wake(&mut self, news: Wake) {
        match news {
            Wake::Track => {
                let track = media::TRACK.lock().unwrap().clone();
                if self.island.set_track(track) && self.island.set.on(K::Songs) && self.island.new_song() {
                    self.peek(Peek::Song);
                }
                self.win.timer(T_NEWS, self.island.news_wait());
            }
            Wake::Toasts => {
                let new = std::mem::take(&mut *toasts::NEW.lock().unwrap());
                if !new.is_empty() && self.island.set.on(K::Toasts) {
                    self.island.add_toasts(new);
                    if self.island.sings() {
                        self.island.ring();
                    } else {
                        self.peek(Peek::Toast);
                    }
                }
            }
            Wake::Lyrics => {
                let answers = std::mem::take(&mut *lyrics::ANSWERS.lock().unwrap());
                for (song, found) in answers {
                    self.island.add_lyrics(song, found);
                }
                self.island.words_first();
            }
            Wake::Volume { ours } => {
                let changed = self.island.audio.refresh();
                if changed && !ours && self.island.set.on(K::Volume) {
                    self.peek(Peek::Volume);
                }
                self.island.dirty |= changed;
            }
            Wake::Eyes => {
                let now = crate::watch::NOW.lock().unwrap().clone();
                // The dot is there either way, but words aren't hidden for more.
                if self.island.watch(now) && !self.island.sings() {
                    self.peek(Peek::Eyes);
                }
            }
            Wake::Sounds => {
                let now = sound::NOW.lock().unwrap().clone();
                self.island.set_sounds(now);
            }
            Wake::Controls => {
                let now = controls::NOW.lock().unwrap().clone();
                self.island.set_controls(now);
            }
            Wake::Device => {
                self.island.audio.reopen();
                self.island.dirty = true;
            }
        }
    }

    /// The pointer moved on the window.
    pub fn pointer(&mut self, at: (f32, f32)) {
        if !self.tracking {
            self.tracking = true;
            // Not for a pointer only passing by.
            if !self.island.set.on(K::Click) {
                self.win.timer(T_ENTER, Some(130));
            }
            self.win.timer(T_LEAVE, None);
        }
        if self.grab.is_some() {
            self.drag();
        } else {
            self.island.hover(Some(at));
        }
    }

    pub fn pointer_left(&mut self) {
        self.tracking = false;
        self.win.timer(T_ENTER, None);
        self.win.timer(T_LEAVE, Some(self.island.patience()));
        self.island.hover(None);
    }

    /// The pointer isn't followed any more, whether or not the button went up.
    #[cfg(windows)]
    pub fn pointer_lost(&mut self) {
        self.island.drag = None;
        self.island.let_app_go();
        self.grab = None;
        self.let_go();
        self.win.timer(T_LEAVE, Some(self.island.patience()));
    }

    pub fn wheel(&mut self, notches: f32) {
        self.island.wheel(notches);
        self.after_peek();
    }

    /// The battery's charge or the plug changed.
    pub fn power_changed(&mut self) {
        let (old, new) = (self.island.power, sys::power());
        if new == old {
            return;
        }
        self.island.power = new;
        self.island.dirty = true;
        if self.island.set.on(K::Power) && new.battery && old.plugged != new.plugged {
            self.peek(Peek::Power);
        }
    }

    /// The part of the screen that's left by the taskbar, or the like, may be another.
    pub fn work_changed(&mut self) {
        if sys::screen().1 != self.island.work && !self.dragging {
            self.move_to_screen();
        }
    }

    /// Opens without being pointed at, so it closes by itself.
    pub fn open_for_a_while(&mut self) {
        self.island.show(View::Open(self.island.page));
        self.win.timer(T_LEAVE, Some(4000));
    }
}

/// Tells what listens for notifications what's wanted.
fn follow(set: &Settings) {
    #[cfg(windows)]
    sys::banners::AWAY.store(set.on(K::Alone), Ordering::Relaxed);
    toasts::ON.store(set.on(K::Toasts), Ordering::Relaxed);
}

/// The settings as they are.
pub fn current() -> Settings {
    with(|a| a.island.set.clone()).unwrap_or_default()
}

/// Changes the settings, keeps them and shows them.
pub fn change(f: impl FnOnce(&mut Settings)) {
    with(|a| {
        let old = a.island.set.clone();
        f(&mut a.island.set);
        let set = a.island.set.clone();
        if set == old {
            return;
        }
        set.save();
        follow(&set);
        if set.zoom() != old.zoom() {
            a.move_to_screen();
        }
        a.read_animations();
        a.island.put(island::Spot::On(set.edge(), set.along));
    });
}
