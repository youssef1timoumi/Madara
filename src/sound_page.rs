//! The page with the outputs, each with the apps that play on it. An app is dragged to
//! another output; pressing one gives its volume, and pressing an output its icons.

use super::*;
use crate::sound::{KINDS, Sounds};

/// How many outputs are shown at once, the wheel brings the others.
const SHOWN: usize = 4;
const TOP: f32 = 38.0;
const LINE: f32 = 47.0;
const SIDE: f32 = 30.0;
/// An app's icon.
const APP: f32 = 22.0;
const FOOT: f32 = 32.0;
const BLUE: Color = Color(0.36, 0.62, 1.0, 1.0);
/// How long the page waits for the pointer to come back while something is changed on it.
const WAITS: u32 = 3000;

#[derive(Default, PartialEq)]
enum Pick {
    #[default]
    Nothing,
    /// By their key and id, since their places change.
    App(String),
    Output(String),
}

#[derive(Default)]
pub struct SoundPage {
    now: Option<Sounds>,
    /// The first output that's shown.
    first: usize,
    pick: Pick,
    /// Where an app was pressed, and where it's carried since it moved from there.
    from: (f32, f32),
    carried: Option<(f32, f32)>,
    dropped: Option<Instant>,
}

impl SoundPage {
    pub fn arts(&self) -> impl Iterator<Item = &Arc<Art>> {
        self.now.iter().flat_map(|s| &s.apps).filter_map(|a| a.art.as_ref())
    }

    fn outputs(&self) -> usize {
        self.now.as_ref().map_or(0, |s| s.outputs.len())
    }

    /// As many lines as are shown; two of them hold a word on why there are none.
    fn lines(&self) -> usize {
        match self.outputs() {
            0 => 2,
            n => n.min(SHOWN),
        }
    }

    pub fn height(&self) -> f32 {
        TOP + self.lines() as f32 * LINE + FOOT + 18.0
    }

    pub fn forget(&mut self) {
        (self.pick, self.carried, self.dropped) = (Pick::Nothing, None, None);
    }
}

fn line_at(i: usize, w: f32) -> R {
    r(EDGE - 8.0, TOP + i as f32 * LINE, w - 2.0 * EDGE + 16.0, LINE - 4.0)
}

impl Island {
    fn on_sounds(&self) -> bool {
        self.view == View::Open(Page::Sound)
    }

    /// What plays where, unless something is held that this would move away.
    pub fn set_sounds(&mut self, sounds: Option<Sounds>) {
        if matches!(self.drag, Some(Act::App(_) | Act::AppLevel)) {
            return;
        }
        let page = &mut self.sounds;
        page.now = sounds;
        page.first = page.first.min(page.outputs().saturating_sub(SHOWN));
        let gone = match (&page.pick, &page.now) {
            (Pick::Nothing, _) => false,
            (Pick::App(key), Some(s)) => !s.apps.iter().any(|a| a.key == *key),
            (Pick::Output(id), Some(s)) => !s.outputs.iter().any(|o| o.id == *id),
            (_, None) => true,
        };
        if gone {
            page.pick = Pick::Nothing;
        }
        self.load_icons();
        if self.on_sounds() {
            self.retarget();
        }
    }

    pub fn take_sounds(&mut self) -> Option<Sounds> {
        self.sounds.now.take()
    }

    /// How long the open island waits for the pointer that left it, in milliseconds.
    pub fn patience(&self) -> u32 {
        let page = &self.sounds;
        let just = page.dropped.is_some_and(|d| d.elapsed().as_millis() < WAITS as u128);
        if self.on_sounds() && (just || page.pick != Pick::Nothing) { WAITS } else { 280 }
    }

    /// The wheel over more outputs than are shown: whether it was for them.
    pub fn wheel_sounds(&mut self, notches: f32) -> bool {
        let more = self.sounds.outputs().saturating_sub(SHOWN);
        let over = matches!(self.hot, Some(Act::Output(_) | Act::App(_) | Act::Kinds(_)));
        if !self.on_sounds() || (more == 0 || !over) && self.sounds.carried.is_none() {
            return false;
        }
        let to = self.sounds.first as i32 - notches.signum() as i32;
        self.sounds.first = to.clamp(0, more as i32) as usize;
        self.dirty = true;
        true
    }

    pub fn hold_app(&mut self, at: (f32, f32)) {
        (self.sounds.from, self.sounds.carried) = (at, None);
    }

    pub fn carry_app(&mut self, at: (f32, f32)) {
        let from = self.sounds.from;
        if self.sounds.carried.is_some() || (at.0 - from.0).hypot(at.1 - from.1) > 5.0 {
            self.sounds.carried = Some(at);
            self.dirty = true;
        }
    }

    /// The button went up over an app, or with one: at another output it stays there.
    pub fn drop_app(&mut self, i: usize, at: (f32, f32)) {
        self.dirty = true;
        let carried = self.sounds.carried.take().is_some();
        let to = self.output_at(at);
        let Some(app) = self.sounds.now.as_mut().and_then(|s| s.apps.get_mut(i)) else { return };
        if !carried {
            let pick = Pick::App(app.key.clone());
            self.sounds.pick = if self.sounds.pick == pick { Pick::Nothing } else { pick };
            return;
        }
        self.sounds.dropped = Some(Instant::now());
        self.sounds.pick = Pick::Nothing;
        if let Some(to) = to.filter(|to| *to != app.at) {
            // Shown there at once; what became of it follows.
            app.at = to;
            let key = app.key.clone();
            if let Some(s) = &mut self.sounds.now {
                s.stuck = None;
                order(Do::Move(key, s.outputs[to].id.clone()));
            }
        }
    }

    /// Nothing is carried any more, wherever it was.
    #[cfg(windows)]
    pub fn let_app_go(&mut self) {
        self.dirty |= self.sounds.carried.take().is_some();
    }

    fn output_at(&self, at: (f32, f32)) -> Option<usize> {
        self.zones.iter().find_map(|(zone, act)| match act {
            Act::Output(i) if zone.has(at) => Some(*i),
            _ => None,
        })
    }

    pub fn set_app_level(&mut self, part: f32) {
        let Pick::App(key) = &self.sounds.pick else { return };
        if let Some(app) = self.sounds.now.as_mut().and_then(|s| s.apps.iter_mut().find(|a| a.key == *key)) {
            app.level = (part * 100.0).round() / 100.0;
            order(Do::Level(key.clone(), app.level));
        }
    }

    pub fn press_sounds(&mut self, act: Act) {
        self.dirty = true;
        let Some(sounds) = &mut self.sounds.now else { return };
        match act {
            Act::Kinds(i) => {
                let pick = sounds.outputs.get(i).map_or(Pick::Nothing, |o| Pick::Output(o.id.clone()));
                self.sounds.pick = if self.sounds.pick == pick { Pick::Nothing } else { pick };
            }
            Act::Kind(kind) => {
                if let Pick::Output(id) = std::mem::take(&mut self.sounds.pick)
                    && let Some(output) = sounds.outputs.iter_mut().find(|o| o.id == id)
                {
                    output.kind = kind;
                    self.sounds.dropped = Some(Instant::now());
                    order(Do::Kind(id, kind));
                }
            }
            _ => self.sounds.pick = Pick::Nothing,
        }
    }

    pub fn sound_page(&self, w: f32, zones: &mut Vec<(R, Act)>) {
        let page = &self.sounds;
        let Some(s) = page.now.as_ref().filter(|s| !s.outputs.is_empty()) else {
            let (title, text) = match page.now {
                None => ("Looking for your outputs…", ""),
                _ => ("Nothing to play on", "Speakers and headphones show up here"),
            };
            return self.empty(w, page.height(), KINDS[0], title, text);
        };
        let off = self.p.off.get();
        let held = match self.drag {
            Some(Act::App(i)) => page.carried.and_then(|at| Some((s.apps.get(i)?, (at.0 - off.0, at.1 - off.1)))),
            _ => None,
        };
        let mut target = None;
        for (line, i) in (page.first..s.outputs.len()).take(SHOWN).enumerate() {
            let (o, a) = (&s.outputs[i], line_at(line, w));
            let over = held.is_some_and(|(app, at)| a.has(at) && app.at != i);
            if over {
                target = Some(o);
                self.p.fill(a, 14.0, Color(BLUE.0, BLUE.1, BLUE.2, 0.22));
                self.p.outline(a.grow(-0.7), 13.3, 1.4, BLUE);
            } else {
                self.p.fill(a, 14.0, white(0.055));
            }
            zones.push((a, Act::Output(i)));

            let icon = r(a.x + 7.0, a.mid().1 - SIDE / 2.0, SIDE, SIDE);
            let picked = page.pick == Pick::Output(o.id.clone());
            let hot = self.hot == Some(Act::Kinds(i));
            self.p.fill(icon, 10.0, if picked { BLUE } else { white(if hot { 0.24 } else { 0.12 }) });
            self.p.icon(KINDS[o.kind.min(KINDS.len() - 1)], icon, 15.0, white(0.95));
            zones.push((icon, Act::Kinds(i)));

            // The apps, nearer together the more there are.
            let apps: Vec<_> = s.apps.iter().enumerate().filter(|(_, app)| app.at == i).collect();
            let step = (140.0 / (apps.len().max(2) - 1) as f32).min(APP + 9.0);
            let long = if apps.is_empty() { 0.0 } else { APP + step * (apps.len() - 1) as f32 };
            let left = a.x + a.w - 13.0 - long;
            for (n, (j, app)) in apps.iter().enumerate() {
                let b = r(left + n as f32 * step, a.mid().1 - APP / 2.0, APP, APP);
                let act = Act::App(*j);
                let gone = held.is_some_and(|h| h.0.key == app.key);
                let picked = page.pick == Pick::App(app.key.clone());
                let shade = if gone { 0.2 } else if app.quiet && !picked && self.hot != Some(act) { 0.5 } else { 1.0 };
                if n > 0 && step < APP {
                    // Set apart from the one it covers.
                    self.p.fill(b.grow(1.5), APP * 0.27 + 1.5, Color(0.08, 0.08, 0.085, 1.0));
                }
                let alpha = self.p.alpha.replace(self.p.alpha.get() * shade);
                self.app_icon(app.art.as_ref(), &app.name, b);
                self.p.alpha.set(alpha);
                if picked {
                    self.p.outline(b.grow(1.8), APP * 0.27 + 1.8, 1.5, white(0.95));
                }
                // Easier to catch than it's large.
                zones.push((b.grow(4.0), act));
            }

            let x = icon.x + SIDE + 10.0;
            let room = left - 8.0 - x;
            let about = match (o.main, apps.is_empty()) {
                (true, _) => "Main output",
                (_, true) => "Drop an app here",
                _ => "",
            };
            let y = if about.is_empty() { a.y } else { a.y - 8.0 };
            self.p.text(&o.name, r(x, y - 0.5, room, a.h), 13.0, Semibold, Left, white(0.95));
            self.p.text(about, r(x, a.y + 8.5, room, a.h), 11.0, Regular, Left, white(0.5));
        }

        let foot = r(EDGE, TOP + page.lines() as f32 * LINE - 2.0, w - 2.0 * EDGE, FOOT);
        let say = |text: &str| self.p.text(text, foot, 12.0, Regular, Center, white(0.55));
        if let Some((app, at)) = held {
            match target {
                Some(o) => say(&format!("Let go to play {} on {}", app.name, o.name)),
                None => say(&format!("Where should {} play?", app.name)),
            }
            // It stays on the island, however far the pointer goes.
            let half = APP / 2.0 + 2.0;
            let x = at.0.clamp(half + 4.0, w - half - 4.0);
            let y = at.1.clamp(half + 4.0, (page.height() - half - 4.0).max(half + 4.0));
            let b = r(x - half, y - half, 2.0 * half, 2.0 * half);
            self.p.fill(b.grow(2.0), 9.0, Color(0.0, 0.0, 0.0, 0.5));
            return self.app_icon(app.art.as_ref(), &app.name, b);
        }
        let hovered = match self.hot {
            Some(Act::App(i)) => s.apps.get(i),
            _ => None,
        };
        match (&page.pick, hovered) {
            (Pick::App(key), None) if let Some(app) = s.apps.iter().find(|a| a.key == *key) => {
                self.app_volume(&app.name, app.level, foot, zones)
            }
            (Pick::App(key), Some(app)) if app.key == *key => self.app_volume(&app.name, app.level, foot, zones),
            (Pick::Output(id), None) if let Some(o) = s.outputs.iter().find(|o| o.id == *id) => {
                let step = 36.0;
                let left = w / 2.0 - step * KINDS.len() as f32 / 2.0;
                for (kind, icon) in KINDS.into_iter().enumerate() {
                    let b = r(left + step * kind as f32 + 3.0, foot.y + 3.0, SIDE, 26.0);
                    let hot = self.hot == Some(Act::Kind(kind));
                    self.p.fill(b, 9.0, if o.kind == kind { BLUE } else { white(if hot { 0.24 } else { 0.1 }) });
                    self.p.icon(icon, b, 14.0, white(0.95));
                    zones.push((b, Act::Kind(kind)));
                }
            }
            (_, Some(app)) => say(&match app.quiet {
                true => format!("{} · quiet now", app.name),
                false => format!("{} · {}%", app.name, (app.level * 100.0).round()),
            }),
            _ => match &s.stuck {
                Some(name) => say(&format!("{name} stayed: pause and play it, or see its settings")),
                None if s.apps.is_empty() => say("Apps show up here when they play"),
                None if s.outputs.len() > SHOWN => say("Drag an app to another output, scroll for more"),
                None if s.outputs.len() < 2 => say("Plug in another output to move apps to it"),
                None => say("Drag an app to another output"),
            },
        }
    }

    fn app_volume(&self, name: &str, level: f32, foot: R, zones: &mut Vec<(R, Act)>) {
        let cy = foot.mid().1;
        let near = self.hot == Some(Act::AppLevel) || self.drag == Some(Act::AppLevel);
        self.p.text(name, r(foot.x, foot.y - 0.5, 104.0, foot.h), 12.5, Semibold, Left, white(0.95));
        let line = r(foot.x + 114.0, cy, foot.w - 114.0 - 46.0, 0.0);
        let thick = if near { 7.0 } else { 5.0 };
        self.bar(r(line.x, cy - thick / 2.0, line.w, thick), level, white(0.95));
        let percent = format!("{}%", (level * 100.0).round());
        self.p.text(&percent, r(foot.x + foot.w - 40.0, foot.y - 0.5, 40.0, foot.h), 12.5, Semibold, Right, white(0.9));
        zones.push((r(line.x, cy - 12.0, line.w, 24.0), Act::AppLevel));
    }

    #[cfg(feature = "snapshot")]
    pub fn demo_sounds(&mut self, sounds: Sounds, pick: u8) {
        self.sounds.pick = match pick {
            1 => Pick::App(sounds.apps[0].key.clone()),
            2 => Pick::Output(sounds.outputs[0].id.clone()),
            _ => Pick::Nothing,
        };
        self.set_sounds(Some(sounds));
        if pick == 3 {
            // An app on its way to the second output.
            self.frame();
            self.drag = Some(Act::App(0));
            self.sounds.carried = self.zones.iter().find(|z| z.1 == Act::Output(1)).map(|z| z.0.mid());
        }
    }
}
