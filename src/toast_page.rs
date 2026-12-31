//! Notifications: the card that comes down with a new one, and the page with the last ones.

use super::*;

const CARD: f32 = 372.0;
const ICON: f32 = 42.0;
/// Where the text starts, and how high a line of it is.
const TEXT: f32 = 70.0;
const LINE: f32 = 17.0;
const LINES: usize = 2;
/// How long its parts take to land, in seconds.
const LAND: f32 = 0.85;
/// The page's rows.
const ROWS: usize = 4;
const ROW: f32 = 50.0;
const TOP: f32 = 38.0;

/// What a card shows, made ready when it comes.
#[derive(Default)]
pub struct Card {
    since: Option<Instant>,
    /// How many came while it was shown.
    burst: usize,
    app: String,
    title: String,
    body: Vec<String>,
    icon: Option<Arc<Art>>,
    pictures: Option<(Picture, Option<Picture>)>,
}

impl Card {
    fn age(&self) -> f32 {
        self.since.map_or(f32::MAX, |s| s.elapsed().as_secs_f32())
    }

    pub fn glow(&self) -> Option<&Picture> {
        self.pictures.as_ref()?.1.as_ref()
    }
}

/// Breaks a text into lines that fit, at most `most`. The last has all that's left, which
/// is cut where it's drawn.
fn wrap(text: &str, most: usize, fits: impl Fn(&str) -> bool) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        if lines.len() + 1 == most || fits(rest) {
            lines.push(rest.to_string());
            break;
        }
        let ends = rest.char_indices().filter(|c| c.1 == ' ').map(|c| c.0);
        let mut end = ends.take_while(|e| fits(&rest[..*e])).last().unwrap_or(0);
        if end == 0 {
            // A word that's longer than a line, or a language without spaces.
            end = rest.char_indices().map(|c| c.0).skip(1).take_while(|e| fits(&rest[..*e])).last().unwrap_or(rest.len());
        }
        lines.push(rest[..end].trim_end().to_string());
        rest = rest[end..].trim_start();
    }
    lines
}

impl Island {
    /// The newest notification, on the card.
    pub fn deal_toast(&mut self, new: usize) {
        if let Some(t) = self.inbox.first() {
            let (app, title, body, icon) = (t.app.clone(), t.title.clone(), t.body.clone(), t.icon.clone());
            self.deal(Peek::Toast, new, app, title, &body, icon);
        }
    }

    pub(super) fn deal(&mut self, peek: Peek, new: usize, app: String, title: String, body: &str, icon: Option<Arc<Art>>) {
        let shown = self.view == View::Peek(peek);
        let burst = if shown { self.card.burst + new } else { new };
        let body: String = body.chars().take(300).collect();
        let room = CARD - TEXT - 18.0;
        let body = wrap(&body, LINES, |s| self.p.measure(s, 12.5, Regular) <= room);
        let pictures = icon.as_ref().and_then(|a| {
            let want = art::pixels(ICON);
            let copy = a.copies.iter().min_by_key(|c| c.0.abs_diff(want))?;
            Some((self.p.bitmap(&copy.1, copy.0)?, self.p.bitmap(&a.glow, art::GLOW)))
        });
        self.card = Card { since: Some(Instant::now()), burst, app, title, body, icon, pictures };
        self.retarget();
    }

    pub(super) fn card_size(&self) -> (f32, f32) {
        (CARD, 70.0f32.max(60.0 + LINE * self.card.body.len() as f32))
    }

    /// How long it takes to read, in seconds.
    pub(super) fn card_time(&self) -> f32 {
        let long: usize = self.card.body.iter().chain([&self.card.title]).map(|t| t.chars().count()).sum();
        (4.2 + long as f32 * 0.03).min(8.0)
    }

    /// Whether its parts are still landing.
    pub(super) fn lands(&self) -> bool {
        matches!(self.view, View::Peek(Peek::Toast | Peek::File)) && self.animate && self.card.age() < LAND
    }

    /// How far a part has landed that starts `after` seconds.
    fn landed(&self, after: f32, takes: f32) -> f32 {
        if self.animate { ((self.card.age() - after) / takes).clamp(0.0, 1.0) } else { 1.0 }
    }

    /// The icon jumps in, and the words follow it one after the other.
    pub(super) fn peek_card(&self, w: f32, zones: &mut Vec<(R, Act)>) {
        let c = &self.card;
        let alpha = self.p.alpha.get();
        let a = r(15.0, 14.0, ICON, ICON);
        let pop = self.landed(0.06, 0.42);
        self.p.alpha.set(alpha * smooth(pop * 2.0));
        self.p.warped(a.mid(), 0.45 + 0.55 * bounce(pop), -14.0 * (1.0 - smooth(pop)), || {
            match &c.pictures {
                Some((b, _)) => self.p.image(b, a, a.h * 0.27),
                None => self.app_icon(c.icon.as_ref(), &c.app, a),
            }
            self.count(c.burst, a);
        });
        let near = self.mouse.is_some();
        let right = w - 18.0;
        // Only where a card can be put away: over the text's first line.
        if near {
            let x = r(right - 17.0, 9.0, 22.0, 22.0);
            self.p.alpha.set(alpha);
            self.cross(x, self.hot == Some(Act::Dismiss));
            zones.push((x, Act::Dismiss));
        }
        // A title alone is in the middle.
        let down = if c.body.is_empty() { 8.0 } else { 0.0 };
        let line = |i: usize, text: &str, y: f32, h: f32, size: f32, face, shade: f32| {
            let t = self.landed(0.12 + 0.07 * i as f32, 0.38);
            self.p.alpha.set(alpha * smooth(t));
            let x = TEXT + 16.0 * (1.0 - smooth(t));
            let room = if i == 0 && near { 24.0 } else { 0.0 };
            self.p.text(text, r(x, y + down, right - TEXT - room, h), size, face, Left, white(shade));
        };
        line(0, &c.app, 11.0, 15.0, 11.5, Semibold, 0.52);
        line(1, &c.title, 26.0, 21.0, 14.5, Semibold, 0.98);
        for (i, text) in c.body.iter().enumerate() {
            line(i + 2, text, 47.0 + LINE * i as f32, LINE, 12.5, Regular, 0.7);
        }
        self.p.alpha.set(alpha);
    }

    /// How many there are, in an icon's corner.
    fn count(&self, n: usize, icon: R) {
        if n < 2 {
            return;
        }
        let text = if n > 99 { "99+".into() } else { n.to_string() };
        let w = 11.0 + 6.0 * text.len() as f32;
        let b = r(icon.x + icon.w - w + 6.0, icon.y + icon.h - 12.0, w, 17.0);
        self.p.fill(b.grow(1.6), 10.0, crate::draw::BLACK);
        self.p.fill(b, 8.5, Color(1.0, 0.31, 0.29, 1.0));
        self.p.text(&text, r(b.x - 4.0, b.y - 0.5, b.w + 8.0, b.h), 10.5, Semibold, Center, white(1.0));
    }

    /// Puts something away.
    pub(super) fn cross(&self, a: R, hot: bool) {
        self.p.fill(a.grow(-1.0), 10.0, white(if hot { 0.24 } else { 0.11 }));
        let ((x, y), d, ink) = (a.mid(), 3.3, white(if hot { 1.0 } else { 0.75 }));
        self.p.shape(&[(x - d, y - d), (x + d, y + d)], 0.75, ink);
        self.p.shape(&[(x - d, y + d), (x + d, y - d)], 0.75, ink);
    }

    // ---- The page ----

    /// Where the page's list is: from the top, as high as it's shown, and as high as it is.
    fn list_room(&self) -> Option<(f32, f32, f32)> {
        let (top, row, n) = match self.view {
            View::Open(Page::Inbox) => (TOP, ROW, self.inbox.len()),
            View::Open(Page::Phone) => self.phone_list()?,
            _ => return None,
        };
        Some((top, row * shown(n), row * n as f32))
    }

    /// The wheel over a list that's longer than it's shown.
    pub(super) fn wheel_list(&mut self, notches: f32) -> bool {
        let Some((top, high, all)) = self.list_room().filter(|l| l.2 > l.1) else { return false };
        let y = self.mouse.map_or(0.0, |m| m.1 - self.body().y);
        if !(top..top + high).contains(&y) {
            return false;
        }
        self.list.to = (self.list.to - notches * ROW * 1.5).clamp(0.0, all - high);
        if !self.animate {
            self.list = Spring::new(self.list.to);
        }
        self.dirty = true;
        true
    }

    pub(super) fn roll(&mut self, dt: f32) {
        if let Some((_, high, all)) = self.list_room() {
            // It may have become shorter.
            self.list.to = self.list.to.clamp(0.0, (all - high).max(0.0));
        }
        self.list.pull(dt, 320.0, 35.0);
    }

    /// Draws the rows of a list that can be seen, and how far it is. What can be pressed in
    /// them ends where the list does.
    pub(super) fn rows(&self, w: f32, (top, row, n): (f32, f32, usize), zones: &mut Vec<(R, Act)>, draw: impl Fn(usize, R, &mut Vec<(R, Act)>)) {
        let (high, all) = (row * shown(n), row * n as f32);
        let longer = all > high;
        let at = if longer { self.list.at } else { 0.0 };
        if longer {
            self.p.clip(r(0.0, top, w, high));
        }
        let first = (at / row).max(0.0) as usize;
        for i in first..n.min(((at + high) / row).ceil().max(0.0) as usize) {
            let mut mine = Vec::new();
            draw(i, r(EDGE - 8.0, top + row * i as f32 - at, w - 2.0 * EDGE + 16.0, row - 2.0), &mut mine);
            for (mut z, act) in mine {
                let end = (z.y + z.h).min(top + high);
                z.y = z.y.max(top);
                z.h = end - z.y;
                if z.h > 0.0 {
                    zones.push((z, act));
                }
            }
        }
        if longer {
            self.p.unclip();
            let long = (high * high / all).max(24.0);
            let y = top + (high - long) * (at / (all - high)).clamp(0.0, 1.0);
            self.p.fill(r(w - 7.0, y, 3.0, long), 1.5, white(0.26));
        }
    }

    pub(super) fn inbox_height(&self) -> f32 {
        66.0 + ROW * shown(self.inbox.len())
    }

    pub(super) fn put_away_toast(&mut self, i: usize) {
        if i < self.inbox.len() {
            self.inbox.remove(i);
            self.load_icons();
            self.retarget();
            self.roll(0.0);
        }
    }

    pub(super) fn inbox(&self, w: f32, h: f32, zones: &mut Vec<(R, Act)>) {
        if self.inbox.is_empty() {
            let denied = toasts::DENIED.load(std::sync::atomic::Ordering::Relaxed);
            let cy = 34.0 + (h - 54.0) / 2.0;
            let (title, text) = match (self.set.on(K::Toasts), denied) {
                (false, _) => ("Notifications are off", "Turn them on in the settings"),
                (_, true) => sys::DENIED,
                _ => ("All caught up", "New notifications show up here"),
            };
            self.p.text(title, r(EDGE, cy - 20.0, w - 2.0 * EDGE, 20.0), 14.0, Semibold, Center, white(0.9));
            self.p.text(text, r(EDGE, cy, w - 2.0 * EDGE, 18.0), 12.0, Regular, Center, white(0.5));
            return;
        }
        self.rows(w, (TOP, ROW, self.inbox.len()), zones, |i, a, zones| {
            let hot = matches!(self.hot, Some(Act::Toast(h) | Act::Away(h)) if h == i);
            if hot {
                self.p.fill(a, 15.0, white(0.08));
            }
            zones.push((a, Act::Toast(i)));
            self.told(&self.inbox[i], r(a.x + 8.0, a.y, a.w - 16.0, a.h), hot);
            if hot {
                let x = r(a.x + a.w - 30.0, a.y + 13.0, 22.0, 22.0);
                self.cross(x, self.hot == Some(Act::Away(i)));
                zones.push((x, Act::Away(i)));
            }
        });
        let clear = r(EDGE + 98.0, 12.0, 50.0, 22.0);
        let hot = self.hot == Some(Act::Clear);
        self.p.fill(clear, 11.0, white(if hot { 0.2 } else { 0.1 }));
        self.p.text("Clear", clear, 11.5, Semibold, Center, white(if hot { 1.0 } else { 0.75 }));
        zones.push((clear, Act::Clear));
    }

    /// A notification: its app's icon, the title over the text, and when.
    fn told(&self, t: &Toast, a: R, hot: bool) {
        let (_, cy) = a.mid();
        let icon = r(a.x, cy - 17.0, 34.0, 34.0);
        self.app_icon(t.icon.as_ref(), &t.app, icon);
        let x = a.x + 46.0;
        let right = a.x + a.w - if hot { 30.0 } else { 0.0 };
        let age = if hot { 0.0 } else { 34.0 };
        let y = if t.body.is_empty() { cy - 10.0 } else { cy - 19.0 };
        self.p.text(&t.title, r(x, y, right - x - age, 20.0), 13.5, Semibold, Left, white(0.96));
        if !hot {
            self.p.text(&when::ago(t.at), r(right - age, y, age, 20.0), 11.5, Regular, Right, white(0.45));
        }
        self.p.text(&t.body, r(x, cy, right - x, 18.0), 12.5, Regular, Left, white(0.62));
    }
}

/// How many rows of a list are shown. Half of one says that there are more.
pub(super) fn shown(n: usize) -> f32 {
    if n > ROWS { ROWS as f32 + 0.45 } else { n.max(1) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_break_between_words() {
        let fits = |s: &str| s.chars().count() <= 10;
        assert_eq!(wrap("one two three four", 2, fits), ["one two", "three four"]);
        assert_eq!(wrap("short", 2, fits), ["short"]);
        assert!(wrap("  ", 2, fits).is_empty());
        // What's left goes in the last line, to be cut there.
        assert_eq!(wrap("one two three four five six", 2, fits), ["one two", "three four five six"]);
        assert_eq!(wrap("abcdefghijklmno", 2, fits), ["abcdefghij", "klmno"]);
        assert_eq!(wrap("ééééééééééé🎉", 2, fits), ["éééééééééé", "é🎉"]);
        // Nothing fits, and it still ends.
        assert_eq!(wrap("ab", 2, |_| false), ["ab"]);
    }
}
