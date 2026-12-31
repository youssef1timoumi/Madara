//! The island's own face, with nothing playing. While the computer is used its eyes are open
//! and blink; left alone it sleeps, which costs nothing: the picture stays as it is. Now and
//! then it waves and says hello.

use std::f32::consts::PI;
use std::time::{Duration, Instant};

use super::{COVER, Island, Peek, THICK, View, bounce, smooth};
use crate::draw::Align::Left;
use crate::draw::Face::Semibold;
use crate::draw::{R, r, white};
use crate::settings::{Edge, K};
use crate::when;

/// How long it's awake, in seconds.
pub const HELLO: f32 = 4.0;
/// How long after a hello comes the next.
const AGAIN: Duration = Duration::from_secs(60 * 60);
/// How long it takes to fall asleep, and to make way for a song, in seconds.
pub const NOD: f32 = 0.75;
/// How long a paused song's cover stays.
const STAY: Duration = Duration::from_secs(3);

/// After how many milliseconds without the mouse or a key it falls asleep.
pub const IDLE: u32 = 30_000;
/// How many milliseconds are between two blinks, and between the pictures of one.
const BLINK: u32 = 5000;
const LID: u32 = 45;
/// How far open the eyes are in those pictures. The first is the one that stays.
const LIDS: [f32; 4] = [1.0, 0.5, 0.1, 0.55];
/// How long waking up takes, and nodding off, in seconds.
const RISE: f32 = 0.95;
const DROOP: f32 = 1.3;

/// The face's pill, on a side of the screen or not.
pub fn face_size(upright: bool, awake: bool) -> (f32, f32) {
    match (upright, awake) {
        (true, _) => (38.0, 42.0),
        (false, false) => (62.0, 23.0),
        (false, true) => (64.0, 26.0),
    }
}

/// How far open the eyes are, `woke` of the way from asleep to awake or back.
fn opened(awake: bool, woke: f32) -> f32 {
    match woke {
        // They get heavy.
        w if !awake => smooth(w),
        // A first try, closed again, and then for good.
        w if w < 0.3 => 0.5 * smooth(w / 0.3),
        w if w < 0.45 => 0.5 * (1.0 - smooth((w - 0.3) / 0.15)),
        w => bounce((w - 0.45) / 0.5),
    }
}

const HELLO_SIZE: f32 = 11.5;

/// The waving hand of Fluent UI System Icons by Microsoft (MIT), around its middle.
#[rustfmt::skip]
const HAND: [(f32, f32); 72] = [
    (-4.55, -8.50), (-4.77, -8.82), (-5.11, -8.98), (-5.51, -8.95), (-5.83, -8.73), (-5.99, -8.38), (-5.96, -7.99), (-3.84, -2.07), (-3.82, -1.80), (-3.94, -1.55), (-4.16, -1.39), (-4.44, -1.37), (-4.69, -1.48),
    (-4.85, -1.71), (-6.55, -6.50), (-6.77, -6.82), (-7.11, -6.98), (-7.50, -6.95), (-7.83, -6.73), (-7.99, -6.39), (-7.96, -5.99), (-5.41, 1.18), (-7.10, 1.09), (-8.06, 1.63), (-8.48, 2.27), (-8.49, 2.40), (-8.44, 2.50), (-8.33, 2.57), (-6.89, 3.12), (-4.49, 4.47), (-1.48, 6.89), (-0.80, 7.34), (-0.01, 7.50), (0.78, 7.35), (2.94, 6.44), (3.52, 6.07), (3.94, 5.53), (4.15, 4.87), (4.42, 2.86), (4.50, 1.63), (4.38, 0.42),
    (4.08, -0.77), (3.00, -4.00), (1.84, -7.49), (1.62, -7.81), (1.28, -7.98), (0.88, -7.95), (0.56, -7.74),
    (0.39, -7.39), (0.42, -7.00), (1.38, -4.07), (1.40, -3.74), (1.26, -3.46), (1.00, -3.27), (0.67, -3.24),
    (0.37, -3.38), (0.18, -3.65), (-1.33, -8.00), (-1.55, -8.32), (-1.89, -8.48), (-2.29, -8.45), (-2.61, -8.23), (-2.77, -7.88), (-2.74, -7.49), (-1.23, -3.16), (-1.21, -2.82), (-1.35, -2.51), (-1.63, -2.31),
    (-1.98, -2.28), (-2.28, -2.43), (-2.48, -2.71), (-4.55, -8.50),
];
#[rustfmt::skip]
const SWISH: [(f32, f32); 21] = [
    (4.24, -6.93), (4.49, -7.00), (4.74, -6.93), (4.93, -6.75), (5.22, -6.26), (5.64, -5.39), (5.90, -4.46),
    (6.00, -3.50), (5.93, -3.25), (5.75, -3.07), (5.50, -3.00), (5.25, -3.06), (5.07, -3.24), (5.00, -3.49),
    (4.92, -4.28), (4.71, -5.03), (4.36, -5.75), (4.07, -6.24), (4.00, -6.49), (4.06, -6.74), (4.24, -6.93),
];
#[rustfmt::skip]
const FLICK: [(f32, f32); 19] = [
    (5.85, -8.85), (5.62, -8.98), (5.37, -8.98), (5.14, -8.85), (5.02, -8.62), (5.02, -8.37), (5.15, -8.14),
    (6.34, -6.50), (6.98, -4.60), (7.01, -2.57), (7.04, -2.31), (7.19, -2.11), (7.43, -2.00), (7.69, -2.03),
    (7.89, -2.18), (7.99, -2.42), (7.96, -4.76), (7.23, -6.96), (5.85, -8.85),
];

fn words(hour: u16) -> &'static str {
    match hour {
        5..12 => "Morning!",
        12..18 => "Hi there!",
        _ => "Evening!",
    }
}

impl Island {
    /// Whether there's no song to show in the pill.
    pub(super) fn sleeps(&self) -> bool {
        self.track.is_none() || self.away
    }

    /// The song may play or be paused now.
    pub(super) fn watch_pause(&mut self) {
        match self.track.as_ref().map(|t| t.playing) {
            Some(true) => (self.paused, self.away) = (None, false),
            Some(false) if self.paused.is_none() && !self.away => self.paused = Some(Instant::now()),
            Some(false) => {}
            None => (self.paused, self.away) = (None, true),
        }
    }

    /// In how many milliseconds a paused song is to be put away.
    pub fn stays(&self) -> Option<u32> {
        self.paused.map(|p| STAY.saturating_sub(p.elapsed()).as_millis() as u32 + 10)
    }

    /// Puts a song away that's paused for long enough. Opened, the island still has it.
    pub fn put_away(&mut self) {
        if self.paused.is_some_and(|p| p.elapsed() >= STAY) {
            (self.paused, self.away, self.lined) = (None, true, false);
            self.retarget();
        }
    }

    /// Whether it's time to say hello, and nothing is going on that it would disturb.
    pub fn may_greet(&self) -> bool {
        let calls = !self.eyes.mic.is_empty() || !self.eyes.cam.is_empty();
        let due = self.greeted.is_none_or(|g| g.elapsed() >= AGAIN);
        // It waits for somebody to say it to.
        due && self.here != Some(false) && self.set.on(K::Hello) && self.view == View::Pill && self.sleeps() && !calls
    }

    pub fn greet(&mut self) {
        self.greeted = Some(Instant::now());
        self.woke = self.up() as u8 as f32;
        self.peek(Peek::Hello);
    }

    /// Whether it's waving, or has yet to fall asleep or wake up.
    pub(super) fn stirs(&self) -> bool {
        let waves = self.view == View::Peek(Peek::Hello) && self.animate && self.awake() < HELLO;
        waves || self.sleep != self.sleeps() as u8 as f32 || (self.has_face() && self.woke != self.up() as u8 as f32)
    }

    /// Whether the pill is the face and nothing else.
    fn has_face(&self) -> bool {
        self.view == View::Pill && self.sleeps() && !self.set.on(K::Clock)
    }

    /// Whether somebody is at the computer, so it's awake.
    pub(super) fn up(&self) -> bool {
        self.here == Some(true)
    }

    /// Somebody is at the computer or not, if that's known: whether they just came back.
    pub fn notice(&mut self, here: Option<bool>) -> bool {
        let was = std::mem::replace(&mut self.here, here);
        if was == here {
            return false;
        }
        self.lid = 0;
        if self.has_face() {
            self.retarget();
        } else {
            self.woke = self.up() as u8 as f32;
        }
        was == Some(false) && self.up()
    }

    /// In how many milliseconds its eyelids move next.
    pub fn next_blink(&self) -> Option<u32> {
        let can = self.has_face() && self.up() && self.animate && !self.stirs();
        can.then_some(if self.lid == 0 { BLINK } else { LID })
    }

    pub fn blink(&mut self) {
        if self.next_blink().is_some() {
            self.lid = (self.lid + 1) % LIDS.len();
            self.dirty = true;
        }
    }

    /// Moves its waking up or nodding off on.
    pub(super) fn rouse(&mut self, dt: f32) {
        if self.has_face() {
            let by = if self.up() { dt / RISE } else { -dt / DROOP };
            self.woke = (self.woke + by).clamp(0.0, 1.0);
        }
    }

    fn lids(&self) -> f32 {
        0.75 * opened(self.up(), self.woke) * LIDS[self.lid]
    }

    fn awake(&self) -> f32 {
        self.greeted.map_or(HELLO, |g| g.elapsed().as_secs_f32())
    }

    /// The pill's sleeping face, and the cover that makes way for it.
    pub(super) fn doze(&self, w: f32, h: f32) {
        if self.set.on(K::Clock) {
            return;
        }
        let alpha = self.p.alpha.get();
        if self.sleeps() && self.track.is_some() && self.sleep < 0.5 {
            // Where it was, though the pill is already another size.
            let gap = (THICK - COVER) / 2.0;
            let (x, y) = match self.edge() {
                Some(Edge::Top) => ((w - COVER) / 2.0, gap),
                Some(Edge::Bottom) => ((w - COVER) / 2.0, h - gap - COVER),
                Some(Edge::Left) => (gap, (h - COVER) / 2.0),
                Some(Edge::Right) => (w - gap - COVER, (h - COVER) / 2.0),
                None => ((w - COVER) / 2.0, (h - COVER) / 2.0),
            };
            let (a, gone) = (r(x, y, COVER, COVER), self.sleep * 2.0);
            self.p.alpha.set(alpha * (1.0 - gone));
            self.p.warped(a.mid(), 1.0 - 0.5 * gone * gone, 0.0, || self.cover(a, 13.0));
        }
        let shown = if self.sleeps() { (self.sleep - 0.35) / 0.2 } else { 0.0 };
        if shown > 0.0 {
            self.p.alpha.set(alpha * shown.min(1.0));
            // Still awake at first, then the eyes get heavy.
            let heavy = 0.75 * (1.0 - (self.sleep - 0.55) / 0.45).clamp(0.0, 1.0);
            let hop = if self.up() { 1.8 * (((self.woke - 0.45) / 0.5).clamp(0.0, 1.0) * PI).sin() } else { 0.0 };
            self.look((w / 2.0, h / 2.0 - hop), 7.4, heavy.max(self.lids()));
        }
        self.p.alpha.set(alpha);
    }

    /// The cover of a song that plays. When that woke the face, its eyes open wide and hop,
    /// and the cover jumps out where they were.
    pub(super) fn arrive(&self, a: R, radius: f32) {
        let t = 1.0 - self.sleep;
        if t >= 1.0 {
            return self.playing_cover(a, radius);
        }
        let alpha = self.p.alpha.get();
        let left = 1.0 - ((t - 0.5) / 0.15).clamp(0.0, 1.0);
        if left > 0.0 {
            self.p.alpha.set(alpha * left);
            let (x, y) = a.mid();
            let hop = 6.0 * (((t - 0.15) / 0.4).clamp(0.0, 1.0) * PI).sin();
            self.look((x, y - hop), 7.4, bounce(t / 0.3).max(self.lids()));
        }
        let come = ((t - 0.4) / 0.6).clamp(0.0, 1.0);
        if come > 0.0 {
            self.p.alpha.set(alpha * (come * 4.0).min(1.0));
            self.p.warped(a.mid(), 0.25 + 0.75 * bounce(come), 0.0, || self.playing_cover(a, radius));
        }
        self.p.alpha.set(alpha);
    }

    /// Two eyes, so far from the middle and so far open.
    pub(super) fn look(&self, (x, y): (f32, f32), apart: f32, open: f32) {
        for x in [x - apart, x + apart] {
            self.eye((x, y), open);
        }
    }

    pub(super) fn eye(&self, (x, y): (f32, f32), open: f32) {
        if open > 0.25 {
            let high = 14.0 * open;
            self.p.fill(r(x - 3.0, y - high / 2.0, 6.0, high), 3.0f32.min(high / 2.0), white(1.0));
            return;
        }
        // A closed one is a small bow, there and back.
        let bow = (0..=8).map(|i| {
            let t = i as f32 / 4.0 - 1.0;
            (x + 4.0 * t, y - 1.2 + 2.8 * (1.0 - t * t))
        });
        let bow: Vec<_> = bow.clone().chain(bow.rev()).collect();
        self.p.shape(&bow, 1.0, white(0.86));
    }

    /// It wakes up, smiles, waves twice and says hello.
    pub(super) fn peek_hello(&self, w: f32, h: f32) {
        // Without animations it's a picture of itself.
        let t = if self.animate { self.awake() } else { 1.3 };
        let alpha = self.p.alpha.get();
        // How far `t` is between two moments, there and back.
        let during = |from: f32, to: f32| (((t - from) / (to - from)).clamp(0.0, 1.0) * PI).sin();
        let waves = during(0.75, 2.05) + during(2.45, 3.45);

        // The eyes hop with each wave, and look at who they wave to.
        let (x, y) = (33.0 + 1.6 * (t * 1.6).sin(), h / 2.0 - 1.6 * waves * (t * 13.0).sin().abs());
        if (0.95..2.0).contains(&t) {
            self.smile((x, y), 9.0);
        } else {
            let blinks = (3.0..3.13).contains(&t);
            self.look((x, y), 9.0, if blinks { 0.3 } else { 0.92 * bounce((t - 0.1) / 0.35) });
        }

        // The hand pops up, swings from its wrist, and is gone before the island falls asleep.
        let up = bounce((t - 0.4) / 0.45) * (1.0 - smooth((t - (HELLO - 0.45)) / 0.3));
        if up > 0.02 {
            let (hx, hy) = (69.0, h / 2.0);
            let turn = 26.0 * waves.min(1.0) * ((t - 0.75) * 13.0).sin() - 6.0;
            self.p.alpha.set(alpha * (up * 2.0).min(1.0));
            self.p.warped((hx + 2.0, hy + 9.0), 0.4 + 0.6 * up, turn, || {
                let drawn = |part: &[(f32, f32)], shade| {
                    let at: Vec<_> = part.iter().map(|p| (hx + p.0, hy + p.1 + 8.0 * (1.0 - up))).collect();
                    self.p.shape(&at, 0.0, white(shade));
                };
                drawn(&HAND, 0.58);
                // The air it moves.
                let air = 0.4 * waves.min(1.0);
                drawn(&SWISH, air);
                drawn(&FLICK, air);
            });
        }

        // One letter after the other.
        let text = words(when::now().hour);
        for (i, (at, _)) in text.char_indices().enumerate() {
            let come = (t - 0.55 - 0.045 * i as f32) / 0.35;
            if come <= 0.0 {
                break;
            }
            let end = text[at..].chars().next().map_or(at, |c| at + c.len_utf8());
            let x = 88.0 + self.p.measure(&text[..end], HELLO_SIZE, Semibold) - self.p.measure(&text[at..end], HELLO_SIZE, Semibold);
            self.p.alpha.set(alpha * smooth(come));
            self.p.text(&text[at..end], r(x, -0.5 + 9.0 * (1.0 - bounce(come)), w - x, h), HELLO_SIZE, Semibold, Left, white(0.92));
        }
        self.p.alpha.set(alpha);
    }

    /// Eyes that are happy.
    fn smile(&self, (x, y): (f32, f32), apart: f32) {
        for x in [x - apart, x + apart] {
            let bow = (0..=8).map(|i| {
                let t = i as f32 / 4.0 - 1.0;
                (x + 4.6 * t, y + 2.2 - 5.0 * (1.0 - t * t))
            });
            let bow: Vec<_> = bow.clone().chain(bow.rev()).collect();
            self.p.shape(&bow, 1.35, white(0.95));
        }
    }

    /// Hello as it is so long after it began.
    #[cfg(feature = "snapshot")]
    pub fn demo_hello(&mut self, secs: f32) {
        self.greeted = Instant::now().checked_sub(Duration::from_secs_f32(secs));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_wakes_up_and_nods_off() {
        use super::opened;
        for awake in [true, false] {
            assert_eq!((opened(awake, 0.0), opened(awake, 1.0)), (0.0, 1.0));
        }
        // It blinks before it's awake.
        assert!(opened(true, 0.3) > 0.4 && opened(true, 0.449) < 0.05);
        // The picture that stays is of open eyes.
        assert_eq!(super::LIDS[0], 1.0);
    }

    #[test]
    fn it_knows_the_time_of_day() {
        assert_eq!([4, 5, 11, 12, 17, 18, 23].map(super::words), [
            "Evening!", "Morning!", "Morning!", "Hi there!", "Hi there!", "Evening!", "Evening!"
        ]);
    }
}
