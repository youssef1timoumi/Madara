//! Wi-Fi, Bluetooth, the hotspot, flight mode and the screen's brightness. They're looked at
//! when the island opens and when one was pressed; the rest of the time nothing runs.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::sys::controls::Controls;

/// How things are. What this computer doesn't have is none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Switches {
    pub wifi: Option<bool>,
    /// The network it's connected to.
    pub network: String,
    pub bluetooth: Option<bool>,
    pub hotspot: Option<bool>,
    /// Flight mode, the system's own where it has one.
    pub flight: bool,
    /// How bright the screen is: 0 to 1.
    pub light: Option<f32>,
    /// What couldn't be done, and why in a word or two.
    pub trouble: Option<(What, &'static str)>,
}

impl Switches {
    pub fn radios(&self) -> bool {
        self.wifi.is_some() || self.bluetooth.is_some()
    }

    pub fn any(&self) -> bool {
        self.radios() || self.light.is_some()
    }

    fn silent(&self) -> bool {
        self.radios() && self.wifi != Some(true) && self.bluetooth != Some(true)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Wifi,
    Bluetooth,
    Hotspot,
    Flight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Look,
    Turn(What, bool),
    Light(f32),
}

/// After something was turned on or off, what became of it is looked at so many
/// milliseconds later.
const AFTER: [u64; 3] = [800, 2500, 5000];

static TO: OnceLock<Sender<Do>> = OnceLock::new();
pub static NOW: Mutex<Option<Switches>> = Mutex::new(None);

pub fn order(what: Do) {
    if let Some(to) = TO.get() {
        let _ = to.send(what);
    }
}

/// Flight mode where the system has none of its own: everything off.
#[derive(Default)]
struct Flight {
    /// What it turned off, to turn it on again after.
    was: Option<(bool, bool)>,
    on: bool,
}

impl Flight {
    /// What has to be turned on or off for it.
    fn turn(&mut self, on: bool, now: &Switches) -> Vec<(What, bool)> {
        self.on = on;
        let has = [(What::Wifi, now.wifi), (What::Bluetooth, now.bluetooth)];
        let (wifi, bluetooth) = if on {
            self.was = Some((now.wifi == Some(true), now.bluetooth == Some(true)));
            return has.into_iter().filter(|h| h.1 == Some(true)).map(|h| (h.0, false)).collect();
        } else {
            // Everything, if nothing was on before or that isn't known.
            self.was.take().filter(|b| b.0 || b.1).unwrap_or((true, true))
        };
        let back = |what| if what == What::Wifi { wifi } else { bluetooth };
        has.into_iter().filter(|h| h.1 == Some(false) && back(h.0)).map(|h| (h.0, true)).collect()
    }

    /// One of them was turned on by itself, which ends it.
    fn end(&mut self) {
        *self = Self::default();
    }

    /// Whether it's on: all is off, by it or because there's no other way for all to be off.
    /// Until what was turned has `settled`, it's as it was asked to be.
    fn is_on(&mut self, now: &Switches, settled: bool) -> bool {
        if settled {
            self.was = self.was.filter(|_| now.silent());
            self.on = now.silent() && (self.was.is_some() || (now.wifi.is_some() && now.bluetooth.is_some()));
        }
        self.on
    }
}

pub fn start(changed: impl Fn() + Send + 'static) {
    let (tx, rx) = channel();
    let _ = TO.set(tx);
    order(Do::Look);
    std::thread::spawn(move || {
        let (mut flight, mut trouble) = (Flight::default(), None);
        let mut later: Vec<Instant> = Vec::new();
        // Wi-Fi was just turned on, and may need help to find its network.
        let mut joins = false;
        loop {
            let first = match later.first() {
                Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let first = match first {
                Ok(what) => what,
                Err(RecvTimeoutError::Timeout) => {
                    later.remove(0);
                    Do::Look
                }
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let (mut light, mut look) = (None, false);
            let controls = Controls::new();
            for what in std::iter::once(first).chain(rx.try_iter()) {
                let Do::Turn(what, on) = what else {
                    match what {
                        // Only the last while the slider moves.
                        Do::Light(part) => light = Some(part),
                        _ => look = true,
                    }
                    continue;
                };
                let all = match what {
                    What::Flight if controls.flight().is_some() => vec![(what, on)],
                    What::Flight => flight.turn(on, &controls.look()),
                    _ => {
                        if on {
                            flight.end();
                        }
                        vec![(what, on)]
                    }
                };
                trouble = None;
                for (one, on) in all {
                    if let Err(why) = controls.turn(one, on) {
                        trouble = Some((what, why));
                    }
                    joins = match one {
                        What::Wifi => on,
                        What::Flight => !on,
                        _ => joins,
                    };
                }
                later = AFTER.iter().map(|ms| Instant::now() + Duration::from_millis(*ms)).collect();
                // At once it may still say what was before.
                look = trouble.is_some();
            }
            if let Some(part) = light {
                controls.set_light(part);
            }
            if !look {
                continue;
            }
            let mut now = controls.look();
            if joins && later.len() < 2 {
                joins = false;
                if now.wifi == Some(true) && now.network.is_empty() {
                    // The system usually connects by itself; if not, to the nearest it knows.
                    controls.join();
                    later.push(Instant::now() + Duration::from_millis(AFTER[2]));
                }
            }
            now.flight = controls.flight().unwrap_or_else(|| flight.is_on(&now, later.is_empty()));
            now.trouble = trouble;
            let news = NOW.lock().unwrap().replace(now.clone()) != Some(now);
            // A switch that was shown turned already may not have.
            if news || trouble.is_some() || later.is_empty() {
                changed();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(wifi: Option<bool>, bluetooth: Option<bool>) -> Switches {
        Switches { wifi, bluetooth, ..Default::default() }
    }

    #[test]
    fn flight_mode_brings_back_what_was_on() {
        let mut f = Flight::default();
        assert_eq!(f.turn(true, &now(Some(true), Some(false))), [(What::Wifi, false)]);
        let off = now(Some(false), Some(false));
        assert!(f.is_on(&off, true));
        assert_eq!(f.turn(false, &off), [(What::Wifi, true)]);
        // Nothing known: all of it.
        assert_eq!(f.turn(false, &off), [(What::Wifi, true), (What::Bluetooth, true)]);
        // Only what's there.
        assert_eq!(f.turn(true, &now(None, Some(true))), [(What::Bluetooth, false)]);
        assert_eq!(f.turn(false, &now(None, Some(false))), [(What::Bluetooth, true)]);
    }

    #[test]
    fn flight_mode_waits_for_slow_switches() {
        let (on, off) = (now(Some(true), Some(true)), now(Some(false), Some(false)));
        let mut f = Flight::default();
        f.turn(true, &on);
        // They haven't followed yet.
        assert!(f.is_on(&on, false));
        assert!(f.is_on(&off, true));
        assert_eq!(f.turn(false, &off).len(), 2);
        assert!(!f.is_on(&off, false));
        assert!(!f.is_on(&on, true));
        // It didn't work at all.
        f.turn(true, &on);
        assert!(!f.is_on(&on, true));
        f.turn(true, &on);
        f.end();
        assert!(!f.is_on(&off, false));
    }

    #[test]
    fn wifi_that_is_off_is_not_flight_mode() {
        let mut f = Flight::default();
        // Nothing else to turn off, so only when asked for.
        assert!(!f.is_on(&now(Some(false), None), true));
        f.turn(true, &now(Some(true), None));
        assert!(f.is_on(&now(Some(false), None), true));
        // Turned on by itself, it's over.
        assert!(!f.is_on(&now(Some(true), None), true));
        assert!(!f.is_on(&now(Some(false), None), true));
        assert!(!f.is_on(&now(Some(false), Some(true)), true));
        assert!(f.is_on(&now(Some(false), Some(false)), true));
        assert!(!f.is_on(&now(None, None), true));
    }
}
