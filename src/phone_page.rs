//! The page for the phone: a QR code to link it, and then the shelf of files that both see.

use super::*;
use crate::link::{self, Item, Kind, Now};

const ROW: f32 = 46.0;
const TOP: f32 = 40.0;
const HINT: f32 = 84.0;

/// What a press asks the link for.
#[derive(Clone, PartialEq, Debug)]
pub enum Do {
    Connect,
    Unlink,
    Paste,
    Screenshot,
    Open(String),
    Copy(String),
    /// Opens a link.
    Visit(String),
    Away(String),
}

#[derive(Default)]
pub struct PhonePage {
    now: Now,
    /// The QR code: its squares, how many are in a row, and what it says.
    qr: Option<(usize, Vec<bool>, String)>,
    /// The code is wanted, though a phone is linked.
    code: bool,
    /// Files are held over the island.
    pub over: bool,
    /// A word on what just happened.
    said: Option<(String, Instant)>,
    pics: Vec<(Arc<Art>, Option<Picture>)>,
    /// The file on the card.
    card: Option<String>,
}

const BLUE: Color = Color(0.36, 0.64, 1.0, 1.0);

impl Island {
    pub fn set_link(&mut self, now: Now) {
        let new = self.phone.now.phone.is_none() && now.phone.is_some();
        if new || !now.on {
            self.phone.code = false;
        }
        if now.on && self.phone.qr.as_ref().is_none_or(|q| q.2 != now.code) {
            self.phone.qr = link::squares(&now.code).map(|(n, dark)| (n, dark, now.code.clone()));
        }
        let arts: Vec<Arc<Art>> = now.items.iter().filter_map(|i| i.art.clone()).collect();
        self.phone.pics.retain(|(a, _)| arts.iter().any(|s| Arc::ptr_eq(a, s)));
        for art in arts {
            if !self.phone.pics.iter().any(|(a, _)| Arc::ptr_eq(a, &art)) {
                let bitmap = art.copies.last().and_then(|c| self.p.bitmap(&c.1, c.0));
                self.phone.pics.push((art, bitmap));
            }
        }
        self.phone.now = now;
        if new {
            self.say("Linked!");
        }
        self.retarget();
    }

    /// Whether the phone is there as the page says.
    pub fn phone_is_here(&self) -> bool {
        self.phone.now.here
    }

    /// Bitmaps belong to the painter that made them.
    pub fn forget_phone_pictures(&mut self) {
        self.phone.pics.clear();
        let now = std::mem::take(&mut self.phone.now);
        self.set_link(now);
        self.phone.said = None;
    }

    pub fn say(&mut self, text: &str) {
        self.phone.said = Some((text.into(), Instant::now()));
        self.dirty = true;
    }

    /// Takes the word away in time.
    pub fn hush(&mut self) {
        if self.phone.said.as_ref().is_some_and(|s| s.1.elapsed().as_secs_f32() > 3.5) {
            self.phone.said = None;
            self.dirty = true;
        }
    }

    #[cfg(feature = "snapshot")]
    pub fn demo_quiet(&mut self) {
        self.phone.said = None;
    }

    /// Files came from the phone: the card for them.
    pub fn deal_file(&mut self, item: &Item, count: usize) {
        let from = self.phone.now.phone.clone().unwrap_or_else(|| "Phone".into());
        let kind = if link::harmless(&item.path) { "Press to open it" } else { "Press to show it in its folder" };
        let text = match item.kind {
            Kind::File => format!("{} · {kind}", link::size_text(item.size)),
            Kind::Link => "Link · Press to copy it".into(),
            Kind::Text => "Text · Press to copy it".into(),
        };
        self.phone.card = Some(item.id.clone());
        self.deal(Peek::File, count, from, item.name.clone(), &text, item.art.clone());
    }

    pub(super) fn carded(&mut self) -> Option<Do> {
        self.phone.card.take().map(Do::Open)
    }

    /// Where the shelf's rows are, how high each is, and how many.
    pub(super) fn phone_list(&self) -> Option<(f32, f32, usize)> {
        let n = if self.phone.over { 0 } else { self.phone.now.items.len() };
        (self.shows_shelf() && n > 0).then_some((TOP, ROW, n))
    }

    fn shows_code(&self) -> bool {
        self.phone.now.on && (self.phone.code || self.phone.now.phone.is_none()) && !self.phone.over
    }

    fn shows_shelf(&self) -> bool {
        self.phone.over || self.phone.now.phone.is_some() && !self.phone.code
    }

    pub(super) fn phone_height(&self) -> f32 {
        if self.shows_code() {
            return 226.0;
        }
        if !self.shows_shelf() {
            return 178.0;
        }
        let list = self.phone_list().map_or(HINT, |l| ROW * toast_page::shown(l.2));
        TOP + list + 44.0 + 26.0
    }

    pub(super) fn press_phone(&mut self, act: Act) -> Option<Do> {
        let id = |i: usize| self.phone.now.items.get(i).map(|i| i.id.clone());
        match act {
            Act::Link => {
                if self.phone.now.on {
                    self.phone.code = !self.phone.code;
                    self.retarget();
                    return None;
                }
                Some(Do::Connect)
            }
            Act::Unlink => Some(Do::Unlink),
            Act::Paste => Some(Do::Paste),
            Act::Shot => Some(Do::Screenshot),
            Act::File(i) => id(i).map(Do::Open),
            // Pressing a text copies it already, so a link has a button to open it there.
            Act::CopyFile(i) if self.phone.now.items.get(i).is_some_and(|i| i.kind == Kind::Link) => id(i).map(Do::Visit),
            Act::CopyFile(i) => id(i).map(Do::Copy),
            Act::DropFile(i) => id(i).map(Do::Away),
            _ => None,
        }
    }

    pub(super) fn phone_page(&self, w: f32, zones: &mut Vec<(R, Act)>) {
        if self.shows_code() {
            self.code_part(w, zones);
        } else if self.shows_shelf() {
            self.shelf(w, zones);
        } else {
            self.p.icon('\u{E8EA}', r(0.0, 42.0, w, 28.0), 23.0, white(0.55));
            self.p.text("Connect your phone", r(EDGE, 74.0, w - 2.0 * EDGE, 20.0), 14.0, Semibold, Center, white(0.95));
            let text = "Photos, files and what you copied, both ways";
            self.p.text(text, r(EDGE, 94.0, w - 2.0 * EDGE, 18.0), 12.0, Regular, Center, white(0.55));
            self.button(r(w / 2.0 - 56.0, 120.0, 112.0, 30.0), Act::Link, None, "Show code", true, zones);
        }
    }

    fn button(&self, a: R, act: Act, icon: Option<char>, text: &str, main: bool, zones: &mut Vec<(R, Act)>) {
        let hot = self.hot == Some(act);
        let back = match (main, hot) {
            (true, _) => white(if hot { 1.0 } else { 0.92 }),
            (_, hot) => white(if hot { 0.22 } else { 0.12 }),
        };
        self.p.fill(a, 11.0, back);
        let ink = if main { Color(0.0, 0.0, 0.0, 0.88) } else { white(0.95) };
        match icon {
            Some(icon) => {
                let long = self.p.measure(text, 12.5, Semibold) + 21.0;
                let x = a.x + (a.w - long) / 2.0;
                self.p.icon(icon, r(x - 1.0, a.y, 16.0, a.h), 13.0, ink);
                self.p.text(text, r(x + 21.0, a.y - 0.5, long, a.h), 12.5, Semibold, Left, ink);
            }
            None => self.p.text(text, r(a.x, a.y - 0.5, a.w, a.h), 12.5, Semibold, Center, ink),
        }
        zones.push((a, act));
    }

    fn code_part(&self, w: f32, zones: &mut Vec<(R, Act)>) {
        let (now, side) = (&self.phone.now, 156.0);
        let panel = r(EDGE - 2.0, 38.0, side, side);
        self.p.fill(panel, 16.0, white(1.0));
        if let Some((n, dark, _)) = &self.phone.qr {
            // Squares of whole pixels: a camera reads those best.
            let s = self.p.scale;
            let one = ((side - 14.0) * s / *n as f32).floor().max(1.0) / s;
            let off = self.p.off.get();
            let snap = |v: f32, off: f32| ((v + off) * s).round() / s - off;
            let edge = (side - one * *n as f32) / 2.0;
            let (x, y) = (snap(panel.x + edge, off.0), snap(panel.y + edge, off.1));
            for row in 0..*n {
                let line = &dark[row * n..(row + 1) * n];
                let mut at = 0;
                while at < *n {
                    let long = line[at..].iter().take_while(|d| **d).count();
                    if long > 0 {
                        let a = r(x + at as f32 * one, y + row as f32 * one, long as f32 * one, one);
                        self.p.fill(a, 0.0, Color(0.0, 0.0, 0.0, 1.0));
                    }
                    at += long.max(1);
                }
            }
        }
        let x = panel.x + side + 18.0;
        let room = w - EDGE - x;
        self.p.text("Scan with your phone", r(x, 46.0, room, 20.0), 14.0, Semibold, Left, white(0.97));
        for (i, text) in ["Open the Madara app on it and", "press \"Scan the code\". On an", "iPhone its Camera works too."].into_iter().enumerate() {
            self.p.text(text, r(x, 68.0 + 16.0 * i as f32, room, 16.0), 12.0, Regular, Left, white(0.62));
        }
        let (text, c) = match (now.trouble, &now.phone) {
            (Some(why), _) => (why, Color(1.0, 0.5, 0.45, 1.0)),
            (_, Some(_)) => ("Already linked", GREEN),
            _ => ("Waiting for it…", BLUE),
        };
        self.p.fill(r(x + 1.0, 128.0, 6.0, 6.0), 3.0, c);
        self.p.text(text, r(x + 13.0, 122.0, room - 13.0, 18.0), 12.0, Semibold, Left, c);
        let mut at = x;
        if now.phone.is_some() {
            self.button(r(at, 162.0, 62.0, 30.0), Act::Link, None, "Back", false, zones);
            at += 68.0;
        }
        let text = if now.phone.is_some() { "Unlink" } else { "Turn off" };
        self.button(r(at, 162.0, 74.0, 30.0), Act::Unlink, None, text, false, zones);
    }

    fn shelf(&self, w: f32, zones: &mut Vec<(R, Act)>) {
        let p = &self.phone;
        let list = self.phone_list().map_or(HINT, |l| ROW * toast_page::shown(l.2));
        if let Some(l) = self.phone_list() {
            self.rows(w, l, zones, |i, a, zones| self.file_row(i, &p.now.items[i], a, zones));
        } else {
            let a = r(EDGE - 4.0, TOP + 2.0, w - 2.0 * EDGE + 8.0, HINT - 8.0);
            self.p.fill(a, 16.0, if p.over { Color(BLUE.0, BLUE.1, BLUE.2, 0.2) } else { white(0.05) });
            self.p.outline(a.grow(-0.7), 15.3, 1.4, if p.over { BLUE } else { white(0.16) });
            let (cy, ink) = (a.mid().1, if p.over { 1.0 } else { 0.85 });
            self.p.icon('\u{E898}', r(a.x, cy - 28.0, a.w, 22.0), 17.0, white(ink * 0.8));
            let text = if p.over { "Let go to share" } else { "Drop files, text or links" };
            self.p.text(text, r(a.x, cy - 6.0, a.w, 18.0), 13.0, Semibold, Center, white(ink));
            self.p.text("They show up on your phone", r(a.x, cy + 11.0, a.w, 16.0), 11.5, Regular, Center, white(0.5));
        }
        // Under them: what can be added, and how the phone is.
        let y = TOP + list + 4.0;
        self.button(r(EDGE - 4.0, y, 84.0, 30.0), Act::Paste, Some('\u{E77F}'), "Paste", false, zones);
        self.button(r(EDGE + 86.0, y, 116.0, 30.0), Act::Shot, Some('\u{E7A8}'), "Screenshot", false, zones);
        let x = EDGE + 214.0;
        let room = w - EDGE - 30.0 - x;
        let name = p.now.phone.as_deref().unwrap_or("Phone");
        let (text, c, shade) = match (&p.said, &p.now.coming, p.now.trouble) {
            (Some((said, _)), ..) => (said.clone(), BLUE, 0.9),
            (_, Some((_, part)), _) => (format!("Coming… {:.0}%", part * 100.0), BLUE, 0.9),
            (.., Some(why)) => (why.into(), Color(1.0, 0.5, 0.45, 1.0), 0.9),
            _ if p.now.here => (name.into(), GREEN, 0.8),
            _ => ("App is closed".into(), white(0.35), 0.5),
        };
        if p.said.is_some() {
            // It needs the room of the buttons' other side.
            self.p.text(&text, r(x - 4.0, y, room + 4.0, 30.0), 11.5, Semibold, Left, c);
        } else {
            self.p.fill(r(x, y + 12.0, 6.0, 6.0), 3.0, c);
            self.p.text(&text, r(x + 12.0, y - 0.5, room - 12.0, 30.0), 12.0, Regular, Left, white(shade));
        }
        let a = r(w - EDGE - 24.0, y + 2.0, 26.0, 26.0);
        let hot = self.hot == Some(Act::Link);
        if hot {
            self.p.fill(a, 9.0, white(0.13));
        }
        self.p.icon('\u{ED14}', a, 14.0, white(if hot { 1.0 } else { 0.6 }));
        zones.push((a, Act::Link));
    }

    fn file_row(&self, i: usize, item: &Item, a: R, zones: &mut Vec<(R, Act)>) {
        let hot = matches!(self.hot, Some(Act::File(h) | Act::CopyFile(h) | Act::DropFile(h)) if h == i);
        if hot {
            self.p.fill(a, 14.0, white(0.08));
        }
        zones.push((a, Act::File(i)));
        let cy = a.mid().1;
        let icon = r(a.x + 8.0, cy - 17.0, 34.0, 34.0);
        let bitmap = item.art.as_ref().and_then(|i| self.phone.pics.iter().find(|(a, _)| Arc::ptr_eq(a, i)));
        match bitmap.and_then(|b| b.1.as_ref()) {
            Some(b) => self.p.image(b, icon, 9.0),
            None => {
                self.p.fill(icon, 9.0, white(0.12));
                let sign = match item.kind {
                    Kind::File => '\u{E7C3}',
                    Kind::Text => '\u{E8D2}',
                    Kind::Link => '\u{E71B}',
                };
                self.p.icon(sign, icon, 15.0, white(0.75));
            }
        }
        let x = icon.x + 45.0;
        let second = item.kind != Kind::Text;
        let right = a.x + a.w - if !hot { 10.0 } else if second { 60.0 } else { 33.0 };
        self.p.text(&item.name, r(x, cy - 18.0, right - x, 19.0), 13.0, Semibold, Left, white(0.96));
        let about = match (item.from_phone, item.there) {
            (true, _) => "from your phone",
            (_, true) => "on your phone too",
            _ => "ready for your phone",
        };
        let text = match item.kind {
            _ if hot && item.kind != Kind::File => "Press to copy it".into(),
            Kind::File => format!("{} · {about}", link::size_text(item.size)),
            Kind::Text => format!("Text · {about}"),
            Kind::Link => format!("Link · {about}"),
        };
        self.p.text(&text, r(x, cy, right - x, 17.0), 11.5, Regular, Left, white(0.55));
        if hot {
            let x = r(a.x + a.w - 31.0, cy - 11.0, 22.0, 22.0);
            self.cross(x, self.hot == Some(Act::DropFile(i)));
            zones.push((x, Act::DropFile(i)));
            if !second {
                return;
            }
            let copy = r(x.x - 27.0, cy - 11.0, 22.0, 22.0);
            let on = self.hot == Some(Act::CopyFile(i));
            self.p.fill(copy.grow(-1.0), 10.0, white(if on { 0.24 } else { 0.11 }));
            self.p.icon(if item.kind == Kind::Link { '\u{E8A7}' } else { '\u{E8C8}' }, copy, 11.0, white(if on { 1.0 } else { 0.75 }));
            zones.push((copy, Act::CopyFile(i)));
        }
    }
}
