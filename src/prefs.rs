//! The settings window. It's made when opened and gone when closed, so it costs nothing
//! the rest of the time. Every change shows on the island at once.

use std::cell::RefCell;
use std::sync::atomic::Ordering;

use crate::draw::Align::{Center, Left, Right};
use crate::draw::Face::{Regular, Semibold};
use crate::draw::{Color, Painter, R, r, white};
use crate::settings::{K, ON_TIME, Settings};
pub use crate::sys::prefs::refresh;
use crate::sys::{Rect, start};

pub const SIZE: (f32, f32) = (740.0, 620.0);
const BACK: Color = Color(0.071, 0.071, 0.082, 1.0);
const BLUE: Color = Color(0.36, 0.62, 1.0, 1.0);
const LINE: f32 = 44.0;

enum Row {
    Switch(K, &'static str),
    Choice(K, &'static str, &'static [(&'static str, i32)]),
    Slider(K, &'static str, i32),
    /// Each does something, and none is picked.
    Buttons(K, &'static str, &'static [(&'static str, i32)]),
    /// Less and more, and pressing what it's at sets it back.
    Step(K, &'static str),
}
use Row::*;

/// Without a battery there's nothing to tell of one.
fn has_place(row: &Row, battery: bool) -> bool {
    battery || !matches!(row, Switch(K::Power | K::Percent, _))
}

type Card = (&'static str, &'static [Row]);

const EDGES: &[(&str, i32)] = &[("Top", 0), ("Bottom", 1), ("Left", 2), ("Right", 3)];

const LEFT: &[Card] = &[
    (
        "Look",
        &[
            Choice(K::Floating, "Style", &[("Notch", 0), ("Floating", 1)]),
            Choice(K::Size, "Size", &[("Small", 0), ("Medium", 1), ("Large", 2)]),
            Slider(K::Gap, "Distance from the edge", 24),
            Switch(K::Tint, "Colors from the cover"),
            Switch(K::Clock, "Show the time"),
            Switch(K::Percent, "Battery percentage"),
        ],
    ),
    ("Pages", &[Switch(K::Inbox, "Notifications"), Switch(K::Month, "Calendar"), Switch(K::Sound, "Sound")]),
    ("Lyrics", &[Switch(K::Lyrics, "Show lyrics"), Step(K::Timing, "Timing of this song")]),
];
const RIGHT: &[Card] = &[
    ("Pop up for", &[
        Switch(K::Toasts, "Notifications"),
        #[cfg(windows)]
        Switch(K::Alone, "Hide Windows' own pop-ups"),
        Switch(K::Songs, "Song changes"),
        Switch(K::Volume, "Volume"),
        Switch(K::Power, "Charging"),
        Switch(K::Eyes, "Microphone and camera"),
    ]),
    ("Place", &[Choice(K::Edge, "Edge", EDGES), Buttons(K::Center, "Center it on", EDGES)]),
    ("Behavior", &[
        Choice(K::Click, "Open when", &[("Pointed at", 0), ("Clicked", 1)]),
        Switch(K::FullScreen, "Hide in full screen"),
        Switch(K::Start, crate::sys::START),
    ]),
];

/// What a click on a zone sets a setting to.
#[derive(Clone, Copy, PartialEq)]
enum To {
    Value(i32),
    /// By where in the zone, up to this.
    Slide(i32),
    /// By so much, again and again while it's held.
    By(i32),
}

pub struct Prefs {
    pub p: Painter,
    zones: Vec<(R, K, To)>,
    hot: Option<(K, To)>,
    drag: Option<(R, K, i32)>,
    held: Option<(K, i32)>,
    /// The setting the keyboard is on, once it's used.
    focus: Option<usize>,
}

thread_local! {
    static PREFS: RefCell<Option<Prefs>> = const { RefCell::new(None) };
}

pub fn with<T>(f: impl FnOnce(&mut Prefs) -> T) -> Option<T> {
    PREFS.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Makes what the window shows, until [`close`].
pub fn make(p: Painter) {
    PREFS.with(|s| *s.borrow_mut() = Some(Prefs::new(p)));
}

pub fn close() {
    PREFS.with(|p| p.borrow_mut().take());
}

pub fn is_open() -> bool {
    PREFS.with(|p| p.try_borrow().is_ok_and(|p| p.is_some()))
}

/// Draws it as things are now.
pub fn draw() {
    let (set, start) = (crate::app::current(), start::autostart());
    with(|p| p.draw(&set, start));
}

/// The pointer moved: whether that shows.
pub fn pointer(at: (f32, f32)) -> bool {
    let moved = with(|p| {
        let hot = p.at(at).map(|z| (z.1, z.2));
        let new = hot != p.hot;
        p.hot = hot;
        (new, p.slide(at.0))
    });
    let Some((new, slide)) = moved else { return false };
    if let Some((k, v)) = slide.filter(|(k, v)| crate::app::current().get(*k) != *v) {
        change(k, v);
        return true;
    }
    new
}

pub fn pointer_left() {
    with(|p| (p.hot, p.held) = (None, None));
}

/// The button went down: whether something is dragged, and whether [`again`] is to be
/// called in a while.
pub fn pressed(at: (f32, f32)) -> (bool, bool) {
    let set = crate::app::current();
    let to = with(|p| {
        p.focus = None;
        let (zone, k, to) = p.at(at)?;
        match to {
            To::Value(v) => Some((k, v)),
            To::Slide(max) => {
                p.drag = Some((zone, k, max));
                p.slide(at.0)
            }
            To::By(by) => {
                p.held = Some((k, by));
                Some((k, set.get(k) + by))
            }
        }
    });
    if let Some(Some((k, v))) = to {
        change(k, v);
    }
    with(|p| (p.drag.is_some(), p.held.is_some())).unwrap_or_default()
}

/// The button went up: whether something was dragged.
pub fn released() -> bool {
    with(|p| {
        p.held = None;
        p.drag.take().is_some()
    }) == Some(true)
}

/// Changes what's held down once more: whether to go on.
pub fn again() -> bool {
    let Some(Some((k, by))) = with(|p| p.held) else { return false };
    change(k, crate::app::current().get(k) + by);
    true
}

/// The keys the settings know.
#[derive(Clone, Copy, PartialEq)]
pub enum Key {
    Next,
    Before,
    Less,
    More,
}

pub fn key(key: Key) {
    let (set, start) = (crate::app::current(), start::autostart());
    if let Some(Some((k, v))) = with(|p| p.key(key, &set, start)) {
        change(k, v);
    }
}

fn change(k: K, to: i32) {
    if k == K::Start {
        start::set_autostart(to != 0);
    } else if k == K::Alone && to != 0 && crate::toasts::DENIED.load(Ordering::Relaxed) {
        // They'd show nowhere: the user has to let the island read them first.
        crate::sys::open("ms-settings:privacy-notifications".into());
    } else {
        crate::app::change(|set| {
            // Notifications have to show somewhere.
            match k {
                K::Alone if to != 0 => set.set(K::Toasts, 1),
                K::Toasts if to == 0 => set.set(K::Alone, 0),
                _ => {}
            }
            if k == K::Center {
                set.set(K::Edge, to);
                set.along = 0.5;
            } else {
                if k == K::Edge && set.get(k) != to {
                    set.along = 0.5;
                }
                set.set(k, to);
            }
        });
    }
}

impl Prefs {
    fn new(p: Painter) -> Self {
        Self { p, zones: Vec::new(), hot: None, drag: None, held: None, focus: None }
    }

    fn draw(&mut self, set: &Settings, start: bool) {
        self.zones.clear();
        let all = Rect { left: 0, top: 0, right: self.p.size.0, bottom: self.p.size.1 };
        if self.p.begin(all).is_err() {
            return;
        }
        self.p.fill(r(0.0, 0.0, SIZE.0, SIZE.1), 0.0, BACK);
        let battery = crate::sys::power().battery;
        let mut row = 0;
        for (x, w, cards) in [(20.0, 364.0, LEFT), (400.0, 320.0, RIGHT)] {
            let mut y = 12.0;
            for (name, rows) in cards {
                let rows: Vec<&Row> = rows.iter().filter(|r| has_place(r, battery)).collect();
                self.p.text(name, r(x + 4.0, y, w, 24.0), 12.5, Semibold, Left, white(0.55));
                y += 28.0;
                let card = r(x, y, w, rows.len() as f32 * LINE);
                self.p.fill(card, 16.0, white(0.055));
                for (i, item) in rows.into_iter().enumerate() {
                    let a = r(x, y, w, LINE);
                    if i > 0 {
                        self.p.fill(r(a.x + 16.0, a.y - 0.5, a.w - 32.0, 1.0), 0.0, white(0.06));
                    }
                    if self.focus == Some(row) {
                        self.p.outline(a.grow(-3.0), 13.0, 1.5, BLUE);
                    }
                    self.row(item, a, set, start);
                    row += 1;
                    y += LINE;
                }
                y += 14.0;
            }
        }
        let _ = self.p.end();
    }

    fn row(&mut self, row: &Row, a: R, set: &Settings, start: bool) {
        let right = a.x + a.w - 14.0;
        let (_, cy) = a.mid();
        let label = |p: &Painter, text: &str| {
            p.text(text, r(a.x + 16.0, a.y - 0.5, a.w - 32.0, a.h), 13.5, Regular, Left, white(0.94));
        };
        match *row {
            Switch(k, text) => {
                label(&self.p, text);
                let on = if k == K::Start { start } else { set.on(k) };
                let track = r(right - 40.0, cy - 11.0, 40.0, 22.0);
                let to = To::Value(!on as i32);
                let hot = self.hot == Some((k, to));
                self.p.fill(track, 11.0, if on { BLUE } else { white(if hot { 0.24 } else { 0.17 }) });
                let x = if on { track.x + 21.0 } else { track.x + 3.0 };
                self.p.fill(r(x, cy - 8.0, 16.0, 16.0), 8.0, white(1.0));
                self.zones.push((a, k, to));
            }
            Choice(k, text, options) => {
                label(&self.p, text);
                let size = |s: &str| s.chars().count() as f32 * 6.6 + 20.0;
                let all: f32 = options.iter().map(|o| size(o.0)).sum();
                let mut x = right - all;
                self.p.fill(r(x - 2.0, cy - 15.0, all + 4.0, 30.0), 11.0, white(0.09));
                for (name, value) in options {
                    let b = r(x, cy - 13.0, size(name), 26.0);
                    let picked = set.get(k) == *value;
                    let hot = self.hot == Some((k, To::Value(*value)));
                    if picked {
                        self.p.fill(b, 9.0, BLUE);
                    }
                    let shade = if picked || hot { 1.0 } else { 0.66 };
                    self.p.text(name, b, 12.5, if picked { Semibold } else { Regular }, Center, white(shade));
                    self.zones.push((b, k, To::Value(*value)));
                    x += b.w;
                }
            }
            Slider(k, text, max) => {
                label(&self.p, text);
                // A notch has no distance.
                let live = set.on(K::Floating);
                let fade = if live { 1.0 } else { 0.3 };
                self.p.text(&set.get(k).to_string(), r(right - 22.0, a.y, 22.0, a.h), 13.0, Semibold, Right, white(0.9 * fade));
                let line = r(right - 156.0, cy - 2.5, 122.0, 5.0);
                let part = set.get(k) as f32 / max as f32;
                self.p.fill(line, 2.5, white(0.17));
                self.p.fill(r(line.x, line.y, line.w * part, 5.0), 2.5, Color(BLUE.0, BLUE.1, BLUE.2, fade));
                self.p.fill(r(line.x + line.w * part - 8.0, cy - 8.0, 16.0, 16.0), 8.0, white(if live { 1.0 } else { 0.4 }));
                if live {
                    self.zones.push((r(line.x - 8.0, a.y, line.w + 16.0, a.h), k, To::Slide(max)));
                }
            }
            Buttons(k, text, names) => {
                label(&self.p, text);
                let size = |s: &str| s.chars().count() as f32 * 6.6 + 16.0;
                let mut x = right + 4.0 - names.iter().map(|n| size(n.0) + 4.0).sum::<f32>();
                for (name, value) in names {
                    let (b, to) = (r(x, cy - 13.0, size(name), 26.0), To::Value(*value));
                    self.p.fill(b, 9.0, white(if self.hot == Some((k, to)) { 0.24 } else { 0.13 }));
                    self.p.text(name, b, 12.5, Semibold, Center, white(0.95));
                    self.zones.push((b, k, to));
                    x += b.w + 4.0;
                }
            }
            Step(k, text) => {
                label(&self.p, text);
                let off = (set.get(k) - ON_TIME) as f32 / 10.0;
                let value = match off {
                    0.0 => "On time".into(),
                    o if o > 0.0 => format!("{o:.1} s later"),
                    o => format!("{:.1} s earlier", -o),
                };
                let middle = r(right - 28.0 - 98.0, cy - 14.0, 98.0, 28.0);
                let back = To::Value(ON_TIME);
                let shade = if off == 0.0 { 0.6 } else { 0.95 };
                self.p.text(&value, middle, 12.5, Semibold, Center, white(shade));
                self.zones.push((middle, k, back));
                for (x, by, icon) in [(middle.x - 28.0, -1, '\u{E738}'), (right - 28.0, 1, '\u{E710}')] {
                    let (b, to) = (r(x, cy - 14.0, 28.0, 28.0), To::By(by));
                    self.p.fill(b, 10.0, white(if self.hot == Some((k, to)) { 0.22 } else { 0.13 }));
                    self.p.icon(icon, b, 11.0, white(0.95));
                    self.zones.push((b, k, to));
                }
            }
        }
    }

    fn at(&self, (x, y): (f32, f32)) -> Option<(R, K, To)> {
        self.zones.iter().find(|z| z.0.has((x, y))).copied()
    }

    /// What dragging to `x` sets.
    fn slide(&self, x: f32) -> Option<(K, i32)> {
        let (zone, k, max) = self.drag?;
        let part = ((x - zone.x - 8.0) / (zone.w - 16.0)).clamp(0.0, 1.0);
        Some((k, (part * max as f32).round() as i32))
    }

    /// The change a key makes: some go through the settings, others change one.
    fn key(&mut self, key: Key, set: &Settings, start: bool) -> Option<(K, i32)> {
        let rows: Vec<&Row> = LEFT.iter().chain(RIGHT).flat_map(|c| c.1).filter(|r| has_place(r, crate::sys::power().battery)).collect();
        let n = rows.len();
        match key {
            Key::Before => self.focus = Some(self.focus.map_or(n - 1, |f| (f + n - 1) % n)),
            Key::Next => self.focus = Some(self.focus.map_or(0, |f| (f + 1) % n)),
            Key::Less | Key::More => {
                let step = if key == Key::Less { -1 } else { 1 };
                return Some(match rows[self.focus?] {
                    Switch(K::Start, _) => (K::Start, !start as i32),
                    Switch(k, _) => (*k, !set.on(*k) as i32),
                    Buttons(k, ..) => (*k, set.get(K::Edge)),
                    Slider(k, ..) | Step(k, ..) => (*k, set.get(*k) + step),
                    Choice(k, _, options) => {
                        let i = options.iter().position(|o| o.1 == set.get(*k)).unwrap_or(0) as i32;
                        (*k, options[(i + step).rem_euclid(options.len() as i32) as usize].1)
                    }
                });
            }
        }
        None
    }
}

#[cfg(feature = "snapshot")]
pub fn snapshot(p: Painter, set: &Settings) -> Painter {
    let mut prefs = Prefs::new(p);
    prefs.draw(set, true);
    prefs.p
}

#[cfg(feature = "snapshot")]
pub const CANVAS: (f32, f32) = SIZE;
