//! Notifications: the card that drops out of the pill with a new one, over those of the same
//! app that weren't seen yet, and the page with the last ones, in a pile for each app.

use super::*;

const CARD: f32 = 340.0;
const ICON: f32 = 42.0;
/// Where the text starts, and how high a line of it is.
const TEXT: f32 = 70.0;
const LINE: f32 = 17.0;
const LINES: usize = 2;
/// How long its parts take to land, in seconds.
const LAND: f32 = 1.0;
/// The page's rows.
const ROWS: usize = 4;
const ROW: f32 = 50.0;
const TOP: f32 = 38.0;
/// Between the pill and its card.
const AIR: f32 = 9.0;
/// The others of the app under the card: how many at most, and how high each is.
const FAN: usize = 4;
const SLIP: f32 = 48.0;
const MORE: f32 = 30.0;
/// How far the ones under another look out.
const PEEP: f32 = 7.0;
/// A notification on the page, the space between two, and as much as is shown of them.
const NOTE: f32 = 64.0;
const SEAM: f32 = 6.0;
const ROOM: f32 = 262.0;
/// How long the pointer stays on a pile until it unfolds.
const DWELL: f32 = 0.16;
/// What lies under the card, and the page's notifications.
const UNDER: Color = Color(0.125, 0.128, 0.153, 1.0);
const LIFTED: Color = Color(0.175, 0.18, 0.21, 1.0);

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
    /// The app's others that weren't seen, the newest first, and how many there are in all.
    rest: Vec<Toast>,
    all: usize,
}

/// How far the card has dropped and its pile is spread, and which piles of the page are
/// unfolded; all in percent.
pub struct Piles {
    fall: Spring,
    fan: Spring,
    open: Vec<(String, Spring)>,
    /// The folded pile the pointer is on, and since when.
    over: Option<(usize, Instant)>,
    /// It was folded by hand, and stays so while the pointer is on it.
    shut: bool,
}

impl Default for Piles {
    fn default() -> Self {
        Self { fall: Spring::new(0.0), fan: Spring::new(0.0), open: Vec::new(), over: None, shut: false }
    }
}

fn same_app(a: &Toast, b: &Toast) -> bool {
    a.app_id == b.app_id && a.app == b.app
}

fn key(t: &Toast) -> String {
    format!("{}\n{}", t.app_id, t.app)
}

/// How high a pile of so many is, so far unfolded.
fn pile_high(n: usize, open: f32) -> f32 {
    mix(NOTE + PEEP * (n.min(3) - 1) as f32, n as f32 * (NOTE + SEAM) - SEAM, open)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Card {
    fn age(&self) -> f32 {
        self.since.map_or(f32::MAX, |s| s.elapsed().as_secs_f32())
    }

    fn glow(&self) -> Option<&Picture> {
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
            let others = || self.inbox[1..].iter().filter(|t| t.new && same_app(t, &self.inbox[0]));
            let (rest, all) = (others().take(FAN).cloned().collect(), others().count() + 1);
            (self.card.rest, self.card.all) = (rest, all);
            self.fan_card();
            self.retarget();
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
        self.card = Card { since: Some(Instant::now()), burst, app, title, body, icon, pictures, rest: Vec::new(), all: burst };
        self.retarget();
    }

    fn card_high(&self) -> f32 {
        70.0f32.max(60.0 + LINE * self.card.body.len() as f32)
    }

    /// How many of the others fit under the card, and how high they are spread out.
    fn fanned(&self) -> (usize, f32) {
        let c = &self.card;
        let b = self.body();
        // At a side the card is beside the pill, and has all of the height.
        let taken = if self.upright() { 24.0 } else { b.h + self.gap.at + AIR + 14.0 };
        let free = CANVAS.1 - taken - self.card_high() - MORE;
        let n = c.rest.len().min((free / (SLIP + SEAM)).max(0.0) as usize);
        let more = if c.all > n + 1 { MORE } else { 0.0 };
        (n, n as f32 * (SLIP + SEAM) + more)
    }

    /// The card and what's under it, where it hangs.
    fn hung(&self) -> R {
        let (b, front) = (self.body(), self.card_high());
        let folded = PEEP * self.card.rest.len().min(2) as f32;
        let fan = if self.card.rest.is_empty() { 0.0 } else { self.fanned().1 };
        let h = front + mix(folded, fan, self.piles.fan.at / 100.0);
        let (cx, cy) = b.mid();
        let x = (cx - CARD / 2.0).min(CANVAS.0 - 12.0 - CARD).max(12.0);
        let y = (cy - front / 2.0).min(CANVAS.1 - 16.0 - h).max(12.0);
        let (x, y) = match self.edge() {
            Some(Edge::Bottom) => (x, b.y - AIR - h),
            Some(Edge::Left) => (b.x + b.w + AIR, y),
            Some(Edge::Right) => (b.x - AIR - CARD, y),
            _ => (x, b.y + b.h + AIR),
        };
        let snap = |v: f32| (v * self.p.scale).round() / self.p.scale;
        r(snap(x), snap(y), CARD, h)
    }

    pub(super) fn card_shows(&self) -> bool {
        self.piles.fall.at > 0.5 || self.piles.fall.to > 0.0
    }

    fn cards_up(&self) -> bool {
        matches!(self.view, View::Peek(Peek::Toast | Peek::File))
    }

    /// Whether a point is on the card, or between it and the pill.
    pub(super) fn on_card(&self, at: (f32, f32)) -> bool {
        self.cards_up() && self.hung().grow(AIR).has(at)
    }

    pub(super) fn with_card(&self, b: R) -> R {
        if !self.card_shows() {
            return b;
        }
        let c = self.hung().grow(4.0);
        let (x, y) = (b.x.min(c.x), b.y.min(c.y));
        r(x, y, (b.x + b.w).max(c.x + c.w) - x, (b.y + b.h).max(c.y + c.h) - y)
    }

    pub(super) fn aim_card(&mut self) {
        self.piles.fall.to = if self.cards_up() { 100.0 } else { 0.0 };
    }

    pub(super) fn settle_cards(&mut self) {
        self.aim_card();
        let p = &mut self.piles;
        for s in [&mut p.fall, &mut p.fan].into_iter().chain(p.open.iter_mut().map(|o| &mut o.1)) {
            *s = Spring::new(s.to);
        }
    }

    /// Spreads the card's pile while the pointer is on it.
    pub(super) fn fan_card(&mut self) {
        if !self.cards_up() {
            return;
        }
        let on = self.mouse.is_some_and(|at| self.hung().grow(AIR).has(at)) && !self.card.rest.is_empty();
        let to = if on { 100.0 } else { 0.0 };
        if self.piles.fan.to != to {
            self.piles.fan.to = to;
            self.retarget();
        }
    }

    pub(super) fn cards_move(&self) -> bool {
        let p = &self.piles;
        !p.fall.still() || !p.fan.still() || p.open.iter().any(|o| !o.1.still()) || self.waits()
    }

    pub(super) fn drop_card(&mut self, dt: f32) {
        let p = &mut self.piles;
        let down = p.fall.to > 0.0;
        // A little too far, and back; up again without that.
        p.fall.pull(dt, if down { 210.0 } else { 420.0 }, if down { 20.0 } else { 41.0 });
        p.fan.pull(dt, 300.0, 32.0);
        p.open.iter_mut().for_each(|o| o.1.pull(dt, 300.0, 33.0));
        if !p.fall.still() || p.fall.at > 0.0 {
            return;
        }
        p.fan = Spring::new(0.0);
    }

    /// The app of the card is opened: its notifications aren't new any more.
    pub(super) fn read_card(&mut self) -> String {
        let Some(first) = self.inbox.first().cloned() else { return String::new() };
        self.inbox.iter_mut().filter(|t| same_app(t, &first)).for_each(|t| t.new = false);
        first.app_id
    }

    pub(super) fn put_away_card(&mut self) {
        if let Some(first) = self.inbox.first().cloned() {
            self.inbox.retain(|t| !(t.new && same_app(t, &first)));
            self.load_icons();
        }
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

    /// The card drops out from behind the pill, growing as it comes.
    pub(super) fn hanging_card(&self, zones: &mut Vec<(R, Act)>) {
        if !self.card_shows() {
            return;
        }
        let (all, fall, fan) = (self.hung(), self.piles.fall.at / 100.0, (self.piles.fan.at / 100.0).clamp(0.0, 1.0));
        let front = r(all.x, all.y, all.w, self.card_high());
        let (fx, fy) = front.mid();
        let (px, py) = self.body().mid();
        // Along the way out of the edge, and for a card pushed aside also towards its middle.
        let back = 1.0 - fall;
        let (sx, sy) = ((px - fx) * back, (py - fy) * back);
        let size = mix(0.35, 1.0, fall);
        let place = |a: R| {
            let (x, y) = a.mid();
            let (w, h) = (a.w * size, a.h * size);
            r(x + sx - w / 2.0, y + sy - h / 2.0, w, h)
        };
        let shown = smooth(fall * 1.5);
        let words = ((fall - 0.45) / 0.5).clamp(0.0, 1.0);
        self.p.alpha.set(1.0);
        if self.cards_up() {
            // All but invisible: the pointer isn't lost between the pill and the card.
            self.p.fill(all.grow(AIR), 0.0, Color(0.0, 0.0, 0.0, 1.0 / 255.0));
        }
        let (fits, _) = self.fanned();
        let rest = &self.card.rest;
        for (i, t) in rest.iter().enumerate().rev() {
            if i >= 2 && (i >= fits || fan <= 0.0) {
                continue;
            }
            // Folded they look out below the card, each a little narrower.
            let deep = (i + 1).min(2) as f32;
            let to = r(all.x, front.y + front.h + SEAM + (SLIP + SEAM) * i as f32, all.w, SLIP);
            let from = r(all.x + 11.0 * deep, front.y + front.h + PEEP * deep - SLIP, all.w - 22.0 * deep, SLIP);
            let a = r(mix(from.x, to.x, fan), mix(from.y, to.y, fan), mix(from.w, to.w, fan), SLIP);
            let here = if i >= 2 { fan } else if i >= fits { 1.0 - fan } else { 1.0 };
            self.p.alpha.set(shown * here);
            let hot = self.hot == Some(Act::Row(i));
            self.p.fill(place(a), 17.0, if hot { LIFTED } else { UNDER });
            self.p.outline(place(a).grow(-0.5), 16.5, 1.0, white(0.15));
            if fan > 0.3 && i < fits {
                self.p.alpha.set(shown * smooth((fan - 0.3) / 0.7));
                self.slip(t, a);
                if fan > 0.9 && self.cards_up() {
                    zones.push((a, Act::Row(i)));
                }
            }
        }
        if self.card.all > fits + 1 && !rest.is_empty() && fan > 0.3 {
            let a = r(all.x + CARD / 2.0 - 62.0, all.y + all.h - 25.0, 124.0, 24.0);
            let hot = self.hot == Some(Act::Page(Page::Inbox));
            self.p.alpha.set(shown * smooth((fan - 0.3) / 0.7));
            self.p.fill(a, 12.0, if hot { LIFTED } else { UNDER });
            self.p.text(&format!("Show all {}", self.card.all), a, 11.5, Semibold, Center, white(if hot { 1.0 } else { 0.8 }));
            if fan > 0.9 && self.cards_up() {
                zones.push((a, Act::Page(Page::Inbox)));
            }
        }
        self.p.alpha.set(shown);
        let glow = self.card.glow().filter(|_| self.set.on(K::Tint)).map(|g| (g, 0.3));
        self.p.body(place(front), 24.0 * size.min(1.0), None, fall.clamp(0.0, 1.0), glow);
        if words > 0.0 {
            self.p.alpha.set(words);
            self.p.off.set((front.x + sx, front.y + sy));
            let mut mine = Vec::new();
            // Not outside of the card while that's still small.
            let now = place(front);
            self.p.clip(r(now.x - front.x - sx, now.y - front.y - sy, now.w, now.h));
            self.peek_card(front.w, &mut mine);
            self.p.unclip();
            self.p.off.set((0.0, 0.0));
            if self.cards_up() {
                zones.push((front, Act::Toast(0)));
                zones.extend(mine.into_iter().map(|(z, act)| (r(z.x + front.x, z.y + front.y, z.w, z.h), act)));
            }
        }
        self.p.alpha.set(1.0);
    }

    /// One of the others under the card: when, who and what.
    fn slip(&self, t: &Toast, a: R) {
        let (_, cy) = a.mid();
        let (x, w) = (a.x + TEXT, a.w - TEXT - 16.0);
        self.p.text(&when::ago(t.at), r(a.x + 8.0, cy - 9.0, TEXT - 16.0, 18.0), 11.0, Regular, Center, white(0.45));
        let y = if t.body.is_empty() { cy - 10.0 } else { cy - 18.0 };
        self.p.text(&t.title, r(x, y, w, 19.0), 13.0, Semibold, Left, white(0.95));
        self.p.text(&t.body, r(x, cy, w, 17.0), 12.0, Regular, Left, white(0.66));
    }

    /// The icon jumps in, and the words follow it one after the other.
    fn peek_card(&self, w: f32, zones: &mut Vec<(R, Act)>) {
        let c = &self.card;
        let alpha = self.p.alpha.get();
        let a = r(15.0, 14.0, ICON, ICON);
        let pop = self.landed(0.16, 0.42);
        self.p.alpha.set(alpha * smooth(pop * 2.0));
        self.p.warped(a.mid(), 0.45 + 0.55 * bounce(pop), -14.0 * (1.0 - smooth(pop)), || match &c.pictures {
            Some((b, _)) => self.p.image(b, a, a.h * 0.27),
            None => self.app_icon(c.icon.as_ref(), &c.app, a),
        });
        let right = w - 18.0;
        // Beside the text's first line: put it away, or tuck it away and keep it in the list.
        let x = r(right - 15.0, 7.0, 22.0, 22.0);
        let keep = r(x.x - 27.0, x.y, x.w, x.h);
        let kept = matches!(self.view, View::Peek(Peek::Toast));
        self.p.alpha.set(alpha * smooth(self.landed(0.3, 0.38)));
        self.cross(x, self.hot == Some(Act::Dismiss));
        zones.push((x.grow(2.5), Act::Dismiss));
        if kept {
            self.tuck(keep, self.hot == Some(Act::Tuck));
            zones.push((keep.grow(2.5), Act::Tuck));
        }
        // A title alone is in the middle.
        let down = if c.body.is_empty() { 8.0 } else { 0.0 };
        let line = |i: usize, text: &str, y: f32, h: f32, size: f32, face, shade: f32| {
            let t = self.landed(0.22 + 0.07 * i as f32, 0.38);
            self.p.alpha.set(alpha * smooth(t));
            let x = TEXT + 16.0 * (1.0 - smooth(t));
            let room = if i > 0 { 0.0 } else if kept { 50.0 } else { 23.0 };
            self.p.text(text, r(x, y + down, right - TEXT - room, h), size, face, Left, white(shade));
        };
        let app = if c.all > 1 { format!("{} · {} new", c.app, c.all) } else { c.app.clone() };
        line(0, &app, 11.0, 15.0, 11.5, Semibold, 0.52);
        line(1, &c.title, 26.0, 21.0, 14.5, Semibold, 0.98);
        for (i, text) in c.body.iter().enumerate() {
            line(i + 2, text, 47.0 + LINE * i as f32, LINE, 12.5, Regular, 0.7);
        }
        self.p.alpha.set(alpha);
    }

    /// Puts something away.
    pub(super) fn cross(&self, a: R, hot: bool) {
        self.p.fill(a.grow(-1.0), 10.0, white(if hot { 0.24 } else { 0.11 }));
        let ((x, y), d, ink) = (a.mid(), 3.3, white(if hot { 1.0 } else { 0.75 }));
        self.p.shape(&[(x - d, y - d), (x + d, y + d)], 0.75, ink);
        self.p.shape(&[(x - d, y + d), (x + d, y - d)], 0.75, ink);
    }

    /// An arrow to where the card came from.
    fn tuck(&self, a: R, hot: bool) {
        self.p.fill(a.grow(-1.0), 10.0, white(if hot { 0.24 } else { 0.11 }));
        let ((x, y), ink) = (a.mid(), white(if hot { 1.0 } else { 0.75 }));
        let (dx, dy) = match self.edge() {
            Some(Edge::Bottom) => (0.0, 1.0),
            Some(Edge::Left) => (-1.0, 0.0),
            Some(Edge::Right) => (1.0, 0.0),
            _ => (0.0, -1.0),
        };
        let tip = (x + 1.8 * dx, y + 1.8 * dy);
        for side in [-3.8, 3.8] {
            self.p.shape(&[(x - 1.8 * dx + side * dy, y - 1.8 * dy + side * dx), tip], 0.75, ink);
        }
    }

    // ---- The page ----

    /// Where the page's list is: from the top, as high as it's shown, and as high as it is.
    fn list_room(&self) -> Option<(f32, f32, f32)> {
        let (top, row, n) = match self.view {
            View::Open(Page::Inbox) => {
                let all = self.piles_high(|s| s.to);
                return Some((TOP, all.min(ROOM), all));
            }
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
        if let Some((i, since)) = self.piles.over
            && self.waits()
            && self.list.still()
            && since.elapsed().as_secs_f32() > DWELL
        {
            self.turn_pile(i);
        }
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
            self.rail(w, top, high, all);
        }
    }

    /// How far a list is, beside it.
    fn rail(&self, w: f32, top: f32, high: f32, all: f32) {
        let long = (high * high / all).max(24.0);
        let y = top + (high - long) * (self.list.at / (all - high)).clamp(0.0, 1.0);
        self.p.fill(r(w - 7.0, y, 3.0, long), 1.5, white(0.26));
    }

    pub(super) fn inbox_height(&self) -> f32 {
        // With nothing there's a word on that.
        66.0 + if self.inbox.is_empty() { ROW } else { self.piles_high(|s| s.to).min(ROOM) }
    }

    /// The notifications of each app, the app with the newest first.
    fn piled(&self) -> Vec<Vec<usize>> {
        let mut piles: Vec<Vec<usize>> = Vec::new();
        for (i, t) in self.inbox.iter().enumerate() {
            match piles.iter_mut().find(|p| same_app(&self.inbox[p[0]], t)) {
                Some(pile) => pile.push(i),
                None => piles.push(vec![i]),
            }
        }
        piles
    }

    /// How far the pile of a notification is unfolded, by its spring.
    fn opening(&self, i: usize, of: impl Fn(&Spring) -> f32) -> f32 {
        let key = key(&self.inbox[i]);
        self.piles.open.iter().find(|o| o.0 == key).map_or(0.0, |o| of(&o.1) / 100.0)
    }

    fn piles_high(&self, of: impl Fn(&Spring) -> f32 + Copy) -> f32 {
        self.piled().iter().map(|p| pile_high(p.len(), self.opening(p[0], of)) + SEAM).sum::<f32>() - SEAM
    }

    /// The page comes or goes: what it shows was seen, and it starts folded.
    pub(super) fn look_at_page(&mut self, to: View) {
        let page = View::Open(Page::Inbox);
        if to == page || self.view == page {
            self.inbox.iter_mut().for_each(|t| t.new = false);
        }
        if to == page {
            (self.piles.open, self.piles.over, self.piles.shut) = (Vec::new(), None, false);
        }
    }

    /// Follows which folded pile the pointer is on.
    pub(super) fn point_at_pile(&mut self) {
        let on = match self.hot {
            Some(Act::Pile(i) | Act::AwayPile(i)) if self.view == View::Open(Page::Inbox) && i < self.inbox.len() => Some(i),
            _ => None,
        };
        match on {
            Some(i) if self.opening(i, |s| s.to) == 0.0 => {
                if self.piles.over.is_none_or(|o| o.0 != i) {
                    self.piles.over = Some((i, Instant::now()));
                }
            }
            Some(_) => self.piles.over = None,
            None => (self.piles.over, self.piles.shut) = (None, false),
        }
    }

    /// Whether a pile is about to unfold.
    fn waits(&self) -> bool {
        self.piles.over.is_some() && !self.piles.shut && matches!(self.hot, Some(Act::Pile(_)))
    }

    pub(super) fn unfolding(&self, i: usize) -> bool {
        self.inbox.get(i).is_some_and(|t| self.piles.open.iter().any(|o| o.0 == key(t) && !o.1.still()))
    }

    /// Unfolds a pile, or folds it again.
    pub(super) fn turn_pile(&mut self, i: usize) {
        let Some(key) = self.inbox.get(i).map(key) else { return };
        let open = self.opening(i, |s| s.to) == 0.0;
        if !self.piles.open.iter().any(|o| o.0 == key) {
            self.piles.open.push((key.clone(), Spring::new(0.0)));
        }
        for o in self.piles.open.iter_mut().filter(|o| o.0 == key) {
            o.1.to = if open { 100.0 } else { 0.0 };
        }
        (self.piles.over, self.piles.shut) = (None, !open);
        self.retarget();
        self.roll(0.0);
    }

    pub(super) fn put_away_pile(&mut self, i: usize) {
        if let Some(of) = self.inbox.get(i).cloned() {
            self.inbox.retain(|t| !same_app(t, &of));
            self.load_icons();
            self.piles.over = None;
            self.retarget();
            self.roll(0.0);
        }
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
        let all = self.piles_high(|s| s.at);
        let high = (h - 66.0).min(all).max(0.0);
        let at = if all > high + 1.0 { self.list.at } else { 0.0 };
        self.p.clip(r(0.0, TOP, w, high));
        let mut y = TOP - at;
        for pile in self.piled() {
            let open = self.opening(pile[0], |s| s.at).clamp(0.0, 1.0);
            let tall = pile_high(pile.len(), open);
            if y + tall > TOP && y < TOP + high {
                let mut mine = Vec::new();
                self.pile(&pile, r(EDGE - 8.0, y, w - 2.0 * EDGE + 16.0, tall), open, &mut mine);
                // What can be pressed ends where the list does.
                for (mut z, act) in mine {
                    let end = (z.y + z.h).min(TOP + high);
                    z.y = z.y.max(TOP);
                    z.h = end - z.y;
                    if z.h > 0.0 {
                        zones.push((z, act));
                    }
                }
            }
            y += tall + SEAM;
        }
        self.p.unclip();
        if all > high + 1.0 {
            self.rail(w, TOP, high, all);
        }
        let clear = r(EDGE + 89.0, 12.0, 60.0, 22.0);
        let hot = self.hot == Some(Act::Clear);
        self.p.fill(clear, 11.0, white(if hot { 0.32 } else { 0.18 }));
        self.p.text("Clear all", clear, 11.5, Semibold, Center, white(if hot { 1.0 } else { 0.95 }));
        zones.push((clear, Act::Clear));
    }

    /// An app's notifications, the newest over the others until they're unfolded.
    fn pile(&self, of: &[usize], a: R, open: f32, zones: &mut Vec<(R, Act)>) {
        let (first, n) = (of[0], of.len());
        let alpha = self.p.alpha.get();
        let folded = n > 1 && self.opening(first, |s| s.to) == 0.0;
        for (deep, &i) in of.iter().enumerate().rev() {
            if deep > 2 && open <= 0.0 {
                continue;
            }
            let under = deep.min(2) as f32;
            let inset = 10.0 * under * (1.0 - open);
            let down = mix(PEEP * under, (NOTE + SEAM) * deep as f32, open);
            let b = r(a.x + inset, a.y + down, a.w - 2.0 * inset, NOTE);
            if b.y > TOP + ROOM || b.y + b.h < TOP {
                continue;
            }
            let hot = match self.hot {
                Some(Act::Toast(h) | Act::Away(h)) => h == i,
                Some(Act::Pile(h) | Act::AwayPile(h)) => h == i,
                _ => false,
            };
            self.p.alpha.set(alpha * if deep > 2 { open } else { 1.0 });
            self.p.fill(b, 15.0, if hot { LIFTED } else { UNDER });
            if deep > 0 {
                // An edge, as they lie on one another.
                self.p.outline(b.grow(-0.5), 14.5, 1.0, white(0.16 * (1.0 - open)));
                self.p.alpha.set(alpha * smooth((open - 0.3) / 0.7));
            }
            if deep == 0 || open > 0.3 {
                self.told(&self.inbox[i], b, hot, if deep == 0 { n } else { 1 }, open);
            }
            if deep > 0 && folded {
                continue;
            }
            zones.push((if folded { a } else { b }, if folded { Act::Pile(i) } else { Act::Toast(i) }));
            if deep == 0 && n > 1 && !folded {
                zones.push((chip(b), Act::Pile(i)));
            }
            if hot {
                let x = r(b.x + b.w - 30.0, b.y + 7.0, 22.0, 22.0);
                let away = if folded { Act::AwayPile(i) } else { Act::Away(i) };
                self.cross(x, self.hot == Some(away));
                zones.push((x, away));
            }
        }
        self.p.alpha.set(alpha);
    }

    /// A notification: its app's icon, the title over the text and the app, and when. The
    /// first of a pile says how many there are.
    fn told(&self, t: &Toast, a: R, hot: bool, n: usize, open: f32) {
        let (_, cy) = a.mid();
        self.app_icon(t.icon.as_ref(), &t.app, r(a.x + 11.0, cy - 18.0, 36.0, 36.0));
        let x = a.x + 58.0;
        let right = a.x + a.w - 13.0;
        // Without a text the other two lines are in the middle.
        let y = if t.body.is_empty() { a.y + 14.0 } else { a.y + 6.0 };
        self.p.text(&t.title, r(x, y, right - x - 36.0, 19.0), 13.5, Semibold, Left, white(0.96));
        if !hot {
            self.p.text(&when::ago(t.at), r(right - 34.0, y, 34.0, 19.0), 11.5, Regular, Right, white(0.45));
        }
        let low = if n > 1 { chip(a).w + 8.0 } else { 0.0 };
        self.p.text(&t.body, r(x, y + 18.0, right - x - low, 17.0), 12.5, Regular, Left, white(0.7));
        let app = if n > 1 { format!("{} · {n} notifications", t.app) } else { t.app.clone() };
        let under = if t.body.is_empty() { y + 19.0 } else { y + 35.0 };
        self.p.text(&app, r(x, under, right - x - low, 15.0), 11.0, Regular, Left, white(0.45));
        if n > 1 {
            let c = chip(a);
            self.p.fill(c, 10.0, white(if self.hot == Some(Act::Pile(self.index(t))) && open > 0.5 { 0.24 } else { 0.12 }));
            let (cx, cy) = c.mid();
            // Points down, and up once it's unfolded.
            let d = 2.0 * (1.0 - 2.0 * open);
            self.p.shape(&[(cx - 4.0, cy - d), (cx, cy + d)], 0.8, white(0.9));
            self.p.shape(&[(cx, cy + d), (cx + 4.0, cy - d)], 0.8, white(0.9));
        }
    }

    fn index(&self, t: &Toast) -> usize {
        self.inbox.iter().position(|o| std::ptr::eq(o, t)).unwrap_or(usize::MAX)
    }
}

/// What folds a pile, on its first notification.
fn chip(a: R) -> R {
    r(a.x + a.w - 41.0, a.y + a.h - 28.0, 30.0, 20.0)
}

/// How many rows of a list are shown. Half of one says that there are more.
pub(super) fn shown(n: usize) -> f32 {
    if n > ROWS { ROWS as f32 + 0.45 } else { n.max(1) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piles_grow_as_they_unfold() {
        // One alone is as high either way.
        assert_eq!((pile_high(1, 0.0), pile_high(1, 1.0)), (NOTE, NOTE));
        // More than three look the same while they're folded.
        assert_eq!(pile_high(3, 0.0), pile_high(40, 0.0));
        assert_eq!(pile_high(4, 1.0), 4.0 * NOTE + 3.0 * SEAM);
    }

    fn island() -> Island {
        let p = crate::draw::Painter::new(CANVAS.0, CANVAS.1, 1.0).unwrap();
        let mut i = Island::new(p, crate::settings::Settings::default(), crate::audio::Audio::silent());
        let toast = |app: &str, n: i32| Toast { app: app.into(), app_id: app.into(), title: format!("{n}"), body: "text".into(), icon: None, at: Instant::now(), new: true };
        i.add_toasts(vec![toast("Chat", 1), toast("Mail", 2), toast("Chat", 3), toast("Chat", 4)]);
        i
    }

    fn drawn(i: &mut Island) {
        i.settle();
        i.frame();
    }

    fn middle(i: &Island, act: Act) -> (f32, f32) {
        i.zones.iter().rev().find(|z| z.1 == act).unwrap_or_else(|| panic!("{act:?} isn't there: {:?}", i.zones)).0.mid()
    }

    #[test]
    fn an_apps_notifications_lie_in_one_pile() {
        let mut i = island();
        assert_eq!(i.piled(), [vec![0, 1, 3], vec![2]]);
        i.show(View::Open(Page::Inbox));
        drawn(&mut i);
        assert!(i.inbox.iter().all(|t| !t.new));
        // Pressed it unfolds, and each can be opened.
        let at = middle(&i, Act::Pile(0));
        assert!(i.release(at).is_none());
        drawn(&mut i);
        assert!(matches!(i.release(middle(&i, Act::Toast(1))), Some(Ask::OpenApp(app)) if app == "Chat"));
        // And folded again it stays so under the pointer.
        let at = middle(&i, Act::Pile(0));
        i.release(at);
        drawn(&mut i);
        i.hover(Some(at));
        assert!(!i.waits());
        // Somewhere else and back, it unfolds by itself.
        i.hover(None);
        i.hover(Some(at));
        assert!(i.waits());
        std::thread::sleep(std::time::Duration::from_millis(180));
        i.roll(0.01);
        assert!(!i.waits() && i.opening(0, |s| s.to) == 1.0);
        drawn(&mut i);
        i.put_away_pile(0);
        assert_eq!(i.inbox.len(), 1);
    }

    #[test]
    fn a_card_spreads_what_was_not_seen() {
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            let mut i = island();
            i.put(Spot::On(edge, 0.5));
            i.deal_toast(1);
            i.show(View::Peek(Peek::Toast));
            drawn(&mut i);
            assert_eq!((i.card.all, i.card.rest.len()), (3, 2));
            assert!(!i.zones.iter().any(|z| matches!(z.1, Act::Row(_))));
            i.hover(Some(middle(&i, Act::Toast(0))));
            drawn(&mut i);
            let all = i.hung();
            assert!(all.x >= 0.0 && all.y >= 0.0 && all.x + all.w <= CANVAS.0 && all.y + all.h <= CANVAS.1, "{edge:?} {all:?}");
            assert!(i.covers(middle(&i, Act::Row(1))));
            assert!(matches!(i.release(middle(&i, Act::Row(1))), Some(Ask::OpenApp(app)) if app == "Chat"));
            assert!(i.inbox.iter().all(|t| t.new == (t.app == "Mail")));
        }
    }

    #[test]
    fn a_card_goes_by_its_buttons() {
        // The pointer doesn't have to be on the card for them to be there.
        for (act, left) in [(Act::Dismiss, 1), (Act::Tuck, 4)] {
            let mut i = island();
            i.deal_toast(1);
            i.show(View::Peek(Peek::Toast));
            drawn(&mut i);
            assert!(i.release(middle(&i, act)).is_none());
            assert_eq!((i.view, i.inbox.len()), (View::Pill, left));
            assert!(i.inbox.iter().all(|t| t.new == (t.app == "Mail")));
        }
    }

    #[test]
    fn one_button_clears_the_page() {
        let mut i = island();
        i.show(View::Open(Page::Inbox));
        drawn(&mut i);
        assert!(i.release(middle(&i, Act::Clear)).is_none());
        drawn(&mut i);
        assert!(i.inbox.is_empty());
        assert_eq!(i.view, View::Open(Page::Inbox));
        // With nothing to clear it isn't there.
        assert!(!i.zones.iter().any(|z| z.1 == Act::Clear));
    }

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
