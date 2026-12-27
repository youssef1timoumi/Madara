//! The switches: a row under the player, and the one for Wi-Fi beside the date elsewhere.

use super::*;
use crate::controls::{self, Switches, What};

const ROW: f32 = 38.0;
const ROUND: f32 = 28.0;
const STEP: f32 = 36.0;

fn icon(what: What) -> char {
    match what {
        What::Wifi => '\u{E701}',
        What::Bluetooth => '\u{E702}',
        What::Hotspot => '\u{E704}',
        What::Flight => '\u{E709}',
    }
}

impl Island {
    pub fn set_controls(&mut self, now: Option<Switches>) {
        if self.drag == Some(Act::Light) {
            return;
        }
        self.controls = now;
        if matches!(self.view, View::Open(_)) {
            self.retarget();
        }
    }

    /// The room the row takes.
    pub(super) fn controls_room(&self) -> f32 {
        let any = self.set.on(K::Controls) && self.controls.as_ref().is_some_and(Switches::any);
        if any { ROW } else { 0.0 }
    }

    pub(super) fn turn_control(&mut self, what: What) {
        let Some(s) = &mut self.controls else { return };
        // Shown at once; what became of it follows.
        let on = match what {
            What::Wifi => !s.wifi.unwrap_or(false),
            What::Bluetooth => !s.bluetooth.unwrap_or(false),
            What::Hotspot => !s.hotspot.unwrap_or(false),
            What::Flight => !s.flight,
        };
        s.trouble = None;
        match what {
            What::Wifi => s.wifi = Some(on),
            What::Bluetooth => s.bluetooth = Some(on),
            What::Hotspot => s.hotspot = Some(on),
            What::Flight => {
                s.flight = on;
                if on {
                    s.wifi = s.wifi.map(|_| false);
                    s.bluetooth = s.bluetooth.map(|_| false);
                }
            }
        }
        if s.wifi == Some(false) {
            s.network.clear();
        }
        // Windows stays in flight mode when one of them is turned on again.
        if !cfg!(windows) {
            s.flight &= s.wifi != Some(true) && s.bluetooth != Some(true);
        }
        controls::order(controls::Do::Turn(what, on));
        self.dirty = true;
    }

    pub(super) fn set_light(&mut self, part: f32) {
        if let Some(light) = self.controls.as_mut().and_then(|s| s.light.as_mut()) {
            // Never so dark that the way back can't be seen.
            let to = (part * 100.0).round().clamp(1.0, 100.0) / 100.0;
            if *light != to {
                *light = to;
                controls::order(controls::Do::Light(to));
            }
            self.dirty = true;
        }
    }

    /// The wheel over the brightness: whether it was for that.
    pub(super) fn wheel_light(&mut self, notches: f32) -> bool {
        let light = self.controls.as_ref().and_then(|s| s.light).filter(|_| self.hot == Some(Act::Light));
        light.map(|l| self.set_light(l + notches * 0.05)).is_some()
    }

    /// Turns Wi-Fi on and off from the pages without the row, left of `right`.
    pub(super) fn wifi_button(&self, right: f32, cy: f32, zones: &mut Vec<(R, Act)>) {
        let Some(on) = self.controls.as_ref().and_then(|s| s.wifi).filter(|_| self.set.on(K::Controls)) else { return };
        let (a, act) = (r(right - 22.0, cy - 11.0, 22.0, 22.0), Act::Switch(What::Wifi));
        let hot = self.hot == Some(act);
        if hot {
            self.p.fill(a, 11.0, white(0.13));
        }
        self.p.icon(icon(What::Wifi), a, 13.5, white(if on { 0.95 } else if hot { 0.6 } else { 0.32 }));
        if !on {
            self.crossed(a, 0.5);
        }
        zones.push((a, act));
    }

    /// A line through an icon that's off.
    fn crossed(&self, a: R, shade: f32) {
        let ((x, y), d) = (a.mid(), 5.5);
        self.p.shape(&[(x - d, y - d), (x + d, y + d)], 0.8, white(shade));
    }

    /// The row, from `y` down. While one is pointed at its name is where the brightness was.
    pub(super) fn controls_row(&self, w: f32, y: f32, zones: &mut Vec<(R, Act)>) {
        let Some(s) = self.controls.as_ref().filter(|_| self.controls_room() > 0.0) else { return };
        let on_off = |on: bool| if on { "On" } else { "Off" };
        let mut all = Vec::new();
        if let Some(on) = s.wifi {
            let about = if on && !s.network.is_empty() { &s.network } else { on_off(on) };
            all.push((What::Wifi, "Wi-Fi", on, about));
        }
        all.extend(s.bluetooth.map(|on| (What::Bluetooth, "Bluetooth", on, "Open settings")));
        all.extend(s.hotspot.map(|on| (What::Hotspot, "Hotspot", on, on_off(on))));
        all.extend(s.radios().then_some((What::Flight, "Flight mode", s.flight, on_off(s.flight))));

        let cy = y + ROW / 2.0;
        // Without a brightness there's room to always say how Wi-Fi is.
        let mut told = all.first().filter(|_| s.light.is_none());
        for (i, one) in all.iter().enumerate() {
            let (what, _, on, _) = *one;
            let a = r(EDGE + STEP * i as f32, cy - ROUND / 2.0, ROUND, ROUND);
            let act = if what == What::Bluetooth { Act::Bluetooth } else { Act::Switch(what) };
            let hot = self.hot == Some(act);
            let (back, ink) = match (on, hot) {
                (true, false) => (white(0.92), Color(0.1, 0.1, 0.11, 1.0)),
                (true, true) => (white(1.0), Color(0.0, 0.0, 0.0, 1.0)),
                (false, false) => (white(0.11), white(0.62)),
                (false, true) => (white(0.2), white(0.9)),
            };
            self.p.fill(a, ROUND / 2.0, back);
            self.p.icon(icon(what), a, 13.5, ink);
            // No gaps between them, or the name would come and go on the way.
            zones.push((a.grow((STEP - ROUND) / 2.0), act));
            told = if hot { Some(one) } else { told };
        }
        let x = EDGE + if all.is_empty() { 0.0 } else { STEP * all.len() as f32 + 8.0 };
        let right = w - EDGE;
        if let Some((what, name, _, about)) = told.filter(|_| self.drag != Some(Act::Light)) {
            let (about, shade) = match s.trouble {
                Some((t, why)) if t == *what => (why, 0.95),
                _ => (*about, 0.55),
            };
            let long = self.p.measure(name, 12.5, Semibold) + 8.0;
            self.p.text(name, r(x, cy - 9.5, long, 18.0), 12.5, Semibold, Left, white(0.95));
            self.p.text(about, r(x + long, cy - 9.5, right - x - long, 18.0), 12.5, Regular, Left, white(shade));
        } else if let Some(light) = s.light {
            let near = self.hot == Some(Act::Light) || self.drag == Some(Act::Light);
            self.p.icon('\u{E706}', r(x, cy - 11.0, 22.0, 22.0), 14.0, white(if near { 1.0 } else { 0.75 }));
            let line = r(x + 29.0, cy, right - x - 29.0 - 42.0, 0.0);
            let thick = if near { 6.0 } else { 4.0 };
            self.bar(r(line.x, cy - thick / 2.0, line.w, thick), light, white(if near { 1.0 } else { 0.8 }));
            let percent = format!("{}%", (light * 100.0).round());
            self.p.text(&percent, r(right - 40.0, cy - 9.5, 40.0, 18.0), 11.5, Regular, Right, white(0.7));
            zones.push((r(line.x, cy - 12.0, line.w, 24.0), Act::Light));
        }
    }
}
