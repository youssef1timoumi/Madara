//! A new song. While it sings, its lyrics come first and a mark on the cover says that it's
//! another one; its name waits until nobody sings.

use std::time::Instant;

use super::{Island, Page, Peek, View, Words, smooth, words_soon};
use crate::draw::{Color, R, r, white};
use crate::settings::K;

/// How long the mark stays, and takes to come and to go, in seconds.
const MARK: f32 = 5.0;
const POP: f32 = 0.3;
/// How long the lyrics have to be found until the name is shown without them.
const PATIENCE: f32 = 2.5;

/// What a song that just began still has to show.
#[derive(Default)]
pub struct News {
    since: Option<Instant>,
    /// Its name wasn't shown yet.
    name: bool,
    mark: bool,
}

impl News {
    fn age(&self) -> f32 {
        self.since.map_or(f32::MAX, |s| s.elapsed().as_secs_f32())
    }
}

/// Whether it's time for the name. `sings` isn't known before the lyrics are.
fn name_now(sings: Option<bool>, age: f32) -> bool {
    match sings {
        Some(sings) => !sings,
        None => age >= PATIENCE,
    }
}

impl Island {
    /// Another song began: whether to show its name at once.
    pub fn new_song(&mut self) -> bool {
        self.news = News::default();
        if !self.set.on(K::Lyrics) {
            return true;
        }
        // One that wakes the face is no change from another.
        self.news = News { since: Some(Instant::now()), name: true, mark: self.sleep == 0.0 };
        self.dirty = true;
        false
    }

    /// Whether words are sung about now, once that's known.
    fn sings_now(&self) -> Option<bool> {
        match self.words {
            _ if !self.set.on(K::Lyrics) => Some(false),
            Words::Here(_) => Some(words_soon(self.lines(), self.sung())),
            _ => None,
        }
    }

    /// Takes the mark away in time: whether the name is to be shown now.
    pub fn tell_news(&mut self) -> bool {
        if self.news.mark && self.news.age() >= MARK {
            self.news.mark = false;
            self.dirty = true;
        }
        // The player shows it anyway.
        if self.view == View::Open(Page::Music) {
            self.news.name = false;
        }
        let due = self.news.name && self.view == View::Pill && self.plays() && name_now(self.sings_now(), self.news.age());
        if due {
            // It says as much as the mark.
            (self.news.name, self.news.mark) = (false, false);
        }
        due
    }

    /// The name makes way for words that were found while it's shown.
    pub fn words_first(&mut self) {
        if self.view == View::Peek(Peek::Song) && self.sings_now() == Some(true) {
            self.peek_until = None;
            self.show(View::Pill);
        }
    }

    fn plays(&self) -> bool {
        self.track.as_ref().is_some_and(|t| t.playing)
    }

    /// When to look at it again, in milliseconds.
    pub fn news_wait(&self) -> Option<u32> {
        if self.news.mark {
            return Some(100);
        }
        (self.news.name && self.plays()).then_some(500)
    }

    /// Whether the mark comes or goes.
    pub(super) fn pops(&self) -> bool {
        let age = self.news.age();
        self.news.mark && self.animate && !(POP..MARK - POP).contains(&age)
    }

    /// In the cover's upper corner, over the bars.
    pub(super) fn mark_at(&self, cover: R) {
        if !self.news.mark {
            return;
        }
        let age = self.news.age();
        let k = if self.animate { smooth(age / POP) * smooth((MARK - age) / POP) } else { 1.0 };
        let (x, y) = (cover.x + cover.w - 7.0, cover.y + 7.0);
        let round = |d: f32| r(x - d / 2.0, y - d / 2.0, d, d);
        let alpha = self.p.alpha.get();
        self.p.alpha.set(alpha * k);
        let ink = Color(0.0, 0.0, 0.0, 0.88);
        self.p.fill(round(17.0 * k), 8.5 * k, ink);
        self.p.fill(round(14.0 * k), 7.0 * k, white(1.0));
        // On to the next: an arrow against a bar.
        self.p.shape(&[(x - 3.0 * k, y - 3.2 * k), (x + 1.8 * k, y), (x - 3.0 * k, y + 3.2 * k)], 0.6 * k, ink);
        self.p.fill(r(x + 2.0 * k, y - 3.4 * k, 1.5 * k, 6.8 * k), 0.5 * k, ink);
        self.p.alpha.set(alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_waits_for_a_break() {
        // Not known yet: only so long.
        assert!(!name_now(None, 1.0));
        assert!(name_now(None, PATIENCE));
        // Words first, however long they go on.
        assert!(!name_now(Some(true), 200.0));
        assert!(name_now(Some(false), 0.0));
    }
}
