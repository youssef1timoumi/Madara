//! PulseAudio, or PipeWire in its place. Its own thread writes what it hears of into the
//! numbers here.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::subscribe::{Facility, InterestMaskSet};
use libpulse_binding::context::{Context, FlagSet, State};
use libpulse_binding::def::BufferAttr;
use libpulse_binding::mainloop::threaded::Mainloop;
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::{self, PeekResult, Stream};
use libpulse_binding::volume::{ChannelVolumes, Volume};

use crate::audio::{Event, Tell};

const SPEAKERS: &str = "@DEFAULT_SINK@";
const HEARD: &str = "@DEFAULT_MONITOR@";

static LEVEL: AtomicU32 = AtomicU32::new(0);
static MUTED: AtomicBool = AtomicBool::new(false);
static CHANNELS: AtomicU32 = AtomicU32::new(2);
static PEAK: AtomicU32 = AtomicU32::new(0);
/// The microphones that are in use.
static MICS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

struct Pulse {
    mainloop: Mainloop,
    context: Rc<RefCell<Context>>,
    /// Open only while the bars move.
    ear: Option<Rc<RefCell<Stream>>>,
}

pub struct Audio {
    pulse: RefCell<Option<Pulse>>,
    tell: Option<Tell>,
    /// The first volume heard of is no change of it.
    known: bool,
    pub level: f32,
    pub muted: bool,
}

impl Audio {
    pub fn silent() -> Self {
        Self { pulse: RefCell::new(None), tell: None, known: false, level: 0.6, muted: false }
    }

    pub fn new(tell: Tell) -> Self {
        let mut audio = Self::silent();
        audio.tell = Some(tell);
        audio.reopen();
        audio
    }

    /// Connects, also again after the sound server went away.
    pub fn reopen(&mut self) {
        self.close();
        self.known = false;
        if let Some(tell) = &self.tell {
            *self.pulse.borrow_mut() = Pulse::open(tell.clone());
        }
    }

    fn close(&self) {
        self.rest();
        if let Some(mut p) = self.pulse.borrow_mut().take() {
            p.mainloop.lock();
            p.context.borrow_mut().set_state_callback(None);
            p.context.borrow_mut().disconnect();
            p.mainloop.unlock();
            p.mainloop.stop();
        }
    }

    /// Reads the volume: whether it's another than before.
    pub fn refresh(&mut self) -> bool {
        let new = (f32::from_bits(LEVEL.load(Relaxed)), MUTED.load(Relaxed));
        let changed = (self.level - new.0).abs() > 0.001 || self.muted != new.1;
        (self.level, self.muted) = new;
        changed && std::mem::replace(&mut self.known, true)
    }

    fn order(&self, give: impl FnOnce(&Context)) {
        if let Some(p) = self.pulse.borrow_mut().as_mut() {
            p.mainloop.lock();
            if p.context.borrow().get_state() == State::Ready {
                give(&p.context.borrow());
            }
            p.mainloop.unlock();
        }
    }

    pub fn set(&mut self, level: f32) {
        self.level = level.clamp(0.0, 1.0);
        let unmute = self.muted && self.level > 0.0;
        self.muted &= self.level == 0.0;
        // What's heard of it is no news then.
        LEVEL.store(self.level.to_bits(), Relaxed);
        MUTED.store(self.muted, Relaxed);
        self.order(|c| {
            let mut volume = ChannelVolumes::default();
            let one = Volume((self.level * Volume::NORMAL.0 as f32).round() as u32);
            volume.set(CHANNELS.load(Relaxed).clamp(1, 32) as u8, one);
            let mut to = c.introspect();
            to.set_sink_volume_by_name(SPEAKERS, &volume, None);
            if unmute {
                to.set_sink_mute_by_name(SPEAKERS, false, None);
            }
        });
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        MUTED.store(self.muted, Relaxed);
        self.order(|c| {
            c.introspect().set_sink_mute_by_name(SPEAKERS, self.muted, None);
        });
    }

    pub fn mute_mic(&self, on: bool) {
        let mics = MICS.lock().unwrap().clone();
        self.order(|c| {
            for mic in mics {
                c.introspect().set_source_mute_by_index(mic, on, None);
            }
        });
    }

    pub fn peak(&self) -> f32 {
        if let Some(p) = self.pulse.borrow_mut().as_mut()
            && p.ear.is_none()
        {
            p.mainloop.lock();
            if p.context.borrow().get_state() == State::Ready {
                p.ear = listen(&mut p.context.borrow_mut());
            }
            p.mainloop.unlock();
        }
        f32::from_bits(PEAK.load(Relaxed))
    }

    /// Stops listening until the next [`Self::peak`].
    pub fn rest(&self) {
        if let Some(p) = self.pulse.borrow_mut().as_mut()
            && let Some(ear) = p.ear.take()
        {
            p.mainloop.lock();
            ear.borrow_mut().set_read_callback(None);
            let _ = ear.borrow_mut().disconnect();
            drop(ear);
            p.mainloop.unlock();
        }
        PEAK.store(0, Relaxed);
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.close();
    }
}

impl Pulse {
    fn open(tell: Tell) -> Option<Self> {
        let mut mainloop = Mainloop::new()?;
        let context = Rc::new(RefCell::new(Context::new(&mainloop, crate::NAME)?));
        // Called on Pulse's thread, but only while it holds the lock that's also taken here.
        let at = Rc::downgrade(&context);
        let state = Box::new(move || {
            let Some(context) = at.upgrade() else { return };
            // Borrowed only for reading: the state can change inside of a call made here.
            let context = context.as_ptr();
            match unsafe { (*context).get_state() } {
                State::Ready => {
                    let context = unsafe { &mut *context };
                    let (inner, tell) = (at.clone(), tell.clone());
                    ask(context, tell.clone());
                    ask_mics(context);
                    context.set_subscribe_callback(Some(Box::new(move |what, _, _| {
                        let Some(context) = inner.upgrade() else { return };
                        let context = unsafe { &*context.as_ptr() };
                        match what {
                            Some(Facility::Sink | Facility::Server) => ask(context, tell.clone()),
                            Some(Facility::Source | Facility::SourceOutput) => ask_mics(context),
                            _ => {}
                        }
                    })));
                    let mics = InterestMaskSet::SOURCE | InterestMaskSet::SOURCE_OUTPUT;
                    context.subscribe(InterestMaskSet::SINK | InterestMaskSet::SERVER | mics, |_| {});
                }
                State::Failed => tell(Event::Device),
                _ => {}
            }
        });
        context.borrow_mut().set_state_callback(Some(state));
        // Waits for a sound server that isn't there yet.
        context.borrow_mut().connect(None, FlagSet::NOFAIL, None).ok()?;
        mainloop.start().ok()?;
        Some(Self { mainloop, context, ear: None })
    }
}

/// Reads the speakers' volume.
fn ask(context: &Context, tell: Tell) {
    context.introspect().get_sink_info_by_name(SPEAKERS, move |sink| {
        if let ListResult::Item(sink) = sink {
            let level = sink.volume.avg().0 as f32 / Volume::NORMAL.0 as f32;
            CHANNELS.store(sink.volume.len() as u32, Relaxed);
            LEVEL.store(level.to_bits(), Relaxed);
            MUTED.store(sink.mute, Relaxed);
            tell(Event::Volume { ours: false });
        }
    });
}

/// Reads who records from a microphone. What the speakers play can be recorded as well, which
/// isn't listening.
fn ask_mics(context: &Context) {
    let (outputs, mut mics) = (context.introspect(), Vec::new());
    context.introspect().get_source_info_list(move |source| match source {
        ListResult::Item(s) if s.monitor_of_sink.is_none() => mics.push((s.index, s.mute)),
        ListResult::Item(_) => {}
        ListResult::End | ListResult::Error => {
            let (mics, mut used, mut names) = (std::mem::take(&mut mics), Vec::new(), Vec::new());
            outputs.get_source_output_info_list(move |output| match output {
                ListResult::Item(o) => {
                    let Some(mic) = mics.iter().find(|m| m.0 == o.source && !o.corked) else { return };
                    let app = o.proplist.get_str("application.name").filter(|n| !n.is_empty());
                    let app = app.or(o.name.as_ref().map(|n| n.to_string())).unwrap_or_else(|| "An app".into());
                    if app != crate::NAME {
                        used.push(*mic);
                        names.push(app);
                    }
                }
                ListResult::End | ListResult::Error => {
                    let muted = !used.is_empty() && used.iter().all(|m| m.1);
                    *MICS.lock().unwrap() = used.iter().map(|m| m.0).collect();
                    let names = std::mem::take(&mut names);
                    crate::watch::set(|now| (now.mic, now.muted) = (names, muted));
                }
            });
        }
    });
}

/// Hears how loud the speakers are, as one number 25 times a second.
fn listen(context: &mut Context) -> Option<Rc<RefCell<Stream>>> {
    let spec = Spec { format: Format::FLOAT32NE, channels: 1, rate: 25 };
    let ear = Rc::new(RefCell::new(Stream::new(context, "Loudness", &spec, None)?));
    let at = Rc::downgrade(&ear);
    ear.borrow_mut().set_read_callback(Some(Box::new(move |_| {
        let Some(ear) = at.upgrade() else { return };
        let ear = unsafe { &mut *ear.as_ptr() };
        let mut loud = 0f32;
        while let Ok(got) = ear.peek() {
            match got {
                PeekResult::Data(data) => {
                    loud = data.as_chunks::<4>().0.iter().map(|b| f32::from_ne_bytes(*b).abs()).fold(loud, f32::max);
                }
                PeekResult::Hole(_) => {}
                PeekResult::Empty => break,
            }
            let _ = ear.discard();
        }
        PEAK.store(loud.min(1.0).to_bits(), Relaxed);
    })));
    let part = BufferAttr { maxlength: u32::MAX, fragsize: 4, ..Default::default() };
    let flags = stream::FlagSet::PEAK_DETECT | stream::FlagSet::ADJUST_LATENCY | stream::FlagSet::DONT_INHIBIT_AUTO_SUSPEND;
    ear.borrow_mut().connect_record(Some(HEARD), Some(&part), flags).ok()?;
    Some(ear)
}
