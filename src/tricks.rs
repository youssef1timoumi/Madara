//! What the face does by itself now and then while somebody is there: it's alive, after all.
//! Each is a few seconds long and begins and ends with the eyes as they are in the pill.

use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

use super::{Island, Peek, Power, View, bounce, smooth};
use crate::draw::Align::Left;
use crate::draw::Face::Semibold;
use crate::draw::{Color, r, white};
use crate::settings::K;
use crate::when;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trick {
    /// It looks at the pointer, wherever that goes.
    Watch,
    Wink,
    /// Eyes narrow, and go from side to side.
    Suspect,
    Yawn,
    /// One eye hops over the other.
    Juggle,
    Love,
    Dizzy,
    /// It says a word or two.
    Word,
}
use Trick::*;

pub const ALL: [Trick; 8] = [Word, Watch, Wink, Suspect, Yawn, Juggle, Love, Dizzy];

const APART: f32 = 7.4;
const OPEN: f32 = 0.75;
const SIZE: f32 = 12.5;
const PINK: Color = Color(1.0, 0.36, 0.48, 1.0);

impl Trick {
    fn secs(self) -> f32 {
        match self {
            Watch => 4.5,
            Wink => 1.5,
            Suspect | Word => 3.6,
            Yawn => 3.2,
            Juggle | Love => 2.6,
            Dizzy => 2.8,
        }
    }
}

/// The one it does, or did last.
pub struct Doing {
    trick: Trick,
    since: Instant,
    words: String,
    /// When the next one is due, once that's known.
    next: Option<Instant>,
    /// Where the pointer is, from the face.
    pub gaze: (f32, f32),
    /// Where it looks, which takes a moment to follow.
    eyes: (f32, f32),
}

impl Default for Doing {
    fn default() -> Self {
        Self { trick: Dizzy, since: Instant::now(), words: String::new(), next: None, gaze: (0.0, 0.0), eyes: (0.0, 0.0) }
    }
}

fn random(below: u32) -> u32 {
    getrandom::u32().unwrap_or(0) % below.max(1)
}

/// What there is to say, by how things are.
fn sayings(hour: u16, power: Power) -> Vec<&'static str> {
    let mut all = vec!["Hey you", "Psst...", "Boo!", "Hmm...", "You got this", "Drink water", "Sit up straight", "La la la", "Nice!", "I see you"];
    all.extend(match hour {
        0..5 => &["Still up?", "Go to bed!", "So sleepy"][..],
        5..10 => &["Coffee?", "New day!"],
        12..14 => &["Lunch time?", "I'm hungry"],
        18..22 => &["Long day?", "Play something"],
        _ => &["Need a break?", "Keep going"],
    });
    if power.battery && power.percent <= 25 && !power.plugged {
        // That matters more than the rest.
        return vec!["Feed me!", "Low battery..."];
    }
    all
}

impl Island {
    /// Whether it may do something now: only on the face, for somebody, and not in a call.
    fn may_play(&self) -> bool {
        self.view == View::Pill && self.sleeps() && !self.set.on(K::Clock) && self.up() && self.animate && self.eyes.mic.is_empty() && self.eyes.cam.is_empty()
    }

    /// Once a second: whether it began to do something.
    pub fn play_sometimes(&mut self) -> bool {
        let wait = match self.set.get(K::Tricks) {
            0 => return false,
            1 => 120 + random(180),
            _ => 25 + random(35),
        };
        if !self.may_play() {
            self.doing.next = None;
            return false;
        }
        let now = Instant::now();
        let due = *self.doing.next.get_or_insert(now + Duration::from_secs(wait.into()));
        if now < due {
            return false;
        }
        // Not the same twice in a row.
        let last = ALL.iter().position(|t| *t == self.doing.trick).unwrap_or(0);
        let next = (last + 1 + random(ALL.len() as u32 - 1) as usize) % ALL.len();
        self.play(ALL[next]);
        true
    }

    /// The next one in order, to see them all.
    pub fn play_next(&mut self) {
        let last = ALL.iter().position(|t| *t == self.doing.trick).unwrap_or(0);
        self.play(ALL[(last + 1) % ALL.len()]);
    }

    /// It was carried around.
    pub fn play_dizzy(&mut self) {
        if self.may_play() && self.set.on(K::Tricks) {
            self.play(Dizzy);
        }
    }

    fn play(&mut self, trick: Trick) {
        if trick == Word {
            let all = sayings(when::now().hour, self.power);
            let other: Vec<_> = all.iter().filter(|w| **w != self.doing.words).collect();
            self.doing.words = other[random(other.len() as u32) as usize].to_string();
        }
        (self.doing.trick, self.doing.since, self.doing.next) = (trick, Instant::now(), None);
        self.doing.eyes = (0.0, 0.0);
        self.lid = 0;
        self.woke = 1.0;
        self.peek(Peek::Trick);
        self.retarget();
    }

    pub(super) fn trick_size(&self) -> (f32, f32) {
        match self.doing.trick {
            Word => (64.0 + self.p.measure(&self.doing.words, SIZE, Semibold), 36.0),
            Yawn | Love | Dizzy | Juggle => (78.0, 36.0),
            _ => (74.0, 30.0),
        }
    }

    pub(super) fn trick_time(&self) -> f32 {
        self.doing.trick.secs()
    }

    pub(super) fn tricks(&self) -> bool {
        self.view == View::Peek(Peek::Trick) && self.animate
    }

    /// Whether it wants to know where the pointer is.
    pub fn watches(&self) -> bool {
        self.tricks() && self.doing.trick == Watch
    }

    /// Lets its eyes follow the pointer.
    pub(super) fn follow_pointer(&mut self, dt: f32) {
        if !self.watches() {
            return;
        }
        let (x, y) = self.doing.gaze;
        let far = x.hypot(y).max(1.0);
        // Near it looks straight ahead; far off as far as eyes go.
        let much = (far / 220.0).min(1.0);
        let t = self.doing.since.elapsed().as_secs_f32();
        let on = if t > Watch.secs() - 0.5 { 0.0 } else { 1.0 };
        let to = (x / far * much * 9.0 * on, y / far * much * 4.5 * on);
        let by = 1.0 - (-dt * 14.0).exp();
        self.doing.eyes.0 += (to.0 - self.doing.eyes.0) * by;
        self.doing.eyes.1 += (to.1 - self.doing.eyes.1) * by;
    }

    pub(super) fn peek_trick(&self, w: f32, h: f32) {
        let d = &self.doing;
        // Without animations it's a picture from its middle.
        let t = if self.animate { d.since.elapsed().as_secs_f32() } else { d.trick.secs() / 2.0 };
        let end = d.trick.secs();
        // There and back between two moments; and there, to stay until the other.
        let during = |from: f32, to: f32| (((t - from) / (to - from)).clamp(0.0, 1.0) * PI).sin();
        let held = |from: f32, to: f32| smooth(((t - from) / 0.22).clamp(0.0, 1.0)) * (1.0 - smooth(((t - to) / 0.22).clamp(0.0, 1.0)));
        let (x, y) = (w / 2.0, h / 2.0);
        match d.trick {
            Watch => {
                let blink = (2.2..2.32).contains(&t);
                self.look((x + d.eyes.0, y + d.eyes.1), APART, if blink { 0.1 } else { OPEN + 0.12 * held(0.1, end - 0.5) });
            }
            Wink => {
                let shut = held(0.25, 0.85);
                self.eye((x - APART, y - shut), OPEN + 0.15 * shut);
                self.eye((x + APART, y + shut), OPEN * (1.0 - shut));
            }
            Suspect => {
                let narrow = held(0.1, end - 0.5);
                let side = -held(0.5, 1.2) + held(1.45, 2.3) + held(2.5, 2.8) * -0.6;
                self.look((x + 9.0 * side, y), APART, OPEN - 0.42 * narrow);
            }
            Yawn => {
                let wide = held(0.5, 2.0);
                let tired = held(0.2, 2.3);
                let shiver = 0.7 * held(1.1, 1.9) * (t * 34.0).sin();
                self.look((x + shiver, y - 5.0 * wide), APART + 1.5 * wide, OPEN * (1.0 - tired));
                if wide > 0.02 {
                    let (mw, mh) = (7.0 + 2.0 * wide, 11.0 * wide);
                    self.p.fill(r(x - mw / 2.0, y + 5.0 - mh / 2.0, mw, mh), (mw / 2.0).min(mh / 2.0), white(0.9));
                }
            }
            Juggle => {
                // Each hop is half a turn around the middle, higher than it's wide.
                let hop = |from: f32| smooth(((t - from) / 0.42).clamp(0.0, 1.0));
                let turn = PI * (hop(0.2) + hop(0.72) + hop(1.24) + hop(1.76));
                for side in [0.0, PI] {
                    let (s, c) = (turn + side).sin_cos();
                    self.eye((x - APART * c, y - 7.0 * s), OPEN - 0.18 * s.abs());
                }
            }
            Love => {
                let much = bounce((t - 0.15) / 0.4) * (1.0 - smooth(((t - end + 0.5) / 0.25).clamp(0.0, 1.0)));
                if much > 0.05 {
                    let beat = 1.0 + 0.16 * ((t * 1.9).fract() * PI).sin().powi(3);
                    for side in [-1.0, 1.0] {
                        self.love((x + side * (APART + 1.6), y), 6.6 * much * beat);
                    }
                } else {
                    self.look((x, y), APART, OPEN);
                }
            }
            Dizzy => {
                // Round and round, and slower.
                let left = 1.0 - (t / (end - 0.4)).clamp(0.0, 1.0);
                let angle = TAU * 3.0 * (1.0 - left * left);
                let wide = (left * 3.0).min(1.0) * smooth((t * 5.0).min(1.0));
                for (side, late) in [(-1.0, 0.0), (1.0, 1.3)] {
                    let (s, c) = (angle + late).sin_cos();
                    self.eye((x + side * (APART + 1.5 * wide) + 4.0 * wide * c, y + 4.0 * wide * s), OPEN - 0.25 * wide);
                }
            }
            Word => self.say_it(t, w, h, during(0.15, 0.7) + during(0.8, 1.3)),
        }
    }

    /// Words, a letter after the other, and the eyes nod along.
    fn say_it(&self, t: f32, w: f32, h: f32, nod: f32) {
        let end = Word.secs();
        let gone = smooth(((t - end + 0.45) / 0.3).clamp(0.0, 1.0));
        let blink = (2.1..2.22).contains(&t);
        // From the middle to the side, and back when all is said.
        let aside = bounce(t / 0.4) * (1.0 - gone);
        let x = w / 2.0 + (24.0 - w / 2.0) * aside;
        self.look((x, h / 2.0 - 1.8 * nod), APART, if blink { 0.1 } else { OPEN });
        let alpha = self.p.alpha.get();
        let text = &self.doing.words;
        for (i, (at, c)) in text.char_indices().enumerate() {
            let come = ((t - 0.3 - 0.045 * i as f32) / 0.3).clamp(0.0, 1.0);
            if come <= 0.0 {
                break;
            }
            let letter = &text[at..at + c.len_utf8()];
            // With the one before it, for a space at the end has no width.
            let x = 44.0 + self.p.measure(&text[..at + c.len_utf8()], SIZE, Semibold) - self.p.measure(letter, SIZE, Semibold);
            self.p.alpha.set(alpha * smooth(come) * (1.0 - gone));
            self.p.text(letter, r(x, -0.5 + 8.0 * (1.0 - bounce(come)), 30.0, h), SIZE, Semibold, Left, white(0.95));
        }
        self.p.alpha.set(alpha);
    }

    fn love(&self, (x, y): (f32, f32), size: f32) {
        let points: Vec<_> = (0..28)
            .map(|i| {
                let (s, c) = (i as f32 / 28.0 * TAU).sin_cos();
                let (c2, c3, c4) = (2.0 * c * c - 1.0, 4.0 * c.powi(3) - 3.0 * c, 8.0 * c.powi(4) - 8.0 * c * c + 1.0);
                (x + size * s.powi(3), y - size * (13.0 * c - 5.0 * c2 - 2.0 * c3 - c4) / 16.0)
            })
            .collect();
        self.p.shape(&points, 0.4, PINK);
    }

    /// One of them as it is `t` seconds after it began.
    #[cfg(feature = "snapshot")]
    pub fn demo_trick(&mut self, trick: Trick, t: f32) {
        self.play(trick);
        self.doing.since = Instant::now().checked_sub(Duration::from_secs_f32(t)).unwrap_or(self.doing.since);
        if trick == Watch {
            self.doing.eyes = (8.0, 3.5);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_has_something_to_say() {
        let full = Power { battery: true, percent: 80, plugged: false, saver: false };
        assert!((0..24).all(|h| sayings(h, full).len() > 10));
        assert!(sayings(3, full).contains(&"Go to bed!") && !sayings(15, full).contains(&"Go to bed!"));
        assert_eq!(sayings(3, Power { percent: 9, ..full })[0], "Feed me!");
        assert!(!sayings(3, Power { percent: 9, plugged: true, ..full }).contains(&"Feed me!"));
    }
}
