//! What the island shows, how it moves from one view to the next, and what a click does.
//! Nothing here touches the window, so every view can be drawn without one.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::art::{self, Art};
use crate::audio::Audio;
use crate::draw::Align::{Center, Left, Right};
use crate::draw::Face::{Regular, Semibold};
use crate::controls::{self, Switches, What};
use crate::draw::{Color, Ink, Painter, Picture, Strip, R, SHADOW, r, white};
use crate::lyrics::{Found, Lyrics, Song};
use crate::marks::{Day, Field, Marks};
use crate::media::Track;
use crate::settings::{Edge, K, ON_TIME, Settings, Timings};
use crate::sound::{Do, order};
use crate::sys::{self, Point, Rect};
use crate::toasts::{self, Toast};
use crate::watch::Use;
use crate::when;

#[path = "sound_page.rs"]
mod sound_page;
use sound_page::SoundPage;
#[path = "controls_page.rs"]
mod controls_page;
#[path = "face.rs"]
mod face;
pub use face::IDLE;
#[path = "news.rs"]
mod news;
#[path = "toast_page.rs"]
mod toast_page;
#[path = "tricks.rs"]
pub mod tricks;
#[path = "phone_page.rs"]
mod phone_page;
pub use phone_page::Do as PhoneDo;

/// The window, large enough for every view and its shadow.
pub const CANVAS: (f32, f32) = (440.0, 454.0);

const WIDE: f32 = 392.0;
const EDGE: f32 = 20.0;
const MUSIC: f32 = 184.0;
/// What the lyrics add to the player, and a word on why there are none.
const LYRICS: f32 = 98.0;
const NO_LYRICS: f32 = 28.0;
/// When they come, under them, and what a press on less or more changes, in tenths of a second.
const TIMING: f32 = 26.0;
const NUDGE: i32 = 1;
/// The longest line at rest.
const LINE: f32 = 330.0;
const LINE_SIZE: f32 = 14.0;
/// What lines are measured at, and written at in the player.
const BASE: f32 = 16.0;
/// How long it takes one line at rest to replace another, in seconds.
const SWAP: f32 = 0.7;
/// Read a little ahead: a word that lights up exactly in time seems late.
const LEAD: f64 = 0.13;
/// How white the words are that were sung, and those that weren't yet.
const LIT: f32 = 0.98;
const DIM: f32 = 0.42;
/// How long a word takes to rise, even a short one.
const RISE: f64 = 0.3;
/// The dots while nobody sings.
const DOTS: f32 = 32.0;
/// The bell at rest, and for how long it rings.
const BELL: f32 = 26.0;
const RINGS: f32 = 5.0;
/// From one line of the lyrics to the next.
const PITCH: f32 = 29.0;
const MONTH: f32 = 230.0;
/// What typing a reason adds to the calendar, and today's reminder to every page.
const TYPING: f32 = 44.0;
const REMINDER: f32 = 36.0;
/// What the dots of a microphone or camera in use add to the pill, and how large they are.
const EYES: f32 = 13.0;
const EYE: f32 = 7.0;
/// What saying by whom adds to every page.
const USED: f32 = 36.0;
/// Marked days.
const RED: Color = Color(1.0, 0.42, 0.38, 1.0);
const LISTENS: Color = Color(1.0, 0.8, 0.2, 1.0);
const WATCHES: Color = Color(1.0, 0.27, 0.23, 1.0);
const GREEN: Color = Color(0.30, 0.86, 0.46, 1.0);
/// Kept in the list.
const KEEP: usize = 50;
/// How much a little bar grows.
const BAR: f32 = 10.0;
/// The pill's thickness with a song, and its cover in it.
const THICK: f32 = 52.0;
const COVER: f32 = 42.0;
/// How near an edge, in unscaled pixels, a dragged island clings to it, and lets go.
const CLING: f32 = 64.0;
const LET_GO: f32 = 96.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    /// On an edge, so far along it (0 to 1).
    On(Edge, f32),
    /// Under the pointer, in screen pixels, while it's dragged.
    Free(f32, f32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Music,
    Inbox,
    Month,
    Sound,
    Phone,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Peek {
    Toast,
    Song,
    Volume,
    Power,
    /// Today is a marked day.
    Day,
    /// An app began to use the microphone or a camera.
    Eyes,
    /// It wakes up and waves.
    Hello,
    /// A file came from the phone.
    File,
    /// The face does something by itself.
    Trick,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Pill,
    Peek(Peek),
    Open(Page),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Toggle,
    Next,
    Prev,
    Seek,
    Volume,
    Mute,
    Page(Page),
    Toast(usize),
    /// Unfolds an app's notifications, or folds them again; puts all of them away.
    Pile(usize),
    AwayPile(usize),
    /// One of those under the card.
    Row(usize),
    /// Puts away the card, or all of the app's that's in the list.
    Dismiss,
    /// The card goes, and what it showed stays in the list.
    Tuck,
    Away(usize),
    Clear,
    Settings,
    Lyrics,
    /// Who made the lyrics.
    Credit,
    /// A line of the lyrics: to there in the song.
    Line(usize),
    /// The lyrics later by so many tenths of a second; none is as their source says.
    Later(i32),
    /// A day of the month that's shown.
    Day(u16),
    /// Months forward or back; none is to today.
    Turn(i32),
    Field,
    Save,
    Remove,
    Reminder,
    MuteMic,
    /// An output, an app on one, and the volume of the picked app.
    Output(usize),
    App(usize),
    AppLevel,
    /// The icons an output can have, and one of them.
    Kinds(usize),
    Kind(usize),
    /// One of the switches, the settings of Bluetooth, and how bright the screen is.
    Switch(What),
    Bluetooth,
    Light,
    /// The phone's code, or back from it.
    Link,
    Unlink,
    Paste,
    Shot,
    /// A file on the shelf.
    File(usize),
    CopyFile(usize),
    DropFile(usize),
}

/// What the window has to do for a click.
pub enum Ask {
    Media(crate::media::Cmd),
    OpenApp(String),
    Settings,
    /// The system's, for Bluetooth.
    Bluetooth,
    /// To a web page.
    Link(String),
    /// Have the keyboard, to type a reason.
    Type,
    /// Give it back.
    Typed,
    /// Something for the link with the phone.
    Phone(PhoneDo),
}

/// Where the song's lyrics are.
#[derive(Clone)]
enum Words {
    Unasked,
    Asked,
    Here(Found),
}

/// Where the words of a line are.
struct Laid {
    x: Vec<f32>,
    w: f32,
    /// Arabic or Hebrew: lit as a whole, from the right.
    back: bool,
}

/// How a word looks at a moment: how far below its place, and how much of it is lit.
struct Pose {
    y: f32,
    part: f32,
}

impl Pose {
    fn at(word: &crate::lyrics::Word, t: f64) -> Self {
        let gone = (t - word.at) as f32;
        let long = (word.end - word.at) as f32;
        let up = (gone / long.max(RISE as f32)).clamp(0.0, 1.0);
        let y = 1.0 - smooth(up) - 1.2 * (up * std::f32::consts::PI).sin();
        Self { y, part: (gone / long.max(0.05)).clamp(0.0, 1.0) }
    }

    /// Where the lit part of a word starts to fade, and over how much.
    fn edge(&self, x: f32, w: f32, k: f32) -> (f32, f32) {
        let soft = (w * 0.35).max(7.0 * k);
        (x - soft + (w + soft) * self.part, soft)
    }
}

/// How a line of the lyrics is written: where, how large, how far the song is, how white
/// what's sung is and what isn't yet, and how far the line has come in.
struct Pen {
    at: (f32, f32),
    size: f32,
    time: f64,
    lit: f32,
    dim: f32,
    entered: f32,
    /// How far it has left, the same way.
    left: f32,
}

fn smooth(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Arrives a little too far, and comes back.
fn bounce(t: f32) -> f32 {
    let left = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.4 * left.powi(3) + 1.4 * left.powi(2)
}

/// What leaves the pill at rest: nothing, or a card that hangs under it.
fn rests(view: View) -> bool {
    matches!(view, View::Pill | View::Peek(Peek::Toast | Peek::File))
}

struct Typing {
    day: Day,
    field: Field,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Power {
    pub battery: bool,
    pub percent: u8,
    pub plugged: bool,
    pub saver: bool,
}

struct Spring {
    at: f32,
    to: f32,
    speed: f32,
}

impl Spring {
    fn new(at: f32) -> Self {
        Self { at, to: at, speed: 0.0 }
    }

    fn step(&mut self, dt: f32) {
        // Growing overshoots a little; shrinking settles without.
        self.pull(dt, 400.0, if self.to > self.at { 30.0 } else { 38.0 });
    }

    fn pull(&mut self, dt: f32, strength: f32, damping: f32) {
        let mut left = dt;
        while left > 0.0 {
            let h = left.min(0.004);
            self.speed += (strength * (self.to - self.at) - damping * self.speed) * h;
            self.at += self.speed * h;
            left -= h;
        }
        if self.still() {
            (self.at, self.speed) = (self.to, 0.0);
        }
    }

    fn still(&self) -> bool {
        (self.at - self.to).abs() < 0.08 && self.speed.abs() < 4.0
    }
}

struct Pictures {
    of: Arc<Art>,
    /// Each with its side in pixels.
    copies: Vec<(u32, Picture)>,
    glow: Option<Picture>,
}

pub struct Island {
    pub p: Painter,
    pub set: Settings,
    pub audio: Audio,
    pub power: Power,
    eyes: Use,
    /// The app that began last to use one of them, and whether that's a camera.
    began: (String, bool),
    pub track: Option<Track>,
    /// Since when the song is paused, until it's put away.
    paused: Option<Instant>,
    /// The song was paused for a while: the pill sleeps as if there were none.
    away: bool,
    news: news::News,
    controls: Option<Switches>,
    /// How far the pill has fallen asleep.
    sleep: f32,
    /// Whether somebody is at the computer, if that's known.
    here: Option<bool>,
    /// How far the face is awake for them.
    woke: f32,
    /// Which picture of a blink it's at.
    lid: usize,
    /// When it said hello last.
    greeted: Option<Instant>,
    pub inbox: Vec<Toast>,
    pub marks: Marks,
    typing: Option<Typing>,
    today: Day,
    /// The month the calendar shows.
    shown: (u16, u16),
    words: Words,
    /// The last songs' lyrics.
    kept: Vec<(Song, Found)>,
    /// The lyrics' place, in unscaled pixels from the first line.
    scroll: Spring,
    /// The lines below the one that's sung follow a little later.
    trail: Spring,
    /// The line at rest beside the cover, the one before it, and how far the one has
    /// replaced the other.
    line: Option<(Arc<Lyrics>, usize)>,
    last: Option<(Arc<Lyrics>, usize)>,
    laid: RefCell<HashMap<(usize, usize), Rc<Laid>>>,
    /// The line drawn last, its first word that wasn't sung yet and its last that had begun.
    front: Option<(usize, usize, usize)>,
    /// That line kept as pixels, as long as only its words change.
    strip: Option<Strip>,
    /// Draw everything but the line that's sung.
    bare: bool,
    /// Since when the lyrics aren't asked for.
    unasked: Instant,
    timings: Timings,
    /// Since when a bell rings beside the lyrics instead of a notification over them, and
    /// whether the notifications weren't looked at since.
    bell: Option<Instant>,
    missed: bool,
    swap: f32,
    /// Its size changes because of a line, so its content keeps to its sides.
    lined: bool,
    icons: Vec<(Arc<Art>, Option<Picture>)>,
    sounds: SoundPage,
    card: toast_page::Card,
    piles: toast_page::Piles,
    /// How far the list in the page is scrolled.
    list: Spring,
    pub doing: tricks::Doing,
    pub phone: phone_page::PhonePage,
    pics: Option<Pictures>,

    view: View,
    from: View,
    /// How far `from` has turned into `view`.
    turn: f32,
    pub page: Page,
    w: Spring,
    h: Spring,
    gap: Spring,
    shadow: Spring,
    round: Spring,
    /// The part of the screen that's free, in pixels.
    pub work: Rect,
    pub spot: Spot,
    /// The window's place, and the island's middle along its edge inside it.
    origin: (f32, f32),
    mid: f32,
    /// How far the window still is from its place, after a jump to another edge.
    glide: (Spring, Spring),
    /// The time as shown.
    time: String,
    clock: Instant,
    pub peek_until: Option<Instant>,
    /// The system's animations are on.
    pub animate: bool,

    pub mouse: Option<(f32, f32)>,
    zones: Vec<(R, Act)>,
    hot: Option<Act>,
    pub drag: Option<Act>,
    seek: f32,
    bars: [f32; 4],
    bars_drawn: [f32; 4],
    /// The pill's cover where the bars dance, without them.
    under: Vec<[u8; 4]>,
    resting: bool,
    beat: f32,
    peak: f32,
    pub dirty: bool,
    drawn: Rect,
}

impl Island {
    pub fn new(p: Painter, set: Settings, audio: Audio) -> Self {
        let spot = Spot::On(set.edge(), set.along);
        let mut me = Self {
            p,
            set,
            audio,
            power: Power::default(),
            eyes: Use::default(),
            began: Default::default(),
            track: None,
            paused: None,
            away: false,
            news: Default::default(),
            controls: None,
            sleep: 1.0,
            here: None,
            woke: 0.0,
            lid: 0,
            greeted: None,
            inbox: Vec::new(),
            marks: Marks::default(),
            typing: None,
            today: (2000, 1, 1),
            shown: (2000, 1),
            words: Words::Unasked,
            kept: Vec::new(),
            scroll: Spring::new(0.0),
            trail: Spring::new(0.0),
            laid: Default::default(),
            front: None,
            strip: None,
            bare: false,
            unasked: Instant::now(),
            timings: Timings::load(),
            bell: None,
            missed: false,
            line: None,
            last: None,
            swap: 1.0,
            lined: false,
            icons: Vec::new(),
            sounds: SoundPage::default(),
            card: Default::default(),
            piles: Default::default(),
            list: Spring::new(0.0),
            doing: Default::default(),
            phone: Default::default(),
            pics: None,
            view: View::Pill,
            from: View::Pill,
            turn: 1.0,
            page: Page::Music,
            w: Spring::new(0.0),
            h: Spring::new(0.0),
            gap: Spring::new(0.0),
            shadow: Spring::new(0.0),
            round: Spring::new(0.0),
            work: Rect { left: 0, top: 0, right: 1920, bottom: 1080 },
            spot,
            origin: (0.0, 0.0),
            mid: CANVAS.0 / 2.0,
            glide: (Spring::new(0.0), Spring::new(0.0)),
            time: String::new(),
            clock: Instant::now(),
            peek_until: None,
            animate: true,
            mouse: None,
            zones: Vec::new(),
            hot: None,
            drag: None,
            seek: 0.0,
            bars: [0.0; 4],
            bars_drawn: [0.0; 4],
            under: Vec::new(),
            resting: false,
            beat: 0.0,
            peak: 0.0,
            dirty: true,
            drawn: Rect::default(),
        };
        me.tell_time();
        me.settle();
        me
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn show(&mut self, view: View) {
        let mut view = view;
        if let View::Open(page) = &mut view {
            if !self.pages().contains(page) {
                *page = Page::Music;
            }
            self.page = *page;
        }
        if view != View::Open(Page::Month) {
            self.finish_typing(true);
        }
        self.sing();
        let closed = !matches!(self.view, View::Open(_));
        let sounds = self.view == View::Open(Page::Sound);
        if let View::Open(page) = &mut view
            && std::mem::take(&mut self.missed)
        {
            // What came meanwhile first, but only this once.
            if closed && self.view != View::Peek(Peek::Day) && self.pages().contains(&Page::Inbox) {
                *page = Page::Inbox;
            }
        }
        if view == View::Open(Page::Music) && view != self.view {
            self.place_lines();
        }
        if view != self.view {
            self.list = Spring::new(0.0);
            self.look_at_page(view);
            // Turning back halfway goes on from there.
            self.turn = if view == self.from { (1.0 - self.turn).clamp(0.0, 1.0) } else { 0.0 };
            (self.from, self.view) = (self.view, view);
            (self.lined, self.swap) = (false, 1.0);
        }
        // What plays is looked at when it's about to be shown, and followed while it is.
        if sounds != (view == View::Open(Page::Sound)) {
            self.sounds.forget();
            order(Do::Watch(!sounds));
        } else if closed && matches!(view, View::Open(_)) && self.set.on(K::Sound) {
            order(Do::Look);
        }
        if closed && matches!(view, View::Open(_)) && self.set.on(K::Controls) {
            controls::order(controls::Do::Look);
        }
        self.retarget();
    }

    /// The size follows the view, and what's in it.
    pub fn retarget(&mut self) {
        let (w, h) = self.size(self.view);
        (self.w.to, self.h.to) = (w, h);
        self.gap.to = self.set.gap();
        self.round.to = self.roundness();
        self.shadow.to = if rests(self.view) { 0.0 } else { 1.0 };
        self.aim_card();
        self.dirty = true;
        if !self.animate {
            self.settle();
        }
    }

    pub fn settle(&mut self) {
        let (w, h) = self.size(self.view);
        self.w = Spring::new(w);
        self.h = Spring::new(h);
        self.gap = Spring::new(self.set.gap());
        self.round = Spring::new(self.roundness());
        self.shadow = Spring::new(if rests(self.view) { 0.0 } else { 1.0 });
        self.settle_cards();
        self.glide = (Spring::new(0.0), Spring::new(0.0));
        self.list = Spring::new(self.list.to);
        (self.turn, self.swap) = (1.0, 1.0);
        self.sleep = self.sleeps() as u8 as f32;
        self.woke = self.up() as u8 as f32;
        self.locate();
        self.dirty = true;
    }

    /// Reads the clock again: whether another day began.
    pub fn tell_time(&mut self) -> bool {
        let now = when::now();
        self.time = when::clock(&now);
        let today = now.day;
        let new = today != self.today;
        if new {
            self.today = today;
            self.shown = (today.0, today.1);
        }
        self.retarget();
        new
    }

    // ---- Lyrics ----

    fn song(&self) -> Option<Song> {
        let t = self.track.as_ref()?;
        Some(Song { title: t.title.clone(), artist: t.artist.clone(), dur: t.dur })
    }

    /// The song whose lyrics have to be looked up now.
    pub fn missing_lyrics(&mut self) -> Option<Song> {
        let on = self.set.on(K::Lyrics) && self.track.as_ref().is_some_and(|t| t.playing || matches!(self.view, View::Open(_)));
        // Its length can come a moment after its name.
        let on = on && self.unasked.elapsed().as_millis() >= 700;
        let song = self.song().filter(|s| on && s.dur > 0.0 && matches!(self.words, Words::Unasked))?;
        self.words = Words::Asked;
        Some(song)
    }

    pub fn add_lyrics(&mut self, song: Song, found: Found) {
        if self.song().is_some_and(|s| s.same(&song)) {
            self.words = Words::Here(found.clone());
            self.place_lines();
            self.sing();
            self.retarget();
        }
        // Without a connection it's asked again the next time.
        if !matches!(found, Found::Offline) {
            self.kept.insert(0, (song, found));
            self.kept.truncate(12);
        }
    }

    fn lyrics(&self) -> Option<&Arc<Lyrics>> {
        match &self.words {
            Words::Here(Found::Lines(lyrics)) => Some(lyrics),
            _ => None,
        }
    }

    fn lines(&self) -> &[crate::lyrics::Line] {
        self.lyrics().map_or(&[], |l| &l.lines)
    }

    /// How much later than their source says the lyrics come.
    fn later(&self) -> f64 {
        (self.set.get(K::Timing) - ON_TIME) as f64 / 10.0
    }

    /// Moves the lyrics of the song that plays, and keeps that for it.
    fn nudge(&mut self, by: i32) {
        let to = if by == 0 { ON_TIME } else { self.set.get(K::Timing) + by };
        self.set.set(K::Timing, to);
        if let Some(t) = &self.track {
            self.timings.set(&t.title, &t.artist, self.set.get(K::Timing));
            self.timings.save();
        }
        self.dirty = true;
    }

    /// Where the song is in its lyrics.
    fn sung(&self) -> f64 {
        self.track.as_ref().map_or(0.0, |t| t.now()) + LEAD - self.later()
    }

    /// The line that's sung: -1 before the first.
    fn line_now(&self) -> i32 {
        let now = self.sung();
        self.lines().partition_point(|l| l.show <= now) as i32 - 1
    }

    fn place_lines(&mut self) {
        self.scroll = Spring::new(self.line_now().max(0) as f32 * PITCH);
        self.trail = Spring::new(self.scroll.at);
    }

    /// In how many milliseconds the lyrics, or the bell, look different.
    pub fn next_beat(&self) -> Option<u32> {
        const FRAME: u32 = 30;
        if self.bell.is_some() && self.view == View::Pill {
            return Some(FRAME);
        }
        let shown = self.set.on(K::Lyrics) && matches!(self.view, View::Pill | View::Open(Page::Music));
        let t = self.track.as_ref().filter(|t| t.playing && shown)?;
        if matches!(self.words, Words::Unasked) {
            return Some(200);
        }
        let (lines, now, i) = (self.lines(), self.sung(), self.line_now());
        let next = lines.get((i + 1) as usize).map(|l| l.show);
        let line = usize::try_from(i).ok().and_then(|i| lines.get(i));
        let wait = match line {
            Some(l) if l.words.is_empty() => {
                // The last dots aren't shown at rest.
                if self.view == View::Pill && next.is_none() {
                    return None;
                }
                return Some(2 * FRAME);
            }
            Some(l) if now >= l.at && now < l.end + 0.3 => return Some(if self.power.saver { 120 } else { FRAME }),
            Some(l) if now < l.at => l.at,
            _ => next?,
        };
        Some((((wait - now) / t.rate.max(0.1) * 1000.0) as u32).clamp(10, 60_000))
    }

    /// Only the lyrics again, when nothing else changed.
    pub fn frame_words(&mut self) -> Option<Rect> {
        let rings = self.bell.is_none_or(|b| b.elapsed().as_secs_f32() < RINGS);
        let line = self.line_at_rest();
        let same = match (&line, &self.line) {
            (Some(a), Some(b)) => Arc::ptr_eq(&a.0, &b.0) && a.1 == b.1,
            (a, b) => a.is_none() && b.is_none(),
        };
        if self.moving() || self.dirty || !same || !rings {
            self.dirty = true;
            return None;
        }
        let b = self.body();
        if let Some(area) = self.light(b) {
            return Some(area);
        }
        self.strip = None;
        let a = match self.view {
            View::Pill => {
                let c = self.pill_cover(b.w, b.h);
                match self.edge() {
                    Some(Edge::Right) => r(b.x, b.y, c.x - 2.0, b.h),
                    _ => r(b.x + c.x + c.w + 2.0, b.y, b.w - c.x - c.w - 2.0, b.h),
                }
            }
            View::Open(Page::Music) => r(b.x, b.y + MUSIC - 18.0, b.w, LYRICS),
            _ => return None,
        };
        let area = self.p.pixels(a);
        self.paint(area, true)?;
        Some(area)
    }

    /// Lights up the words that are sung, where nothing else changes. What the island is
    /// made of is drawn once for each line.
    fn light(&mut self, b: R) -> Option<Rect> {
        let lyrics = self.lyrics()?.clone();
        let new = self.front_now()?;
        let old = self.front.filter(|f| f.0 == new.0)?;
        let laid = self.laid(&lyrics, new.0);
        if self.bell.is_some() || laid.back || laid.x.is_empty() || self.turn < 1.0 {
            return None;
        }
        // The line on the canvas: where it starts, its middle and how large it is.
        let (x, cy, k, lit, dim) = if self.view == View::Pill {
            let line = (lyrics.clone(), new.0);
            let k = self.line_long(&line).1 / BASE;
            (self.line_x(&line, b.w, b.h), b.h / 2.0 - 0.5, k, LIT, DIM)
        } else {
            let k = ((b.w - 2.0 * EDGE) / laid.w.max(1.0)).min(1.0);
            let dim = if self.hot == Some(Act::Line(new.0)) { 0.85 } else { DIM };
            (b.w / 2.0 - laid.w * k / 2.0, MUSIC - 18.0 + LYRICS / 2.0, k, 1.0, dim)
        };
        let (x, cy) = (b.x + x, b.y + cy);
        let anew = self.strip.is_none();
        if anew {
            let area = self.p.pixels(r(x - 3.0, cy - 14.0, laid.w * k + 6.0, 28.0));
            self.p.begin(area).ok()?;
            self.p.sung(&lyrics.lines[new.0].text(), (x, cy), BASE * k, Ink::Flat(1.0));
            self.p.end().ok()?;
            let ink = self.p.copy(area);
            self.bare = true;
            let done = self.paint(area, true);
            self.bare = false;
            done?;
            self.strip = Some(Strip { area, ink, under: self.p.copy(area) });
        }
        let strip = self.strip.as_ref()?;
        let (t, s, words) = (self.sung(), self.p.scale, &lyrics.lines[new.0].words);
        let start = |j: usize| x + laid.x.get(j).copied().unwrap_or(laid.w) * k;
        let mut area = strip.area;
        // All of it when it's new, else from the first word that changes to the last.
        if !anew {
            area.left = ((start(old.1.min(new.1)) * s) as i32).max(area.left);
            area.right = ((start(old.2.max(new.2) + 1) * s).ceil() as i32 + 1).min(area.right);
        }
        let poses: Vec<Pose> = words.iter().map(|w| Pose::at(w, t)).collect();
        self.p.light(strip, (area.left, area.right), |px| {
            let ux = px / s;
            let j = laid.x.partition_point(|at| x + at * k <= ux).saturating_sub(1);
            let (pose, from) = (&poses[j], start(j));
            let shade = match pose.part {
                0.0 => dim,
                1.0 => lit,
                _ => {
                    let (from, soft) = pose.edge(from, start(j + 1) - from, k);
                    lit + (dim - lit) * ((ux - from) / soft).clamp(0.0, 1.0)
                }
            };
            (pose.y * k * s, shade)
        });
        self.front = Some(new);
        (area.left < area.right).then_some(area)
    }

    fn front_now(&self) -> Option<(usize, usize, usize)> {
        let (i, t) = (usize::try_from(self.line_now()).ok()?, self.sung());
        let words = &self.lines().get(i)?.words;
        let first = words.iter().position(|w| t < w.end.max(w.at + RISE)).unwrap_or(words.len());
        Some((i, first, words.partition_point(|w| w.at <= t).saturating_sub(1)))
    }

    /// Where a line starts beside the cover.
    fn line_x(&self, line: &(Arc<Lyrics>, usize), w: f32, h: f32) -> f32 {
        let cover = self.pill_cover(w, h);
        match self.edge() {
            Some(Edge::Right) => cover.x - 11.0 - self.line_long(line).0,
            _ => cover.x + COVER + 11.0,
        }
    }

    /// The line to show at rest. There's none once the last was sung.
    fn line_at_rest(&self) -> Option<(Arc<Lyrics>, usize)> {
        let lyrics = self.lyrics().filter(|_| self.set.on(K::Lyrics) && self.track.as_ref().is_some_and(|t| t.playing))?;
        let i = usize::try_from(self.line_now()).ok()?;
        let over = i + 1 == lyrics.lines.len() && lyrics.lines[i].words.is_empty();
        (!over).then(|| (lyrics.clone(), i))
    }

    /// Keeps what's at rest beside the cover up with the song.
    fn sing(&mut self) {
        let line = self.line_at_rest();
        let same = match (&line, &self.line) {
            (Some(a), Some(b)) => Arc::ptr_eq(&a.0, &b.0) && a.1 == b.1,
            (a, b) => a.is_none() && b.is_none(),
        };
        let quiet = self.bell.is_some_and(|b| b.elapsed().as_secs_f32() >= RINGS);
        if quiet {
            self.bell = None;
        }
        if !same {
            self.last = std::mem::replace(&mut self.line, line);
        }
        if (!same || quiet) && self.view == View::Pill {
            if self.turn >= 1.0 {
                self.lined = true;
                if !same {
                    self.swap = if self.animate { 0.0 } else { 1.0 };
                }
            }
            self.retarget();
        }
    }

    /// Whether a notification only shows its app's icon, as it would hide words. Songs
    /// without lyrics have none, nor do long breaks.
    pub fn sings(&self) -> bool {
        let playing = self.track.as_ref().is_some_and(|t| t.playing);
        self.set.on(K::Lyrics) && playing && words_soon(self.lines(), self.sung())
    }

    pub fn ring(&mut self) {
        if matches!(self.view, View::Open(_)) {
            return;
        }
        (self.bell, self.missed) = (Some(Instant::now()), true);
        self.lined = self.view == View::Pill && self.turn >= 1.0;
        self.retarget();
    }

    fn laid(&self, lyrics: &Arc<Lyrics>, i: usize) -> Rc<Laid> {
        let key = (Arc::as_ptr(lyrics) as usize, i);
        if let Some(laid) = self.laid.borrow().get(&key) {
            return laid.clone();
        }
        let words: Vec<&str> = lyrics.lines[i].words.iter().map(|w| w.text.as_str()).collect();
        let (x, w) = self.p.places(&words, BASE, Semibold).unwrap_or_else(|| (vec![0.0; words.len()], 0.0));
        let back = words.iter().any(|w| w.chars().any(|c| matches!(c as u32, 0x590..0x900 | 0xFB1D..0xFE00 | 0xFE70..0xFEFF)));
        let laid = Rc::new(Laid { x, w, back });
        self.laid.borrow_mut().insert(key, laid.clone());
        laid
    }

    /// How wide a line is at rest, and at which size it fits.
    fn line_long(&self, (lyrics, i): &(Arc<Lyrics>, usize)) -> (f32, f32) {
        if lyrics.lines[*i].words.is_empty() {
            return (DOTS, LINE_SIZE);
        }
        let w = self.laid(lyrics, *i).w * LINE_SIZE / BASE;
        let most = LINE - self.eyes_room().0;
        (w.min(most).ceil() + 1.0, LINE_SIZE * (most / w.max(1.0)).min(1.0))
    }

    /// Each word lights up from its start to its end while it's sung, and rises a little.
    fn write_line(&self, lyrics: &Arc<Lyrics>, i: usize, pen: &Pen) {
        let line = &lyrics.lines[i];
        let ((x, cy), t) = (pen.at, pen.time);
        if line.words.is_empty() {
            return self.dots_for(line.at, line.end, pen);
        }
        let (laid, k) = (self.laid(lyrics, i), pen.size / BASE);
        let (alpha, n) = (self.p.alpha.get(), line.words.len());
        if laid.back {
            let part = ((t - line.at) / (line.end - line.at).max(0.1)).clamp(0.0, 1.0) as f32;
            let (w, e) = (laid.w * k, smooth(pen.entered) * (1.0 - smooth(pen.left)));
            let soft = w * 0.15;
            let from = x + (w + soft) * (1.0 - part);
            let ink = Ink::Sweep { from, to: from - soft, lit: pen.lit, dim: pen.dim };
            self.p.alpha.set(alpha * e);
            let y = 12.0 * (1.0 - bounce(pen.entered)) - 12.0 * smooth(pen.left);
            self.p.sung(&line.text(), (x, cy + y), pen.size, ink);
            self.p.alpha.set(alpha);
            return;
        }
        // Words that look the same are written together.
        let state = |j: usize| match &line.words[j] {
            _ if pen.entered < 1.0 || pen.left > 0.0 => 1,
            w if t < w.at => 2,
            w if t >= w.end.max(w.at + RISE) => 0,
            _ => 1,
        };
        let low = k;
        let mut j = 0;
        while j < n {
            let (word, now) = (&line.words[j], state(j));
            let px = x + laid.x[j] * k;
            if now != 1 {
                let end = (j..n).find(|e| state(*e) != now).unwrap_or(n);
                let text: String = line.words[j..end].iter().map(|w| w.text.as_str()).collect();
                let (shade, y) = if now == 0 { (pen.lit, 0.0) } else { (pen.dim, low) };
                self.p.sung(&text, (px, cy + y), pen.size, Ink::Flat(shade));
                j = end;
                continue;
            }
            let next = laid.x.get(j + 1).copied().unwrap_or(laid.w);
            let w = ((next - laid.x[j]) * k).max(1.0);
            let pose = Pose::at(word, t);
            // One word after the other comes in from below and leaves upwards.
            let after = 0.8 * j as f32 / n as f32;
            let (come, go) = (pen.entered * 1.8 - after, smooth(pen.left * 1.8 - after));
            let y = pose.y * k + 15.0 * (1.0 - bounce(come)) - 13.0 * go;
            let size = 0.7 + 0.3 * bounce(come) - 0.25 * go;
            let ink = match pose.part {
                0.0 => Ink::Flat(pen.dim),
                1.0 => Ink::Flat(pen.lit),
                _ => {
                    let (from, soft) = pose.edge(px, w, k);
                    Ink::Sweep { from, to: from + soft, lit: pen.lit, dim: pen.dim }
                }
            };
            self.p.alpha.set(alpha * smooth(come) * (1.0 - go));
            if (size - 1.0).abs() < 0.004 {
                self.p.sung(&word.text, (px, cy + y), pen.size, ink);
            } else {
                self.p.warped((px + w / 2.0, cy + y), size, 0.0, || self.p.sung(&word.text, (px, cy + y), pen.size, ink));
            }
            j += 1;
        }
        self.p.alpha.set(alpha);
    }

    /// Three dots that fill up until someone sings again.
    fn dots_for(&self, at: f64, end: f64, pen: &Pen) {
        let (t, (x, cy)) = (pen.time, pen.at);
        let (gone, left) = ((t - at) as f32, (end - t) as f32);
        let part = gone / (end - at).max(0.1) as f32;
        let size = smooth(left.max(0.0) / 0.35) * bounce(pen.entered) * (1.0 - smooth(pen.left));
        for i in 0..3 {
            let filled = (part * 3.0 - i as f32).clamp(0.0, 1.0);
            let beat = if (0.0..1.0).contains(&part) { 0.16 * (gone * 2.8 - i as f32 * 0.7).sin() } else { 0.0 };
            let d = (6.0 + 6.0 * beat) * size;
            let shade = pen.dim * 0.7 + (pen.lit - pen.dim * 0.7) * filled;
            self.p.fill(r(x + 5.0 + 11.0 * i as f32 - d / 2.0, cy - d / 2.0, d, d), d / 2.0, white(shade));
        }
    }

    /// How much taller the lyrics make the player.
    fn lyrics_room(&self) -> f32 {
        match (&self.track, &self.words) {
            (Some(t), _) if t.dur <= 0.0 && self.set.on(K::Lyrics) => NO_LYRICS,
            (Some(_), Words::Here(Found::Nothing | Found::Offline)) if self.set.on(K::Lyrics) => NO_LYRICS,
            (Some(_), Words::Here(Found::Lines(_))) if self.set.on(K::Lyrics) => LYRICS + TIMING,
            (Some(_), _) if self.set.on(K::Lyrics) => LYRICS,
            _ => 0.0,
        }
    }

    // ---- Marked days ----

    pub fn typing(&self) -> bool {
        self.typing.is_some()
    }

    pub fn field(&mut self) -> Option<&mut Field> {
        self.dirty = true;
        self.typing.as_mut().map(|t| &mut t.field)
    }

    fn pick_day(&mut self, day: Day) {
        self.finish_typing(true);
        self.shown = (day.0, day.1);
        let field = Field::new(self.marks.get(day).unwrap_or(""));
        self.typing = Some(Typing { day, field });
        self.retarget();
    }

    /// Ends the typing. Unless `keep`, or when nothing was typed, all stays as it was.
    pub fn finish_typing(&mut self, keep: bool) {
        let Some(t) = self.typing.take() else { return };
        let text = t.field.text().trim().to_string();
        if keep && !text.is_empty() && self.marks.get(t.day) != Some(&text) {
            self.mark(t.day, text);
        }
        self.retarget();
    }

    /// Marks the day, also without a reason.
    pub fn save_typing(&mut self) {
        if let Some(t) = self.typing.take() {
            self.mark(t.day, t.field.text().trim().to_string());
        }
        self.retarget();
    }

    fn mark(&mut self, day: Day, reason: String) {
        self.marks.set(day, reason);
        self.marks.save();
    }

    // ---- Who listens and watches ----

    /// Who uses the microphone and the camera now: whether an app only began to.
    pub fn watch(&mut self, now: Use) -> bool {
        let old = std::mem::replace(&mut self.eyes, now);
        let new = |now: &[String], old: &[String]| now.iter().find(|n| !old.contains(n)).cloned();
        let began = match (new(&self.eyes.cam, &old.cam), new(&self.eyes.mic, &old.mic)) {
            (Some(app), _) => Some((app, true)),
            (None, Some(app)) => Some((app, false)),
            _ => None,
        };
        let news = began.is_some() && self.set.on(K::Eyes);
        if let Some(began) = began {
            self.began = began;
        }
        self.lined = self.view == View::Pill && self.turn >= 1.0;
        self.retarget();
        news
    }

    /// Whether the camera and the microphone are in use, as far as that's to be shown.
    fn used(&self) -> (bool, bool) {
        let on = self.set.on(K::Eyes);
        (on && !self.eyes.cam.is_empty(), on && !self.eyes.mic.is_empty())
    }

    fn any_used(&self) -> bool {
        self.used() != (false, false)
    }

    /// How much longer their dots make the pill: at its far end, or on top of an upright one.
    fn eyes_room(&self) -> (f32, f32) {
        match (self.any_used(), self.upright() && !self.talks()) {
            (false, _) => (0.0, 0.0),
            (true, false) => (EYES, 0.0),
            (true, true) => (0.0, EYES),
        }
    }

    /// The dots, red for a camera and yellow for a microphone, which is hollow while muted.
    fn eyes_at(&self, w: f32, h: f32) {
        let (cam, mic) = self.used();
        let n = cam as u8 + mic as u8;
        // Side by side where it's wide and thin.
        let room = self.eyes_room();
        let wide = n.saturating_sub(1) as f32 * 5.5;
        let (cx, cy, row) = match room {
            (0.0, 0.0) => (w / 2.0, h / 2.0, !self.upright()),
            // Above the eyes, in the corner at the screen's edge.
            (0.0, _) if self.edge() == Some(Edge::Right) => (w - 11.0 - wide, 12.0, true),
            (0.0, _) => (11.0 + wide, 12.0, true),
            _ if self.edge() == Some(Edge::Right) => (11.5, h / 2.0, false),
            _ => (w - 11.5, h / 2.0, false),
        };
        let mut at = -wide;
        for (_, color, hollow) in [(cam, WATCHES, false), (mic, LISTENS, self.eyes.muted)].into_iter().filter(|d| d.0) {
            let (x, y) = if row { (cx + at, cy) } else { (cx, cy + at) };
            let a = r(x - EYE / 2.0, y - EYE / 2.0, EYE, EYE);
            if hollow { self.p.outline(a.grow(-0.7), EYE / 2.0 - 0.7, 1.4, color) } else { self.p.fill(a, EYE / 2.0, color) }
            at += 11.0;
        }
    }

    fn mic_icon(&self) -> char {
        if self.eyes.muted { '\u{F781}' } else { '\u{E720}' }
    }

    /// Who uses them, under every page, and a button that mutes the microphone.
    fn used_by(&self, w: f32, h: f32, zones: &mut Vec<(R, Act)>) {
        let a = r(EDGE - 4.0, h - 54.0, w - 2.0 * EDGE + 8.0, 30.0);
        self.p.fill(a, 12.0, white(0.08));
        let (cam, mic) = self.used();
        let mut right = a.x + a.w - 10.0;
        if mic {
            let b = r(a.x + a.w - 70.0, a.y + 4.0, 66.0, 22.0);
            let hot = self.hot == Some(Act::MuteMic);
            self.p.fill(b, 9.0, white(if hot { 0.26 } else { 0.15 }));
            let text = if self.eyes.muted { "Unmute" } else { "Mute" };
            self.p.text(text, r(b.x, b.y - 0.5, b.w, b.h), 12.0, Semibold, Center, white(0.95));
            zones.push((b, Act::MuteMic));
            right = b.x - 8.0;
        }
        let each = (right - a.x - 10.0) / (cam as u8 + mic as u8).max(1) as f32;
        let mut x = a.x + 10.0;
        let all = [(cam, '\u{E722}', WATCHES, &self.eyes.cam), (mic, self.mic_icon(), LISTENS, &self.eyes.mic)];
        for (_, icon, color, apps) in all.into_iter().filter(|u| u.0) {
            self.p.icon(icon, r(x, a.y, 18.0, a.h), 13.0, color);
            self.p.text(&apps.join(", "), r(x + 25.0, a.y - 0.5, each - 31.0, a.h), 12.5, Regular, Left, white(0.94));
            x += each;
        }
    }

    fn peek_eyes(&self, w: f32, h: f32) {
        let (app, camera) = &self.began;
        let muted = !camera && self.eyes.muted;
        let (icon, color) = if *camera { ('\u{E722}', WATCHES) } else { (self.mic_icon(), LISTENS) };
        let a = r(12.0, h / 2.0 - 17.0, 34.0, 34.0);
        self.p.fill(a, 11.0, Color(color.0, color.1, color.2, 0.2));
        self.p.icon(icon, a, 16.0, color);
        let text = match (camera, muted) {
            (true, _) => "is using the camera",
            (false, false) => "is using the microphone",
            (false, true) => "has the microphone, which is muted",
        };
        self.p.text(app, r(58.0, h / 2.0 - 19.0, w - 78.0, 20.0), 13.5, Semibold, Left, white(0.96));
        self.p.text(text, r(58.0, h / 2.0, w - 78.0, 18.0), 12.0, Regular, Left, white(0.66));
    }

    /// What's under every page: how much taller it makes them.
    fn under(&self) -> f32 {
        let reminder = if self.marked_today() { REMINDER } else { 0.0 };
        reminder + if self.any_used() { USED } else { 0.0 }
    }

    pub fn marked_today(&self) -> bool {
        self.marks.get(self.today).is_some()
    }

    fn today_text(&self) -> &str {
        self.marks.get(self.today).filter(|r| !r.is_empty()).unwrap_or("You marked this day")
    }

    /// It needs the clipboard and dropped files, which only Windows has here so far.
    pub fn has_phone(&self) -> bool {
        cfg!(windows) && self.set.on(K::Phone)
    }

    pub fn pages(&self) -> Vec<Page> {
        let mut pages = vec![Page::Music];
        pages.extend(self.set.on(K::Inbox).then_some(Page::Inbox));
        pages.extend(self.set.on(K::Month).then_some(Page::Month));
        pages.extend(self.set.on(K::Sound).then_some(Page::Sound));
        pages.extend(self.has_phone().then_some(Page::Phone));
        pages
    }

    // ---- Where it is ----

    fn edge(&self) -> Option<Edge> {
        match self.spot {
            Spot::On(edge, _) => Some(edge),
            Spot::Free(..) => None,
        }
    }

    /// Finds the window's place for the island's: as near as the screen allows.
    fn locate(&mut self) {
        let (w, h) = (self.p.size.0 as f32, self.p.size.1 as f32);
        let [left, top, right, bottom] =
            [self.work.left, self.work.top, self.work.right, self.work.bottom].map(|v| v as f32);
        let within = |mid: f32, size: f32, from: f32, to: f32| (mid - size / 2.0).min(to - size).max(from).round();
        self.origin = match self.spot {
            Spot::Free(x, y) => ((x - w / 2.0).round(), (y - h / 2.0).round()),
            Spot::On(edge, along) if edge.side() => {
                let mid = top + along * (bottom - top);
                let y = within(mid, h, top, bottom);
                self.mid = (mid - y) / self.p.scale;
                (if edge == Edge::Left { left } else { right - w }, y)
            }
            Spot::On(edge, along) => {
                let mid = left + along * (right - left);
                let x = within(mid, w, left, right);
                self.mid = (mid - x) / self.p.scale;
                (x, if edge == Edge::Top { top } else { bottom - h })
            }
        };
    }

    /// Where the window goes on the screen.
    pub fn at(&self) -> Point {
        Point {
            x: (self.origin.0 + self.glide.0.at).round() as i32,
            y: (self.origin.1 + self.glide.1.at).round() as i32,
        }
    }

    /// The island's middle on the screen, in pixels.
    pub fn middle(&self) -> (f32, f32) {
        let (at, mid) = (self.at(), self.body().mid());
        (at.x as f32 + mid.0 * self.p.scale, at.y as f32 + mid.1 * self.p.scale)
    }

    pub fn put(&mut self, spot: Spot) {
        let old = self.middle();
        let jumps = match (self.spot, spot) {
            (Spot::On(a, x), Spot::On(b, y)) => a != b || (x - y).abs() > 0.1,
            (Spot::Free(..), Spot::Free(..)) => false,
            _ => true,
        };
        self.spot = spot;
        self.locate();
        self.retarget();
        if jumps && self.animate {
            // From where it was, and only then to where it belongs.
            let new = self.middle();
            self.glide.0.at += old.0 - new.0;
            self.glide.1.at += old.1 - new.1;
        }
    }

    /// Follows the pointer: along an edge near one, freely elsewhere.
    pub fn drag_to(&mut self, x: f32, y: f32) {
        let (edge, along, far) = self.nearest(x, y);
        let reach = if self.edge().is_some() { LET_GO } else { CLING };
        self.put(if far < reach * self.p.scale { Spot::On(edge, along) } else { Spot::Free(x, y) });
    }

    /// Lets go: to the nearest edge, which is where it stays from now on.
    pub fn drop_it(&mut self) {
        if let Spot::Free(x, y) = self.spot {
            let (edge, along, _) = self.nearest(x, y);
            self.put(Spot::On(edge, along));
        }
        if let Spot::On(edge, along) = self.spot {
            self.set.set(K::Edge, edge as i32);
            self.set.along = along;
        }
    }

    fn nearest(&self, x: f32, y: f32) -> (Edge, f32, f32) {
        nearest_edge(&self.work, x, y)
    }

    fn size(&self, view: View) -> (f32, f32) {
        match view {
            // A card hangs under the pill, which stays as it is.
            View::Pill | View::Peek(Peek::Toast | Peek::File) => self.pill_size(),
            View::Peek(Peek::Trick) => self.trick_size(),
            View::Peek(Peek::Song) => (300.0, 54.0),
            View::Peek(Peek::Volume) => (232.0, 38.0),
            View::Peek(Peek::Power) => (190.0, 38.0),
            View::Peek(Peek::Day) => (320.0, 58.0),
            View::Peek(Peek::Eyes) => (300.0, 54.0),
            View::Peek(Peek::Hello) => (148.0, 52.0),
            View::Open(page) => {
                let page = match page {
                    Page::Music => MUSIC + self.lyrics_room() + self.controls_room(),
                    Page::Inbox => self.inbox_height(),
                    Page::Month => MONTH + if self.typing.is_some() { TYPING } else { 0.0 },
                    Page::Sound => self.sounds.height(),
                    Page::Phone => self.phone_height(),
                };
                (WIDE, page + self.under())
            }
        }
    }

    fn radius(&self) -> f32 {
        self.round.at.min(self.h.at.min(self.w.at) / 2.0).max(1.0)
    }

    /// How round the corners are: around a cover alone they follow its own.
    fn roundness(&self) -> f32 {
        let (w, h) = self.size(self.view);
        let alone = rests(self.view) && !self.sleeps() && (!self.set.on(K::Clock) || self.talks());
        if alone { 18.0 } else { (w.min(h) / 2.0).min(34.0) }
    }

    /// On a side of the screen the pill stands upright.
    fn upright(&self) -> bool {
        self.edge().is_some_and(Edge::side)
    }

    /// Whether there's a line or a bell beside the cover.
    fn talks(&self) -> bool {
        !self.sleeps() && (self.line.is_some() || self.bell.is_some())
    }

    fn pill_size(&self) -> (f32, f32) {
        let ((w, h), room) = (self.pill_alone(), self.eyes_room());
        (w + room.0, h + room.1)
    }

    /// Without the dots.
    fn pill_alone(&self) -> (f32, f32) {
        let clock = self.set.on(K::Clock);
        let long = self.time.chars().count() as f32 * 7.4;
        if self.talks() {
            let h = if self.upright() && !clock && !self.set.on(K::Floating) { THICK + 8.0 } else { THICK };
            let long = self.line.as_ref().map_or(0.0, |l| 11.0 + self.line_long(l).0 + 7.0);
            let bell = if self.bell.is_some() { BELL } else { 0.0 };
            return (self.cover_side() + COVER + long + bell + 10.0, h);
        }
        match (!self.sleeps(), self.upright()) {
            (false, up) if !clock => face::face_size(up, self.up()),
            // A notch is a little longer than thick, to flow into the edge.
            (true, false) if !clock && !self.set.on(K::Floating) => (THICK + 8.0, THICK),
            (true, true) if !clock && !self.set.on(K::Floating) => (THICK, THICK + 8.0),
            (true, _) if !clock => (THICK, THICK),
            (true, false) => (THICK + 7.0 + long + 12.0, THICK),
            (true, true) => (THICK, THICK + 42.0),
            (false, false) => (long + 30.0, 32.0),
            (false, true) => (40.0, 54.0),
        }
    }

    /// The island grows away from its edge, and along it as far as the screen goes.
    fn body(&self) -> R {
        let (w, h, gap) = (self.w.at, self.h.at, self.gap.at);
        let ends = if self.set.on(K::Floating) { gap.max(3.0) } else { 10.0 };
        let along = |size: f32, room: f32| (self.mid - size / 2.0).min(room - ends - size).max(ends);
        let b = match self.edge() {
            Some(Edge::Top) => r(along(w, CANVAS.0), gap, w, h),
            Some(Edge::Bottom) => r(along(w, CANVAS.0), CANVAS.1 - gap - h, w, h),
            Some(Edge::Left) => r(gap, along(h, CANVAS.1), w, h),
            Some(Edge::Right) => r(CANVAS.0 - gap - w, along(h, CANVAS.1), w, h),
            None => r((CANVAS.0 - w) / 2.0, (CANVAS.1 - h) / 2.0, w, h),
        };
        // At rest its sides fall on whole pixels, which keeps them sharp.
        let snap = |v: f32| (v * self.p.scale).round() / self.p.scale;
        if self.w.still() && self.h.still() { r(snap(b.x), snap(b.y), b.w, b.h) } else { b }
    }

    /// The gap between the island and its edge.
    fn between(&self) -> R {
        let b = self.body();
        match self.edge() {
            Some(Edge::Top) => r(b.x, 0.0, b.w, b.y + 2.0),
            Some(Edge::Bottom) => r(b.x, b.y + b.h - 2.0, b.w, CANVAS.1 - b.y - b.h + 2.0),
            Some(Edge::Left) => r(0.0, b.y, b.x + 2.0, b.h),
            Some(Edge::Right) => r(b.x + b.w - 2.0, b.y, CANVAS.0 - b.x - b.w + 2.0, b.h),
            None => R::default(),
        }
    }

    /// The island's part of the window, with the gap to its edge.
    pub fn covers(&self, at: (f32, f32)) -> bool {
        self.body().has(at) || self.between().has(at) || self.on_card(at)
    }

    /// The pixels of the window the island covers.
    pub fn reach(&self) -> Rect {
        self.p.pixels(self.with_card(self.body()))
    }

    pub fn moving(&self) -> bool {
        self.turn < 1.0 || self.swap < 1.0 || self.stirs() || self.pops() || self.lands() || self.cards_move() || self.tricks() || !self.list.still() || ![&self.w, &self.h, &self.gap, &self.round, &self.shadow, &self.scroll, &self.trail, &self.glide.0, &self.glide.1].iter().all(|s| s.still())
    }

    /// Whether the little bars should be dancing.
    pub fn lively(&self) -> bool {
        let shown = rests(self.view) || matches!(self.view, View::Peek(Peek::Song) | View::Open(Page::Music));
        shown && !self.power.saver && self.track.as_ref().is_some_and(|t| t.playing)
    }

    pub fn dance(&mut self) {
        // Asking the system is most of the work here, and the bars glide between answers anyway.
        self.beat += 1.0;
        if self.beat % 2.0 == 1.0 {
            self.peak = self.audio.peak().sqrt();
        }
        let peak = self.peak;
        for (i, bar) in self.bars.iter_mut().enumerate() {
            let sway = (self.beat * 0.55 * (0.9 + 0.37 * i as f32) + i as f32 * 1.9).sin() * 0.5 + 0.5;
            let to = peak * (0.35 + 0.65 * sway);
            *bar += (to - *bar) * if to > *bar { 0.55 } else { 0.3 };
        }
    }

    pub fn still_bars(&mut self) {
        self.audio.rest();
        self.bars = [0.0; 4];
    }

    #[cfg(feature = "snapshot")]
    pub fn set_bars(&mut self, bars: [f32; 4]) {
        self.bars = bars;
    }

    #[cfg(feature = "snapshot")]
    pub fn demo_lyrics(&mut self, lrc: &str) {
        self.words = Words::Here(Found::Lines(Arc::new(crate::lyrics::demo(lrc))));
    }

    /// Presses what does this, as the pointer would.
    #[cfg(feature = "snapshot")]
    pub fn demo_press(&mut self, act: Act) {
        let (zone, _) = *self.zones.iter().rev().find(|z| z.1 == act).expect("it's shown");
        self.press(zone.mid());
        self.release(zone.mid());
    }

    /// Marks today, without saving it.
    #[cfg(feature = "snapshot")]
    pub fn demo_day(&mut self, reason: &str) {
        self.marks.set(self.today, reason.into());
        self.marks.set((self.today.0 + 1, 1, 9), "Exam".into());
    }

    #[cfg(feature = "snapshot")]
    pub fn demo_typing(&mut self, text: &str) {
        self.typing = Some(Typing { day: (self.today.0, self.today.1, 28), field: Field::new(text) });
    }

    // ---- What happens ----

    pub fn set_track(&mut self, track: Option<Track>) -> bool {
        let new = match (&self.track, &track) {
            // Another player taking over isn't news.
            (Some(a), Some(b)) => a.app == b.app && (a.title != b.title || a.artist != b.artist),
            (None, Some(_)) => true,
            _ => false,
        };
        let fresh = new && track.as_ref().is_some_and(|t| t.playing);
        let art = track.as_ref().and_then(|t| t.art.clone());
        if self.pics.as_ref().map(|p| Arc::as_ptr(&p.of)) != art.as_ref().map(Arc::as_ptr) {
            self.pics = art.map(|of| Pictures {
                copies: of.copies.iter().filter_map(|c| Some((c.0, self.p.bitmap(&c.1, c.0)?))).collect(),
                glow: self.p.bitmap(&of.glow, art::GLOW),
                of,
            });
        }
        let before = self.song();
        // One that was paused already isn't shown first.
        self.away |= self.track.is_none() && self.paused.is_none();
        self.track = track;
        self.watch_pause();
        let now = self.song();
        if let Some(s) = &now {
            self.set.set(K::Timing, self.timings.get(&s.title, &s.artist));
        }
        if !matches!((&before, &now), (Some(a), Some(b)) if a.same(b)) {
            self.unasked = Instant::now();
            self.laid.borrow_mut().clear();
            let kept = now.and_then(|s| self.kept.iter().find(|k| k.0.same(&s)));
            self.words = kept.map_or(Words::Unasked, |k| Words::Here(k.1.clone()));
        }
        self.retarget();
        fresh
    }

    pub fn add_toasts(&mut self, new: Vec<Toast>) {
        for mut toast in new {
            // An app's icon is kept once, however much it tells.
            let alike = |t: &&Toast| t.app_id == toast.app_id && t.app == toast.app;
            let same = |a: &&Arc<Art>| toast.icon.as_ref().is_some_and(|b| a.copies == b.copies);
            if let Some(known) = self.inbox.iter().filter(alike).filter_map(|t| t.icon.as_ref()).find(same).cloned() {
                toast.icon = Some(known);
            }
            self.inbox.insert(0, toast);
        }
        self.inbox.truncate(KEEP);
        self.load_icons();
        self.retarget();
    }

    /// Only pictures still shown stay loaded.
    fn load_icons(&mut self) {
        let shown: Vec<Arc<Art>> = self.inbox.iter().filter_map(|t| t.icon.as_ref()).chain(self.sounds.arts()).cloned().collect();
        self.icons.retain(|(a, _)| shown.iter().any(|s| Arc::ptr_eq(a, s)));
        for art in shown {
            if !self.icons.iter().any(|(a, _)| Arc::ptr_eq(a, &art)) {
                // The last copy is the icons'.
                let bitmap = art.copies.last().and_then(|c| self.p.bitmap(&c.1, c.0));
                self.icons.push((art, bitmap));
            }
        }
    }

    pub fn peek(&mut self, peek: Peek) {
        // Nothing pushes aside what the user opened, or a notification except another.
        let reading = matches!(self.view, View::Peek(Peek::Toast | Peek::Day | Peek::File));
        let busy = matches!(self.view, View::Open(_)) || (reading && !matches!(peek, Peek::Toast | Peek::File));
        self.dirty = true;
        if busy {
            return;
        }
        let secs = match peek {
            Peek::Toast | Peek::File => self.card_time(),
            Peek::Song => 2.6,
            Peek::Volume => 1.4,
            Peek::Power => 2.4,
            Peek::Day => 8.0,
            Peek::Eyes => 3.0,
            Peek::Trick => self.trick_time(),
            Peek::Hello => face::HELLO,
        };
        self.peek_until = Some(Instant::now() + Duration::from_secs_f32(secs));
        self.show(View::Peek(peek));
    }

    pub fn hover(&mut self, at: Option<(f32, f32)>) {
        self.mouse = at;
        if let (Some(at), Some(drag)) = (at, self.drag) {
            self.pull(drag, at);
        }
        let hot = at.and_then(|at| self.zone(at));
        if hot != self.hot {
            self.hot = hot;
            self.dirty = true;
        }
        self.point_at_pile();
        self.fan_card();
    }

    fn zone(&self, at: (f32, f32)) -> Option<Act> {
        self.zones.iter().rev().find(|(z, _)| z.has(at)).map(|z| z.1)
    }

    fn pull(&mut self, act: Act, at: (f32, f32)) {
        if let Act::App(_) = act {
            return self.carry_app(at);
        }
        let x = at.0;
        let Some((zone, _)) = self.zones.iter().find(|z| z.1 == act) else { return };
        let part = ((x - zone.x) / zone.w).clamp(0.0, 1.0);
        match act {
            Act::Seek => self.seek = part,
            Act::Volume => self.audio.set(part),
            Act::AppLevel => self.set_app_level(part),
            Act::Light => self.set_light(part),
            _ => {}
        }
        self.dirty = true;
    }

    pub fn press(&mut self, at: (f32, f32)) {
        self.hover(Some(at));
        if let Some(act @ (Act::Seek | Act::Volume | Act::App(_) | Act::AppLevel | Act::Light)) = self.hot {
            self.drag = Some(act);
            self.hold_app(at);
            self.pull(act, at);
        }
    }

    pub fn release(&mut self, at: (f32, f32)) -> Option<Ask> {
        use crate::media::Cmd;
        self.dirty = true;
        if let Some(drag) = self.drag.take() {
            if let Act::App(i) = drag {
                self.drop_app(i, at);
                return None;
            }
            if drag != Act::Seek {
                return None;
            }
            let track = self.track.as_mut()?;
            let to = self.seek as f64 * track.dur;
            // Shown there at once; the player's own word follows.
            (track.pos, track.at) = (to, Instant::now());
            return Some(Ask::Media(Cmd::Seek(to)));
        }
        match self.view {
            View::Pill | View::Peek(Peek::Song | Peek::Volume | Peek::Power | Peek::Eyes | Peek::Hello | Peek::Trick) => {
                self.show(View::Open(self.page));
                return None;
            }
            View::Peek(Peek::Day) => {
                self.shown = (self.today.0, self.today.1);
                self.show(View::Open(Page::Month));
                return None;
            }
            View::Peek(Peek::Toast | Peek::File) if self.zone(at) == Some(Act::Dismiss) => {
                if self.view == View::Peek(Peek::Toast) {
                    self.put_away_card();
                }
                self.show(View::Pill);
                return None;
            }
            View::Peek(Peek::Toast) if self.zone(at) == Some(Act::Tuck) => {
                self.read_card();
                self.show(View::Pill);
                return None;
            }
            // The pill above the card, or what the card has no room for.
            View::Peek(Peek::Toast) if !matches!(self.zone(at), Some(Act::Toast(_) | Act::Row(_))) => {
                self.show(View::Open(Page::Inbox));
                return None;
            }
            View::Peek(Peek::File) if self.zone(at).is_none() => {
                self.show(View::Open(self.page));
                return None;
            }
            View::Peek(Peek::File) => {
                let open = self.carded();
                self.show(View::Pill);
                return open.map(Ask::Phone);
            }
            View::Peek(Peek::Toast) => {
                let id = self.read_card();
                self.show(View::Pill);
                return Some(Ask::OpenApp(id));
            }
            View::Open(_) => {}
        }
        match self.zone(at)? {
            Act::Toggle => {
                let track = self.track.as_mut()?;
                (track.pos, track.at) = (track.now(), Instant::now());
                track.playing = !track.playing;
                self.watch_pause();
                Some(Ask::Media(Cmd::Toggle))
            }
            Act::Credit => Some(Ask::Link(self.lyrics()?.credit.as_ref()?.1.clone())),
            Act::Lyrics => {
                let on = !self.set.on(K::Lyrics);
                self.set.set(K::Lyrics, on as i32);
                self.set.save();
                // Pressing it again tries again.
                if matches!(self.words, Words::Here(Found::Offline)) {
                    self.words = Words::Unasked;
                }
                self.place_lines();
                self.sing();
                self.retarget();
                None
            }
            Act::Later(by) => {
                self.nudge(by);
                None
            }
            Act::Next => Some(Ask::Media(Cmd::Next)),
            Act::Prev => Some(Ask::Media(Cmd::Prev)),
            Act::Mute => {
                self.audio.toggle_mute();
                None
            }
            Act::Page(page) => {
                self.show(View::Open(page));
                None
            }
            // A press meant for the pile, which was just unfolding under the pointer.
            Act::Toast(i) if self.unfolding(i) => None,
            Act::Toast(i) => self.inbox.get(i).map(|t| Ask::OpenApp(t.app_id.clone())),
            Act::Pile(i) => {
                self.turn_pile(i);
                None
            }
            Act::AwayPile(i) => {
                self.put_away_pile(i);
                None
            }
            Act::Row(_) => None,
            Act::Away(i) => {
                self.put_away_toast(i);
                None
            }
            act @ (Act::Link | Act::Unlink | Act::Paste | Act::Shot | Act::File(_) | Act::CopyFile(_) | Act::DropFile(_)) => {
                self.press_phone(act).map(Ask::Phone)
            }
            Act::Dismiss | Act::Tuck => None,
            Act::Clear => {
                self.inbox.clear();
                self.icons.clear();
                self.retarget();
                None
            }
            Act::Settings => Some(Ask::Settings),
            Act::Bluetooth => Some(Ask::Bluetooth),
            Act::Switch(what) => {
                self.turn_control(what);
                None
            }
            Act::Line(i) => {
                let to = (self.lines().get(i)?.at + self.later()).max(0.0);
                let track = self.track.as_mut()?;
                (track.pos, track.at) = (to, Instant::now());
                Some(Ask::Media(Cmd::Seek(to)))
            }
            Act::Day(day) => {
                let day = (self.shown.0, self.shown.1, day);
                // The same day again puts it away.
                if self.typing.as_ref().is_some_and(|t| t.day == day) {
                    self.finish_typing(true);
                    return Some(Ask::Typed);
                }
                self.pick_day(day);
                Some(Ask::Type)
            }
            Act::Turn(by) => {
                self.finish_typing(true);
                let month = self.shown.0 as i32 * 12 + self.shown.1 as i32 - 1 + by;
                // As far as Windows can write dates.
                let month = month.clamp(1601 * 12, 9999 * 12);
                self.shown = match by {
                    0 => (self.today.0, self.today.1),
                    _ => ((month / 12) as u16, (month % 12 + 1) as u16),
                };
                Some(Ask::Typed)
            }
            Act::Field => Some(Ask::Type),
            Act::Save => {
                self.save_typing();
                Some(Ask::Typed)
            }
            Act::Remove => {
                if let Some(t) = self.typing.take() {
                    self.marks.remove(t.day);
                    self.marks.save();
                }
                self.retarget();
                Some(Ask::Typed)
            }
            Act::Reminder => {
                self.show(View::Open(Page::Month));
                self.pick_day(self.today);
                Some(Ask::Type)
            }
            Act::MuteMic => {
                // Shown at once; what became of it follows.
                self.eyes.muted = !self.eyes.muted;
                self.audio.mute_mic(self.eyes.muted);
                None
            }
            act @ (Act::Output(_) | Act::Kinds(_) | Act::Kind(_)) => {
                self.press_sounds(act);
                None
            }
            Act::Seek | Act::Volume | Act::App(_) | Act::AppLevel => None,
            Act::Light => {
                // What changed meanwhile wasn't shown.
                controls::order(controls::Do::Look);
                None
            }
        }
    }

    /// Whether a press here takes hold of the island itself, not of something in it.
    pub fn grabs(&self) -> bool {
        matches!(self.hot, None | Some(Act::Output(_)))
    }

    /// The wheel turns the pages, or the volume over the pill and the volume's slider.
    pub fn wheel(&mut self, notches: f32) {
        if self.wheel_sounds(notches) || self.wheel_light(notches) || self.wheel_list(notches) {
            return;
        }
        if let Some(Act::Later(_)) = self.hot {
            self.nudge(notches.signum() as i32);
            return;
        }
        if let View::Open(page) = self.view
            && !matches!(self.hot, Some(Act::Volume | Act::Mute))
        {
            let pages = self.pages();
            let i = pages.iter().position(|p| *p == page).unwrap_or(0) as i32;
            let to = (i - notches.signum() as i32).clamp(0, pages.len() as i32 - 1);
            self.show(View::Open(pages[to as usize]));
            return;
        }
        self.audio.set(self.audio.level + notches * 0.02);
        self.peek(Peek::Volume);
    }

    // ---- Drawing ----

    /// Moves everything on and draws it if anything changed: the pixels to show.
    pub fn frame(&mut self) -> Option<Rect> {
        let dt = self.clock.elapsed().as_secs_f32().min(0.033);
        self.clock = Instant::now();
        self.sing();
        if self.view == View::Open(Page::Music) {
            let to = self.line_now().max(0) as f32 * PITCH;
            // After a jump in the song the lines don't race by.
            if !self.animate || (to - self.scroll.at).abs() > 4.0 * PITCH {
                (self.scroll, self.trail) = (Spring::new(to), Spring::new(to));
            }
            (self.scroll.to, self.trail.to) = (to, to);
        }
        let moving = self.moving();
        if !moving && !self.dirty {
            return None;
        }
        if moving {
            let sides = [&mut self.w, &mut self.h, &mut self.gap, &mut self.round, &mut self.shadow];
            for s in sides.into_iter().chain([&mut self.glide.0, &mut self.glide.1]) {
                s.step(dt);
            }
            // A little past their place and back.
            self.scroll.pull(dt, 170.0, 19.0);
            self.trail.pull(dt, 105.0, 14.5);
            self.turn = (self.turn + dt / 0.26).min(1.0);
            self.swap = (self.swap + dt / SWAP).min(1.0);
            let nod = if !self.animate { 1.0 } else { dt / face::NOD } * if self.sleeps() { 1.0 } else { -1.0 };
            self.sleep = (self.sleep + nod).clamp(0.0, 1.0);
            self.rouse(dt);
            self.follow_pointer(dt);
            self.roll(dt);
            self.drop_card(dt);
        }
        self.dirty = false;
        self.strip = None;
        // What this frame covers and what the last one left.
        let new = self.p.pixels(self.with_card(self.body()).grow((SHADOW as f32 + 4.0).max(self.gap.at + 1.0)));
        let old = std::mem::replace(&mut self.drawn, new);
        let area = Rect {
            left: new.left.min(old.left),
            top: new.top.min(old.top),
            right: new.right.max(old.right),
            bottom: new.bottom.max(old.bottom),
        };
        self.paint(area, false)?;
        Some(area)
    }

    /// Only the pill's bars again: all that moves most of the time, so nothing else is
    /// drawn, and nothing at all while they look the same.
    pub fn frame_bars(&mut self) -> Option<Rect> {
        if !self.resting || self.view != View::Pill || self.moving() || self.dirty {
            self.dirty = true;
            return None;
        }
        let near = |a: f32, b: f32| (a - b).abs() * BAR < 0.4;
        if self.bars.iter().zip(&self.bars_drawn).all(|(a, b)| near(*a, *b)) {
            return None;
        }
        self.bars_drawn = self.bars;
        let (area, bars) = self.dance_floor();
        self.p.capsules(area, &bars, white(1.0), &self.under);
        Some(area)
    }

    /// Where the bars are in the pill's cover.
    fn dance_floor(&self) -> (Rect, [R; 4]) {
        let b = self.body();
        let mid = chip(self.pill_cover(b.w, b.h)).mid();
        let mid = (b.x + mid.0, b.y + mid.1);
        (self.p.pixels(r(mid.0 - 9.5, mid.1 - 8.0, 19.0, 16.0)), self.eq_at(mid))
    }

    /// `part` leaves the bars as they are.
    fn paint(&mut self, area: Rect, part: bool) -> Option<()> {
        // Before anything is drawn: a word that ends meanwhile is drawn again the next time.
        self.front = self.front_now();
        let mut zones = Vec::new();
        self.p.begin(area).ok()?;
        let body = self.body();
        // All but invisible: the pointer pushed to the screen's edge still finds the pill.
        self.p.fill(self.between(), 0.0, Color(0.0, 0.0, 0.0, 1.0 / 255.0));
        // It comes out from behind the pill.
        let mut card = Vec::new();
        self.hanging_card(&mut card);
        let glow = self.pics.as_ref().and_then(|p| p.glow.as_ref()).map(|g| (g, self.lit()));
        let glow = glow.filter(|g| g.1 > 0.0 && self.set.on(K::Tint));
        let hangs = self.edge().filter(|_| !self.set.on(K::Floating));
        self.p.body(body, self.radius(), hangs, self.shadow.at.clamp(0.0, 1.0), glow);
        // At rest the bars are painted by themselves, over what's kept of the cover.
        let resting = self.view == View::Pill && !self.card_shows() && !self.moving() && self.lively();
        self.resting = resting;
        self.p.clip(body.grow(-1.0));
        if self.turn < 1.0 && !(rests(self.from) && rests(self.view)) {
            self.view_at(self.from, 1.0 - self.turn * 2.6, &mut Vec::new());
            self.view_at(self.view, (self.turn - 0.3) / 0.7, &mut zones);
        } else {
            self.view_at(self.view, 1.0, &mut zones);
        }
        self.p.unclip();
        self.p.end().ok()?;
        if resting && !part {
            let (floor, bars) = self.dance_floor();
            self.under = self.p.copy(floor);
            self.p.capsules(floor, &bars, white(1.0), &self.under);
        }
        zones.extend(card);
        self.zones = zones;
        // The list moved under the pointer.
        if !self.list.still() || self.cards_move() {
            self.hot = self.mouse.and_then(|at| self.zone(at));
            self.point_at_pile();
        }
        Some(())
    }

    /// How much of the cover's colors shows behind the content.
    fn lit(&self) -> f32 {
        let of = |v| match v {
            View::Open(Page::Music) | View::Peek(Peek::Song) => 0.46,
            v if rests(v) && self.track.is_some() => 0.36 * (1.0 - self.sleep),
            _ => 0.0,
        };
        of(self.from) * (1.0 - self.turn) + of(self.view) * self.turn
    }

    fn view_at(&self, view: View, alpha: f32, zones: &mut Vec<(R, Act)>) {
        if alpha <= 0.0 {
            return;
        }
        let (w, h) = match view {
            View::Pill if self.view == view && self.lined => (self.w.at, self.h.at),
            _ => self.size(view),
        };
        // Its middle on the island's, except that it hangs on the island's own edge.
        let b = self.body();
        let (cx, cy) = (b.x + (b.w - w) / 2.0, b.y + (b.h - h) / 2.0);
        let off = match self.edge() {
            Some(Edge::Top) => (cx, b.y),
            Some(Edge::Bottom) => (cx, b.y + b.h - h),
            Some(Edge::Left) => (b.x, cy),
            Some(Edge::Right) => (b.x + b.w - w, cy),
            None => (cx, cy),
        };
        self.p.alpha.set(alpha.min(1.0));
        self.p.off.set(off);
        match view {
            View::Pill | View::Peek(Peek::Toast | Peek::File) => self.pill(w, h),
            View::Peek(Peek::Song) => self.peek_song(w, h),
            View::Peek(Peek::Volume) => self.peek_volume(w, h),
            View::Peek(Peek::Power) => self.peek_power(w, h),
            View::Peek(Peek::Day) => self.peek_day(w, h),
            View::Peek(Peek::Eyes) => self.peek_eyes(w, h),
            View::Peek(Peek::Hello) => self.peek_hello(w, h),
            View::Peek(Peek::Trick) => self.peek_trick(w, h),
            View::Open(page) => {
                let full = h;
                let h = h - self.under();
                self.header(w, page, zones);
                match page {
                    Page::Music => {
                        self.music(w, zones);
                        self.controls_row(w, MUSIC - 18.0 + self.lyrics_room(), zones);
                    }
                    Page::Inbox => self.inbox(w, h, zones),
                    Page::Month => self.month(w, zones),
                    Page::Sound => self.sound_page(w, zones),
                    Page::Phone => self.phone_page(w, zones),
                }
                if self.marked_today() {
                    self.reminder(w, full, zones);
                }
                if self.any_used() {
                    self.used_by(w, h + USED, zones);
                }
                self.dots(w, full, page, zones);
            }
        }
        for (zone, _) in zones {
            (zone.x, zone.y) = (zone.x + off.0, zone.y + off.1);
        }
        self.p.alpha.set(1.0);
        self.p.off.set((0.0, 0.0));
    }

    fn accent(&self) -> Color {
        let [r, g, b] = self.pics.as_ref().map_or([1.0; 3], |p| p.of.accent);
        Color(r, g, b, 1.0)
    }

    fn cover(&self, a: R, radius: f32) {
        let side = (a.w * self.p.scale).round() as u32;
        let bitmap = self.pics.as_ref().and_then(|p| p.copies.iter().min_by_key(|c| c.0.abs_diff(side)));
        match bitmap {
            Some((_, b)) => self.p.image(b, a, radius),
            None => {
                self.p.fill(a, radius, white(0.12));
                // Out of the bars' way.
                let up = if self.track.as_ref().is_some_and(|t| t.playing) { a.w * 0.15 } else { 0.0 };
                self.p.icon('\u{E8D6}', r(a.x - up, a.y - up, a.w, a.h), a.w * 0.4, white(0.7));
            }
        }
    }

    /// The song's cover with the bars dancing in it.
    fn playing_cover(&self, a: R, radius: f32) {
        self.cover(a, radius);
        if self.track.as_ref().is_some_and(|t| t.playing) {
            // In a corner, so that the picture stays as it is.
            let chip = chip(a);
            self.p.fill(chip, 8.0, Color(0.0, 0.0, 0.0, 0.62));
            if !self.resting {
                self.eq(chip.mid());
            }
        }
    }

    fn eq_at(&self, (cx, cy): (f32, f32)) -> [R; 4] {
        std::array::from_fn(|i| {
            let h = 3.0 + BAR * self.bars[i].clamp(0.0, 1.0);
            r(cx - 8.4 + i as f32 * 4.6, cy - h / 2.0, 3.0, h)
        })
    }

    fn eq(&self, mid: (f32, f32)) {
        for bar in self.eq_at(mid) {
            self.p.fill(bar, bar.w / 2.0, white(1.0));
        }
    }

    /// The cover's place in a pill of this size: alone in the middle, or before the time.
    /// Between the cover and the end of the pill it's at.
    fn cover_side(&self) -> f32 {
        let inset = (THICK - COVER) / 2.0;
        let long = !self.set.on(K::Clock) && !self.set.on(K::Floating) && !self.upright();
        if long { inset + 4.0 } else { inset }
    }

    fn pill_cover(&self, w: f32, h: f32) -> R {
        let side = self.cover_side();
        // At the right edge the lines grow away from it, too.
        let x = if self.edge() == Some(Edge::Right) { w - side - COVER } else { side };
        let top = self.eyes_room().1;
        let y = if self.set.on(K::Clock) { (THICK - COVER) / 2.0 } else { (h - top - COVER) / 2.0 };
        r(x, top + y, COVER, COVER)
    }

    /// The line that's sung, coming from below while the one before leaves upwards, and the
    /// bell at the far end.
    fn pill_line(&self, w: f32, h: f32) {
        let right = self.edge() == Some(Edge::Right);
        let alpha = self.p.alpha.get();
        let write = |line: &(Arc<Lyrics>, usize), time: f64, left: f32, entered: f32| {
            let size = self.line_long(line).1;
            let at = (self.line_x(line, w, h), h / 2.0 - 0.5);
            self.write_line(&line.0, line.1, &Pen { at, size, time, lit: LIT, dim: DIM, entered, left });
        };
        // A longer line that leaves doesn't run under the bell.
        let eyes = self.eyes_room().0;
        let bell = if self.bell.is_some() { BELL + 8.0 } else { 0.0 } + eyes;
        self.p.clip(r(if right { bell } else { 0.0 }, 0.0, (w - bell).max(0.0), h));
        if let Some(last) = self.last.as_ref().filter(|_| self.swap < 0.6) {
            write(last, f64::MAX, self.swap / 0.6, 1.0);
        }
        if let Some(line) = self.line.as_ref().filter(|_| !self.bare) {
            // Behind the one that leaves.
            write(line, self.sung(), 0.0, (self.swap - 0.18) / 0.82);
        }
        self.p.unclip();
        if let Some(since) = self.bell {
            let t = since.elapsed().as_secs_f32();
            let x = if right { 10.0 + eyes } else { w - 10.0 - BELL + 4.0 - eyes };
            let a = r(x, h / 2.0 - 11.0, 22.0, 22.0);
            // It swings from its top: twice, and once more to be sure.
            let swing = t % 1.7;
            let turn = 20.0 * (swing * 19.0).sin() * (-2.6 * swing).exp();
            let shown = smooth(t / 0.25) * smooth((RINGS - t) / 0.25);
            self.p.alpha.set(alpha * shown);
            self.p.warped((a.x + 11.0, a.y + 2.0), 0.6 + 0.4 * shown, turn, || match self.inbox.first() {
                Some(t) => self.app_icon(t.icon.as_ref(), &t.app, a),
                None => self.p.icon('\u{EA8F}', a, 15.0, Color(1.0, 0.8, 0.32, 1.0)),
            });
            self.p.alpha.set(alpha);
        }
    }

    fn pill(&self, w: f32, h: f32) {
        let ink = white(0.96);
        let start = if !self.sleeps() {
            self.arrive(self.pill_cover(w, h), 13.0);
            self.mark_at(self.pill_cover(w, h));
            THICK - 3.0
        } else {
            0.0
        };
        if !self.sleeps() {
            self.pill_line(w, h);
        }
        self.eyes_at(w, h);
        let (w, h, top) = (w - self.eyes_room().0, h - self.eyes_room().1, self.eyes_room().1);
        let off = self.p.off.get();
        self.p.off.set((off.0, off.1 + top));
        self.doze(w, h);
        self.p.off.set(off);
        if !self.set.on(K::Clock) || self.talks() {
            return;
        }
        if self.upright() {
            // Hours over minutes.
            let digits = |part: &str| part.chars().filter(char::is_ascii_digit).collect::<String>();
            let (hours, minutes) = self.time.split_once([':', '.']).unwrap_or((&self.time, ""));
            let y = top + start + (h - start) / 2.0 - 18.0;
            self.p.text(&digits(hours), r(0.0, y, w, 18.0), 14.0, Semibold, Center, ink);
            self.p.text(&digits(minutes), r(0.0, y + 16.0, w, 18.0), 14.0, Semibold, Center, white(0.7));
        } else {
            self.p.text(&self.time, r(start, -0.5, w - start - start / 13.0, h), 13.5, Semibold, Center, ink);
        }
    }

    /// An app's icon, or its first letter.
    fn app_icon(&self, art: Option<&Arc<Art>>, app: &str, a: R) {
        let bitmap = art.and_then(|i| self.icons.iter().find(|(a, _)| Arc::ptr_eq(a, i)));
        match bitmap.and_then(|b| b.1.as_ref()) {
            Some(b) => self.p.image(b, a, a.h * 0.27),
            None => {
                self.p.fill(a, a.h * 0.29, white(0.13));
                let first: String = app.chars().next().into_iter().flat_map(char::to_uppercase).collect();
                self.p.text(&first, a, a.h * 0.47, Semibold, Center, white(0.9));
            }
        }
    }

    fn peek_song(&self, w: f32, h: f32) {
        let Some(t) = &self.track else { return };
        self.arrive(r(8.0, 8.0, 38.0, 38.0), 14.0);
        let tw = w - 58.0 - 24.0;
        self.p.text(&t.title, r(58.0, h / 2.0 - 19.0, tw, 20.0), 13.5, Semibold, Left, white(0.96));
        self.p.text(&t.artist, r(58.0, h / 2.0, tw, 18.0), 12.0, Regular, Left, white(0.62));
    }

    fn speaker(&self) -> char {
        match self.audio.level {
            _ if self.audio.muted => '\u{E74F}',
            l if l < 0.01 => '\u{E992}',
            l if l < 0.34 => '\u{E993}',
            l if l < 0.67 => '\u{E994}',
            _ => '\u{E995}',
        }
    }

    fn bar(&self, a: R, part: f32, fill: Color) {
        self.p.fill(a, a.h / 2.0, white(0.18));
        let w = a.w * part.clamp(0.0, 1.0);
        if w > 0.5 {
            self.p.fill(r(a.x, a.y, w.max(a.h), a.h), a.h / 2.0, fill);
        }
    }

    fn peek_volume(&self, w: f32, h: f32) {
        let level = if self.audio.muted { 0.0 } else { self.audio.level };
        self.p.icon(self.speaker(), r(14.0, 0.0, 20.0, h), 15.0, white(0.95));
        self.bar(r(44.0, h / 2.0 - 2.5, w - 44.0 - 52.0, 5.0), level, white(0.95));
        let percent = format!("{}", (level * 100.0).round());
        self.p.text(&percent, r(w - 50.0, -0.5, 32.0, h), 13.0, Semibold, Right, white(0.9));
    }

    fn peek_power(&self, w: f32, h: f32) {
        let (label, c) = if self.power.plugged { ("Charging", GREEN) } else { ("On battery", white(0.95)) };
        self.p.icon('\u{E945}', r(14.0, 0.0, 18.0, h), 14.0, c);
        self.p.text(label, r(38.0, -0.5, 90.0, h), 13.0, Semibold, Left, white(0.95));
        self.p.text(&format!("{}%", self.power.percent), r(w - 68.0, -0.5, 50.0, h), 13.0, Semibold, Right, c);
    }

    fn header(&self, w: f32, page: Page, zones: &mut Vec<(R, Act)>) {
        let y = 14.0;
        let name = match page {
            Page::Inbox => "Notifications",
            Page::Sound => "Sound",
            Page::Phone => "iPhone",
            _ => "",
        };
        if !name.is_empty() {
            self.p.text(name, r(EDGE + 2.0, y, 160.0, 18.0), 13.0, Semibold, Left, white(0.95));
        }
        let gear = r(w - EDGE - 21.0, y - 2.0, 22.0, 22.0);
        let hot = self.hot == Some(Act::Settings);
        if hot {
            self.p.fill(gear, 11.0, white(0.13));
        }
        self.p.icon('\u{E713}', gear, 13.0, white(if hot { 1.0 } else { 0.6 }));
        zones.push((gear, Act::Settings));
        let mut right = gear.x - 9.0;
        if self.power.battery {
            let number = self.set.on(K::Percent);
            let (long, high) = if number { (27.0, 14.0) } else { (21.0, 10.5) };
            let b = r(right - 3.0 - long, y + 9.2 - high / 2.0, long, high);
            let c = match self.power {
                Power { plugged: true, .. } => GREEN,
                Power { percent: 0..=20, .. } => Color(1.0, 0.35, 0.32, 1.0),
                _ => white(0.9),
            };
            self.p.fill(r(b.x + b.w + 1.4, b.mid().1 - 2.0, 1.6, 4.0), 0.8, white(0.4));
            if number {
                self.charge(b, c);
            } else {
                self.p.outline(b, 3.4, 1.0, white(0.4));
                let full = (b.w - 4.0) * self.power.percent as f32 / 100.0;
                self.p.fill(r(b.x + 2.0, b.y + 2.0, full.max(2.0), b.h - 4.0), 1.8, c);
            }
            right -= long + 12.0;
        }
        self.p.text(&self.time, r(right - 90.0, y, 90.0, 18.0), 12.5, Semibold, Right, white(0.95));
        let right = right - self.p.measure(&self.time, 12.5, Semibold) - 8.0;
        let date = when::date(&when::of(self.today), "ddd d MMM");
        self.p.text(&date, r(right - 110.0, y, 110.0, 18.0), 12.5, Regular, Right, white(0.62));
        if page != Page::Music {
            self.wifi_button(right - self.p.measure(&date, 12.5, Regular) - 6.0, y + 9.0, zones);
        }
    }

    /// A battery filled as far as it's charged, with the number in it: dark over what's
    /// full, and white over the rest.
    fn charge(&self, b: R, c: Color) {
        let text = self.power.percent.to_string();
        let full = b.w * self.power.percent.min(100) as f32 / 100.0;
        let place = r(b.x - 4.0, b.y - 0.5, b.w + 8.0, b.h);
        for (part, back, ink) in [
            (r(b.x + full, b.y - 1.0, b.w - full, b.h + 2.0), white(0.26), white(1.0)),
            (r(b.x, b.y - 1.0, full, b.h + 2.0), c, Color(0.0, 0.0, 0.0, 0.92)),
        ] {
            if part.w > 0.0 {
                self.p.clip(part);
                self.p.fill(b, 4.4, back);
                self.p.text(&text, place, 10.5, Semibold, Center, ink);
                self.p.unclip();
            }
        }
    }

    fn dots(&self, w: f32, h: f32, page: Page, zones: &mut Vec<(R, Act)>) {
        let pages = self.pages();
        if pages.len() < 2 {
            return;
        }
        let wide = 16.0;
        let mut x = w / 2.0 - (wide + (pages.len() - 1) as f32 * 11.0) / 2.0;
        for p in pages {
            let len = if p == page { wide } else { 5.0 };
            let shade = if p == page || self.hot == Some(Act::Page(p)) { 0.95 } else { 0.32 };
            self.p.fill(r(x, h - 13.0, len, 5.0), 2.5, white(shade));
            zones.push((r(x - 3.0, h - 20.0, len + 6.0, 18.0), Act::Page(p)));
            x += len + 6.0;
        }
    }

    fn music(&self, w: f32, zones: &mut Vec<(R, Act)>) {
        let Some(t) = &self.track else {
            self.empty(w, MUSIC, '\u{E8D6}', "Nothing playing", "Play something in any app");
            return;
        };
        let cover = r(EDGE - 2.0, 18.0, 78.0, 78.0);
        self.playing_cover(cover, 20.0);
        let x = cover.x + cover.w + 16.0;
        let tw = w - EDGE - x;
        self.p.text(&t.title, r(x, 45.0, tw, 24.0), 16.0, Semibold, Left, white(1.0));
        let artist = if t.artist.is_empty() { &t.app } else { &t.artist };
        self.p.text(artist, r(x, 68.0, tw, 20.0), 13.0, Regular, Left, white(0.66));

        // Where the song is.
        let y = 115.0;
        let bar = r(EDGE + 44.0, y, w - 2.0 * (EDGE + 44.0), 5.0);
        let dragged = self.drag == Some(Act::Seek);
        let pos = if dragged { self.seek as f64 * t.dur } else { t.now() };
        let part = if t.dur > 0.0 { (pos / t.dur) as f32 } else { 0.0 };
        let thick = if t.can_seek && (dragged || self.hot == Some(Act::Seek)) { 8.0 } else { 5.0 };
        let c = self.accent();
        let c = Color(0.45 + 0.55 * c.0, 0.45 + 0.55 * c.1, 0.45 + 0.55 * c.2, 1.0);
        self.bar(r(bar.x, y - thick / 2.0, bar.w, thick), part, c);
        if t.can_seek {
            zones.push((r(bar.x, y - 9.0, bar.w, 18.0), Act::Seek));
        }
        if t.dur > 0.0 {
            let (a, b) = (r(EDGE, y - 9.5, 42.0, 18.0), r(w - EDGE - 42.0, y - 9.5, 42.0, 18.0));
            self.p.text(&when::span(pos), a, 11.5, Regular, Left, white(0.7));
            self.p.text(&format!("-{}", when::span(t.dur - pos)), b, 11.5, Regular, Right, white(0.7));
        }

        // The buttons.
        let (cx, cy) = (w / 2.0, 145.0);
        self.p.text(&t.app, r(EDGE, cy - 9.0, 73.0, 18.0), 11.5, Regular, Left, white(0.45));
        self.lyrics_button(r(EDGE + 76.0, cy - 12.0, 24.0, 24.0), zones);
        self.lyrics_part(w, zones);
        for (act, x, size) in [(Act::Prev, cx - 50.0, 34.0), (Act::Toggle, cx, 38.0), (Act::Next, cx + 50.0, 34.0)] {
            let a = r(x - size / 2.0, cy - size / 2.0, size, size);
            if self.hot == Some(act) {
                self.p.fill(a, size / 2.0, white(0.13));
            }
            zones.push((a, act));
            match act {
                Act::Toggle if t.playing => {
                    self.p.fill(r(x - 7.5, cy - 9.0, 5.5, 18.0), 2.0, white(1.0));
                    self.p.fill(r(x + 2.0, cy - 9.0, 5.5, 18.0), 2.0, white(1.0));
                }
                Act::Toggle => self.p.shape(
                    &[(x - 5.0, cy - 7.5), (x + 8.0, cy), (x - 5.0, cy + 7.5)],
                    1.8,
                    white(1.0),
                ),
                _ => {
                    let d = if act == Act::Next { 1.0 } else { -1.0 };
                    for o in [-8.0, 1.5] {
                        let (a, b) = (x + d * o, x + d * (o + 7.0));
                        self.p.shape(&[(a, cy - 5.0), (b, cy), (a, cy + 5.0)], 1.3, white(0.95));
                    }
                }
            }
        }
        let slider = r(w - EDGE - 58.0, cy, 58.0, 4.0);
        let near = matches!(self.hot, Some(Act::Volume | Act::Mute)) || self.drag == Some(Act::Volume);
        let icon = r(slider.x - 26.0, cy - 11.0, 22.0, 22.0);
        self.p.icon(self.speaker(), icon, 14.0, white(if near { 1.0 } else { 0.75 }));
        let level = if self.audio.muted { 0.0 } else { self.audio.level };
        let thick = if near { 6.0 } else { 4.0 };
        self.bar(r(slider.x, cy - thick / 2.0, slider.w, thick), level, white(if near { 1.0 } else { 0.8 }));
        zones.push((icon, Act::Mute));
        zones.push((r(slider.x, cy - 10.0, slider.w, 20.0), Act::Volume));
    }

    fn empty(&self, w: f32, h: f32, icon: char, title: &str, text: &str) {
        let cy = 34.0 + (h - 34.0 - 20.0) / 2.0;
        self.p.icon(icon, r(0.0, cy - 40.0, w, 26.0), 20.0, white(0.4));
        self.p.text(title, r(EDGE, cy - 10.0, w - 2.0 * EDGE, 20.0), 14.0, Semibold, Center, white(0.9));
        self.p.text(text, r(EDGE, cy + 10.0, w - 2.0 * EDGE, 18.0), 12.0, Regular, Center, white(0.5));
    }

    fn lyrics_button(&self, a: R, zones: &mut Vec<(R, Act)>) {
        let (on, hot) = (self.set.on(K::Lyrics), self.hot == Some(Act::Lyrics));
        if on || hot {
            self.p.fill(a, 8.0, white(if on { 0.92 } else { 0.13 }));
        }
        let ink = if on { Color(0.0, 0.0, 0.0, 0.85) } else { white(if hot { 1.0 } else { 0.75 }) };
        self.p.icon('\u{ED1E}', a, 14.0, ink);
        zones.push((a, Act::Lyrics));
    }

    /// Under the buttons.
    fn lyrics_part(&self, w: f32, zones: &mut Vec<(R, Act)>) {
        let room = r(0.0, MUSIC - 18.0, w, self.lyrics_room());
        if room.h <= 0.0 {
            return;
        }
        let text = match (&self.track, &self.words) {
            (Some(t), _) if t.dur <= 0.0 => "No lyrics for this one",
            (_, Words::Here(Found::Lines(lyrics))) => {
                self.timing_at(r(0.0, room.y + LYRICS, w, TIMING), zones);
                return self.lines_at(lyrics, w, R { h: LYRICS, ..room }, zones);
            }
            (_, Words::Here(Found::Nothing)) => "No lyrics for this one",
            (_, Words::Here(Found::Offline)) => "Can't get the lyrics: no connection to lrclib.net",
            _ => "Looking for the lyrics…",
        };
        self.p.text(text, room, 13.0, Regular, Center, white(0.55));
    }

    /// Less, how much later or earlier the lyrics come, and more.
    fn timing_at(&self, a: R, zones: &mut Vec<(R, Act)>) {
        let off = self.later();
        let text = match off {
            0.0 => "Lyrics on time".into(),
            o if o > 0.0 => format!("Lyrics {o:.1} s later"),
            o => format!("Lyrics {:.1} s earlier", -o),
        };
        let (cx, cy) = a.mid();
        let middle = r(cx - 66.0, cy - 11.0, 132.0, 22.0);
        let near = matches!(self.hot, Some(Act::Later(_)));
        let shade = if near { 0.95 } else if off == 0.0 { 0.42 } else { 0.66 };
        self.p.text(&text, middle, 11.5, Semibold, Center, white(shade));
        zones.push((middle, Act::Later(0)));
        for (x, by, icon) in [(middle.x - 24.0, -NUDGE, '\u{E738}'), (middle.x + middle.w, NUDGE, '\u{E710}')] {
            let b = r(x, cy - 11.0, 24.0, 22.0);
            self.p.fill(b, 8.0, white(if self.hot == Some(Act::Later(by)) { 0.26 } else { 0.1 }));
            self.p.icon(icon, b, 10.0, white(if near { 1.0 } else { 0.7 }));
            zones.push((b, Act::Later(by)));
        }
    }

    /// The line that's sung is the largest and in the middle; what's around it fades.
    fn lines_at(&self, lyrics: &Arc<Lyrics>, w: f32, room: R, zones: &mut Vec<(R, Act)>) {
        let (now, cy, t) = (self.line_now(), room.mid().1, self.sung());
        let seek = self.track.as_ref().is_some_and(|t| t.can_seek);
        let n = lyrics.lines.len();
        self.p.clip(room);
        for i in 0..n + lyrics.credit.is_some() as usize {
            let scroll = if i as i32 <= now { self.scroll.at } else { self.trail.at };
            let far = i as f32 * PITCH - scroll;
            if far.abs() > room.h / 2.0 + PITCH || (self.bare && i as i32 == now) {
                continue;
            }
            let near = 1.0 - (far.abs() / PITCH).min(1.0);
            let fade = 1.0 - (far.abs() / (room.h / 2.0 + 8.0)).min(1.0).powi(2);
            let a = r(EDGE, cy + far - PITCH / 2.0, w - 2.0 * EDGE, PITCH);
            let (top, low) = (a.y.max(room.y), (a.y + a.h).min(room.y + room.h));
            let mut zone = |act| {
                if low > top {
                    zones.push((r(a.x, top, a.w, low - top), act));
                }
            };
            if i == n {
                let name = lyrics.credit.as_ref().map_or("", |c| &c.0);
                let shade = if self.hot == Some(Act::Credit) { 0.85 } else { 0.5 * fade };
                self.p.text(name, a, 12.0, Regular, Center, white(shade));
                zone(Act::Credit);
                continue;
            }
            let rest = lyrics.lines[i].words.is_empty();
            let hot = seek && !rest && self.hot == Some(Act::Line(i));
            let quiet = if hot { 0.85 } else { DIM * fade };
            let long = if rest { DOTS } else { self.laid(lyrics, i).w };
            let size = (0.88 + 0.12 * near) * (a.w / long.max(1.0)).min(1.0);
            let (time, lit) = match i as i32 - now {
                0 => (t, 1.0),
                ..0 => (f64::MAX, quiet + (1.0 - quiet) * near),
                _ => (f64::MIN, 1.0),
            };
            let mid = (w / 2.0, cy + far);
            self.p.warped(mid, size, 0.0, || {
                let at = (mid.0 - long / 2.0, mid.1);
                self.write_line(lyrics, i, &Pen { at, size: BASE, time, lit, dim: quiet, entered: 1.0, left: 0.0 });
            });
            if seek && !rest {
                zone(Act::Line(i));
            }
        }
        self.p.unclip();
    }

    fn calendar_icon(&self, a: R, size: f32) {
        self.p.icon('\u{E787}', a, size, RED);
    }

    /// Today's mark, under every page.
    fn reminder(&self, w: f32, h: f32, zones: &mut Vec<(R, Act)>) {
        let a = r(EDGE - 4.0, h - 54.0, w - 2.0 * EDGE + 8.0, 30.0);
        let hot = self.hot == Some(Act::Reminder);
        self.p.fill(a, 12.0, Color(RED.0, RED.1, RED.2, if hot { 0.26 } else { 0.17 }));
        self.calendar_icon(r(a.x + 9.0, a.y, 18.0, a.h), 13.0);
        self.p.text("Today", r(a.x + 34.0, a.y - 0.5, 42.0, a.h), 12.5, Semibold, Left, RED);
        self.p.text(self.today_text(), r(a.x + 76.0, a.y - 0.5, a.w - 88.0, a.h), 12.5, Regular, Left, white(0.94));
        zones.push((a, Act::Reminder));
    }

    fn peek_day(&self, w: f32, h: f32) {
        let icon = r(12.0, h / 2.0 - 17.0, 34.0, 34.0);
        self.p.fill(icon, 11.0, Color(RED.0, RED.1, RED.2, 0.2));
        self.calendar_icon(icon, 16.0);
        let date = when::date(&when::of(self.today), "dddd d MMMM");
        self.p.text(&format!("Today, {date}"), r(58.0, h / 2.0 - 18.0, w - 78.0, 18.0), 12.0, Semibold, Left, RED);
        self.p.text(self.today_text(), r(58.0, h / 2.0 - 1.0, w - 78.0, 20.0), 14.0, Semibold, Left, white(0.96));
    }

    fn month(&self, w: f32, zones: &mut Vec<(R, Act)>) {
        let picked = self.typing.as_ref().map(|t| t.day);
        // The day in question, large: the picked one, or today.
        let big = picked.unwrap_or(self.today);
        let at = when::of(big);
        self.p.text(&when::date(&at, "dddd"), r(EDGE + 2.0, 50.0, 130.0, 20.0), 14.0, Semibold, Left, RED);
        self.p.text(&big.2.to_string(), r(EDGE, 68.0, 130.0, 62.0), 54.0, Semibold, Left, white(1.0));
        self.p.text(&when::date(&at, "MMMM yyyy"), r(EDGE + 2.0, 130.0, 130.0, 20.0), 13.0, Regular, Left, white(0.62));
        let (label, text) = match (picked, self.marks.next(self.today)) {
            (Some(_), _) => (String::new(), ""),
            (None, Some((day, reason))) => (when::date(&when::of(day), "'Next:' d MMM"), reason),
            (None, None) => ("Press a day".into(), "to mark it"),
        };
        self.p.text(&label, r(EDGE + 2.0, 160.0, 132.0, 16.0), 11.5, Semibold, Left, white(0.6));
        self.p.text(text, r(EDGE + 2.0, 175.0, 132.0, 16.0), 11.5, Regular, Left, white(0.5));

        // The month.
        let (year, month) = self.shown;
        let first = when::first_weekday();
        let offset = (when::weekday(year, month, 1) + 7 - first) % 7;
        let days = when::month_days(year, month);
        let (cell, line) = (30.0, if offset + days > 35 { 20.5 } else { 24.5 });
        let left = w - EDGE - 7.0 * cell + 4.0;
        let name = r(left + 30.0, 37.0, 7.0 * cell - 60.0, 20.0);
        self.p.text(&when::date(&when::of((year, month, 1)), "MMMM yyyy"), name, 12.5, Semibold, Center, white(0.92));
        zones.push((name, Act::Turn(0)));
        for (by, x, icon) in [(-1, left + 4.0, '\u{E76B}'), (1, left + 7.0 * cell - 26.0, '\u{E76C}')] {
            let a = r(x, 36.0, 22.0, 22.0);
            let hot = self.hot == Some(Act::Turn(by));
            if hot {
                self.p.fill(a, 11.0, white(0.13));
            }
            self.p.icon(icon, a, 10.0, white(if hot { 1.0 } else { 0.65 }));
            zones.push((a, Act::Turn(by)));
        }
        for i in 0..7 {
            // 5 January 2026 is a Monday.
            let day = when::of((2026, 1, 5 + ((first + i) % 7) as u16));
            let name: String = when::date(&day, "ddd").chars().take(1).flat_map(char::to_uppercase).collect();
            self.p.text(&name, r(left + i as f32 * cell, 59.0, cell, 16.0), 11.0, Semibold, Center, white(0.4));
        }
        for d in 1..=days {
            let i = offset + d - 1;
            let a = r(left + (i % 7) as f32 * cell, 77.0 + (i / 7) as f32 * line, cell, line);
            let (cx, cy) = a.mid();
            let day = (year, month, d as u16);
            let circle = r(cx - 11.0, cy - 10.5, 22.0, 22.0);
            let (today, marked) = (day == self.today, self.marks.get(day).is_some());
            if today {
                self.p.fill(circle, 11.0, white(1.0));
            } else if marked {
                self.p.fill(circle, 11.0, Color(RED.0, RED.1, RED.2, 0.9));
            } else if self.hot == Some(Act::Day(d as u16)) {
                self.p.fill(circle, 11.0, white(0.14));
            }
            if today && marked {
                self.p.fill(r(cx + 5.0, cy - 11.5, 8.0, 8.0), 4.0, RED);
            }
            if picked == Some(day) {
                self.p.outline(circle.grow(1.5), 12.5, 1.5, white(0.9));
            }
            let c = match (today, marked) {
                (true, _) => Color(0.0, 0.0, 0.0, 1.0),
                (_, true) => white(1.0),
                _ if day < self.today => white(0.38),
                _ => white(0.88),
            };
            self.p.text(&d.to_string(), a, 12.0, if today || marked { Semibold } else { Regular }, Center, c);
            zones.push((a, Act::Day(d as u16)));
        }
        if let Some(t) = &self.typing {
            self.reason(t, w, zones);
        }
    }

    /// Where the reason for a marked day is typed.
    fn reason(&self, t: &Typing, w: f32, zones: &mut Vec<(R, Act)>) {
        let y = MONTH - 20.0;
        let marked = self.marks.get(t.day).is_some();
        let mut right = w - EDGE + 2.0;
        let mut button = |act: Act, name: &str, wide: f32, back: Color| {
            let a = r(right - wide, y, wide, 32.0);
            let hot = self.hot == Some(act);
            self.p.fill(a, 11.0, Color(back.0, back.1, back.2, if hot { (back.3 * 1.5).min(1.0) } else { back.3 }));
            self.p.text(name, a, 12.5, Semibold, Center, white(0.96));
            zones.push((a, act));
            right -= wide + 6.0;
        };
        button(Act::Save, if marked { "Save" } else { "Mark" }, 58.0, Color(RED.0, RED.1, RED.2, 0.66));
        if marked {
            button(Act::Remove, "Remove", 70.0, white(0.13));
        }
        let a = r(EDGE - 2.0, y, right - EDGE + 2.0, 32.0);
        self.p.fill(a, 11.0, white(0.09));
        self.p.outline(a.grow(-0.5), 10.5, 1.0, white(0.22));
        zones.push((a, Act::Field));
        let inner = r(a.x + 11.0, a.y, a.w - 22.0, a.h);
        let text = t.field.text();
        if text.is_empty() {
            self.p.text("Why? (optional)", inner, 13.0, Regular, Left, white(0.4));
        }
        // The caret stays in sight.
        let caret = self.p.measure(&t.field.before(), 13.0, Regular);
        let shift = (caret - inner.w + 2.0).max(0.0);
        self.p.clip(inner.grow(1.0));
        let wide = self.p.measure(&text, 13.0, Regular) + 20.0;
        self.p.text(&text, r(inner.x - shift, a.y - 0.5, wide, a.h), 13.0, Regular, Left, white(0.96));
        self.p.fill(r(inner.x + caret - shift, a.y + 8.0, 1.4, 16.0), 0.0, RED);
        self.p.unclip();
    }
}

/// Where the bars dance in a cover: its lower right corner.
fn chip(cover: R) -> R {
    let gap = if cover.w > 60.0 { 6.0 } else { 3.0 };
    r(cover.x + cover.w - gap - 25.0, cover.y + cover.h - gap - 19.0, 25.0, 19.0)
}

/// Whether words are shown at `t`, or would be before a notification that comes then is gone.
fn words_soon(lines: &[crate::lyrics::Line], t: f64) -> bool {
    let next = lines.partition_point(|l| l.show <= t);
    let now = next.checked_sub(1).map(|i| &lines[i]);
    now.is_some_and(|l| !l.words.is_empty())
        || lines[next..].iter().find(|l| !l.words.is_empty()).is_some_and(|l| l.show - t < RINGS as f64)
}

/// The edge nearest to a point, how far along it that is (0 to 1), and how near.
fn nearest_edge(work: &Rect, x: f32, y: f32) -> (Edge, f32, f32) {
    let [left, top, right, bottom] = [work.left, work.top, work.right, work.bottom].map(|v| v as f32);
    let across = ((x - left) / (right - left)).clamp(0.0, 1.0);
    let down = ((y - top) / (bottom - top)).clamp(0.0, 1.0);
    let edges = [
        (Edge::Top, across, y - top),
        (Edge::Bottom, across, bottom - y),
        (Edge::Left, down, x - left),
        (Edge::Right, down, right - x),
    ];
    edges.into_iter().min_by(|a, b| a.2.total_cmp(&b.2)).unwrap_or(edges[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_only_make_way_for_words() {
        use crate::lyrics::{Line, Word};
        let line = |at: f64, end: f64, words: usize| {
            let words = vec![Word { at, end, text: "la".into() }; words];
            Line { at, end, show: at, words }
        };
        assert!(!words_soon(&[], 10.0));
        // An intro, a line, a break, a line, and the rest without words.
        let song = [line(0.0, 20.0, 0), line(20.0, 24.0, 1), line(25.0, 60.0, 0), line(60.0, 64.0, 1), line(65.0, 200.0, 0)];
        let at = [5.0, 16.0, 22.0, 30.0, 56.0, 62.0, 70.0].map(|t| words_soon(&song, t));
        assert_eq!(at, [false, true, true, false, true, true, false]);
    }

    #[test]
    fn the_nearest_edge() {
        let work = Rect { left: 0, top: 0, right: 1920, bottom: 1032 };
        assert_eq!(nearest_edge(&work, 480.0, 5.0), (Edge::Top, 0.25, 5.0));
        assert_eq!(nearest_edge(&work, 960.0, 1100.0).0, Edge::Bottom);
        assert_eq!(nearest_edge(&work, 30.0, 516.0), (Edge::Left, 0.5, 30.0));
        assert_eq!(nearest_edge(&work, 1910.0, 258.0), (Edge::Right, 0.25, 10.0));
    }

    #[test]
    fn springs_arrive_and_stop() {
        for (from, to) in [(92.0, 392.0), (392.0, 92.0)] {
            let mut s = Spring { at: from, to, speed: 0.0 };
            let mut frames = 0;
            while !s.still() {
                s.step(1.0 / 144.0);
                frames += 1;
                assert!(s.at < 420.0 && s.at > 80.0, "{} on the way to {to}", s.at);
                assert!(frames < 144, "still moving after a second");
            }
        }
    }
}
