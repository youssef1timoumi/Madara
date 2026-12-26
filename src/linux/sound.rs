//! Apps and the outputs they play on, by PulseAudio or PipeWire in its place. Both remember
//! by themselves where an app was sent.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::{Context, FlagSet, State};
use libpulse_binding::mainloop::standard::{IterateResult, Mainloop};
use libpulse_binding::operation::{Operation, State as Done};
use libpulse_binding::volume::Volume;

use super::toasts::{Entry, find_icon};
use crate::sound::{Heard, Pictures};

/// Something an app plays: its number, how loud, and on which output.
struct Stream {
    app: String,
    index: u32,
    channels: u8,
}

pub struct Mixer {
    pulse: Option<(Mainloop, Context)>,
    streams: Vec<Stream>,
    main: String,
}

impl Mixer {
    pub fn new() -> Self {
        Self { pulse: connect(), streams: Vec::new(), main: String::new() }
    }

    fn wait<F: ?Sized>(&mut self, give: impl FnOnce(&mut Context) -> Operation<F>) {
        let Some((mainloop, context)) = &mut self.pulse else { return };
        if context.get_state() != State::Ready {
            return;
        }
        let doing = give(context);
        while doing.get_state() == Done::Running {
            if !matches!(mainloop.iterate(true), IterateResult::Success(_)) {
                return;
            }
        }
    }

    /// The outputs, each with its id, its name and whether it's the main one, and the apps
    /// that play or paused.
    pub fn look(&mut self, _: &[(String, String)], pictures: &mut Pictures) -> (Vec<(String, String, bool)>, Vec<Heard>) {
        if self.pulse.as_ref().is_none_or(|p| p.1.get_state() != State::Ready) {
            // The sound server may have started again.
            self.pulse = connect();
        }
        let main = Rc::new(RefCell::new(String::new()));
        let to = main.clone();
        self.wait(|c| c.introspect().get_server_info(move |s| *to.borrow_mut() = s.default_sink_name.as_deref().unwrap_or_default().into()));
        self.main = main.take();
        let sinks = Rc::new(RefCell::new(Vec::new()));
        let to = sinks.clone();
        self.wait(|c| {
            c.introspect().get_sink_info_list(move |s| {
                if let ListResult::Item(s) = s
                    && let Some(id) = &s.name
                {
                    let name = s.description.as_deref().unwrap_or(id).to_string();
                    to.borrow_mut().push((s.index, id.to_string(), name));
                }
            })
        });
        let sinks = sinks.take();
        let found = Rc::new(RefCell::new((Vec::<Heard>::new(), Vec::new(), Vec::new())));
        let (to, places) = (found.clone(), sinks.clone());
        self.wait(|c| {
            c.introspect().get_sink_input_info_list(move |s| {
                let ListResult::Item(s) = s else { return };
                let of = |key: &str| s.proplist.get_str(key).filter(|v| !v.is_empty());
                // What isn't an app's: one output passed on to another, and the desktop's own.
                if s.client.is_none() || of("media.role").as_deref() == Some("event") {
                    return;
                }
                let binary = of("application.process.binary");
                let Some(name) = of("application.name").or(binary.clone()).filter(|n| n != crate::NAME) else { return };
                let (apps, streams, icons) = &mut *to.borrow_mut();
                streams.push(Stream { app: name.clone(), index: s.index, channels: s.volume.len() });
                let on = places.iter().find(|p| p.0 == s.sink).map(|p| p.1.clone());
                let level = s.volume.avg().0 as f32 / Volume::NORMAL.0 as f32;
                let i = apps.iter().position(|a| a.key == name).unwrap_or_else(|| {
                    let ids = ["application.icon_name", "pipewire.access.portal.app_id", "application.id"].map(of);
                    icons.push((name.clone(), ids.into_iter().flatten().chain(binary).chain([name.to_lowercase()]).collect::<Vec<_>>()));
                    apps.push(Heard { key: name.clone(), name, level, sent: on.clone(), ..Default::default() });
                    apps.len() - 1
                });
                if !s.corked && let Some(on) = on {
                    apps[i].level = level;
                    if !apps[i].on.contains(&on) {
                        apps[i].on.push(on);
                    }
                }
            })
        });
        let (apps, streams, icons) = found.take();
        self.streams = streams;
        for (app, names) in icons {
            pictures.entry(app).or_insert_with(|| {
                let file = |n: &String| find_icon(n).or_else(|| find_icon(&Entry::find(n)?.icon));
                let bytes = names.iter().find_map(|n| std::fs::read(file(n)?).ok())?;
                crate::art::decode(&bytes).map(Arc::new)
            });
        }
        (sinks.into_iter().map(|(_, id, name)| (id.clone(), name, id == self.main)).collect(), apps)
    }

    pub fn file(&self, _: &str) -> Option<String> {
        None
    }

    fn numbers(&self, app: &str) -> Vec<(u32, u8)> {
        self.streams.iter().filter(|s| s.app == app).map(|s| (s.index, s.channels)).collect()
    }

    /// Sends an app to an output, or to the main one: whether there was anything to send.
    pub fn send(&mut self, app: &str, to: Option<&str>) -> bool {
        if self.streams.is_empty() {
            self.look(&[], &mut Pictures::new());
        }
        let to = to.map_or(self.main.clone(), String::from);
        let all = self.numbers(app);
        for (index, _) in &all {
            self.wait(|c| c.introspect().move_sink_input_by_name(*index, &to, None));
        }
        !all.is_empty()
    }

    pub fn set_level(&mut self, app: &str, level: f32) {
        for (index, channels) in self.numbers(app) {
            let mut volume = libpulse_binding::volume::ChannelVolumes::default();
            volume.set(channels.clamp(1, 32), Volume((level.clamp(0.0, 1.0) * Volume::NORMAL.0 as f32).round() as u32));
            self.wait(|c| c.introspect().set_sink_input_volume(index, &volume, None));
            if level > 0.0 {
                self.wait(|c| c.introspect().set_sink_input_mute(index, false, None));
            }
        }
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        if let Some((_, context)) = &mut self.pulse {
            context.disconnect();
        }
    }
}

fn connect() -> Option<(Mainloop, Context)> {
    let mut mainloop = Mainloop::new()?;
    let mut context = Context::new(&mainloop, crate::NAME)?;
    context.connect(None, FlagSet::NOAUTOSPAWN, None).ok()?;
    loop {
        match context.get_state() {
            State::Ready => return Some((mainloop, context)),
            State::Failed | State::Terminated => return None,
            _ if matches!(mainloop.iterate(true), IterateResult::Success(_)) => {}
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a sound server that has the outputs `out` and `x`, and `paplay` playing on `out`.
    #[test]
    #[ignore = "needs a sound server"]
    fn moves_live() {
        let mut mixer = Mixer::new();
        let at = |mixer: &mut Mixer| {
            let (outputs, apps) = mixer.look(&[], &mut Pictures::new());
            println!("{outputs:?}");
            apps.iter().for_each(|a| println!("{} on {:?} at {}", a.name, a.on, a.level));
            (apps[0].key.clone(), apps[0].on.clone(), apps[0].level)
        };
        let (app, on, _) = at(&mut mixer);
        assert_eq!(on, ["out"]);
        assert!(mixer.send(&app, Some("x")));
        mixer.set_level(&app, 0.5);
        let (_, on, level) = at(&mut mixer);
        assert!(on == ["x"] && (level - 0.5).abs() < 0.01);
        assert!(mixer.send(&app, None));
        assert_eq!(at(&mut mixer).1, ["out"]);
    }
}
