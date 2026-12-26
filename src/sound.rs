//! Which app plays on which output. It's only looked at while its page is open: the rest of
//! the time nothing runs for it.

use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::art::Art;
use crate::settings::dir;
use crate::sys::sound::Mixer;

/// How often what plays is looked at while it's shown.
const EVERY: Duration = Duration::from_millis(1000);
/// How long an app gets to follow to another output.
const FOLLOWS: Duration = Duration::from_millis(4500);
/// How many moved apps are remembered.
const APPS: usize = 12;

/// What an output can be, with its icon.
pub const KINDS: [char; 8] =
    ['\u{E7F5}', '\u{E7F6}', '\u{F4C0}', '\u{E95B}', '\u{E7F4}', '\u{E977}', '\u{E95D}', '\u{E702}'];

#[derive(Clone, PartialEq, Debug)]
pub struct Output {
    pub id: String,
    pub name: String,
    /// Where everything plays that wasn't moved.
    pub main: bool,
    /// One of [`KINDS`].
    pub kind: usize,
}

#[derive(Clone)]
pub struct App {
    pub key: String,
    pub name: String,
    pub art: Option<Arc<Art>>,
    /// The output it's on.
    pub at: usize,
    pub level: f32,
    /// It plays nothing at the moment.
    pub quiet: bool,
}

#[derive(Clone, Default)]
pub struct Sounds {
    pub outputs: Vec<Output>,
    pub apps: Vec<App>,
    /// An app that stayed where it was: it has an output of its own choice.
    pub stuck: Option<String>,
}

/// An app as the system has it.
#[derive(Clone, Default)]
pub struct Heard {
    pub key: String,
    pub name: String,
    /// The outputs it plays on right now.
    pub on: Vec<String>,
    /// The output it was sent to.
    pub sent: Option<String>,
    pub level: f32,
}

pub type Pictures = HashMap<String, Option<Arc<Art>>>;

pub enum Do {
    Look,
    Watch(bool),
    /// An app, by its key, to an output.
    Move(String, String),
    Level(String, f32),
    Kind(String, usize),
}

static TO: OnceLock<Sender<Do>> = OnceLock::new();
pub static NOW: Mutex<Option<Sounds>> = Mutex::new(None);

pub fn order(what: Do) {
    if let Some(to) = TO.get() {
        let _ = to.send(what);
    }
}

pub fn start(changed: impl Fn() + Send + 'static) {
    let (tx, rx) = channel();
    let _ = TO.set(tx);
    std::thread::spawn(move || {
        let mut mixer: Option<Mixer> = None;
        let (mut kept, mut pictures) = (Kept::load(), Pictures::new());
        let (mut watch, mut sent) = (false, HashMap::<String, Sent>::new());
        loop {
            let first = match watch {
                true => rx.recv_timeout(EVERY),
                false => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let first = match first {
                Ok(what) => Some(what),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let mut look = first.is_none();
            let mut levels = BTreeMap::new();
            for what in first.into_iter().chain(rx.try_iter()) {
                match what {
                    Do::Look => look = true,
                    Do::Watch(on) => (watch, look) = (on, look || on),
                    // Only the last while a slider moves.
                    Do::Level(app, level) => drop(levels.insert(app, level)),
                    Do::Kind(output, kind) => {
                        kept.kinds.insert(output, kind);
                        kept.save();
                        look = true;
                    }
                    Do::Move(app, to) => {
                        let main = NOW.lock().unwrap().as_ref().is_some_and(|s| s.outputs.iter().any(|o| o.main && o.id == to));
                        let mixer = mixer.get_or_insert_with(Mixer::new);
                        // To the main output is to wherever that is.
                        if mixer.send(&app, (!main).then_some(to.as_str())) {
                            sent.insert(app.clone(), Sent { to, since: Instant::now() });
                        }
                        if let Some(file) = mixer.file(&app) {
                            kept.remember(file, app);
                            kept.save();
                        }
                        look = true;
                    }
                }
            }
            for (app, level) in levels {
                mixer.get_or_insert_with(Mixer::new).set_level(&app, level);
            }
            if look {
                let mixer = mixer.get_or_insert_with(Mixer::new);
                let (outputs, heard) = mixer.look(&kept.apps, &mut pictures);
                pictures.retain(|key, _| heard.iter().any(|h| h.key == *key));
                let sounds = arrange(outputs, heard, &kept.kinds, &mut sent, &pictures, Instant::now());
                *NOW.lock().unwrap() = Some(sounds);
                changed();
            }
            if !watch {
                mixer = None;
            }
        }
    });
}

/// Where an app was just sent.
struct Sent {
    to: String,
    since: Instant,
}

fn arrange(
    outputs: Vec<(String, String, bool)>,
    heard: Vec<Heard>,
    kinds: &BTreeMap<String, usize>,
    sent: &mut HashMap<String, Sent>,
    pictures: &Pictures,
    now: Instant,
) -> Sounds {
    let kind = |id: &str, name: &str| kinds.get(id).copied().filter(|k| *k < KINDS.len()).unwrap_or_else(|| guess(name));
    let mut outputs: Vec<Output> =
        outputs.into_iter().map(|(id, name, main)| Output { kind: kind(&id, &name), id, name, main }).collect();
    outputs.sort_by_key(|o| !o.main);
    let main = outputs.iter().position(|o| o.main).unwrap_or(0);
    let place = |id: &String| outputs.iter().position(|o| o.id == *id);
    let mut stuck = None;
    sent.retain(|key, s| place(&s.to).is_some() && heard.iter().any(|h| h.key == *key));
    let mut apps: Vec<App> = heard
        .into_iter()
        .map(|h| {
            let mut at = h.on.iter().find_map(place).or_else(|| h.sent.as_ref().and_then(place)).unwrap_or(main);
            if let Some(s) = sent.get(&h.key) {
                if h.on.is_empty() || h.on.contains(&s.to) {
                    at = place(&s.to).unwrap_or(at);
                    // It's there, and may be moved by others from now on.
                    if now - s.since > FOLLOWS {
                        sent.remove(&h.key);
                    }
                } else if now - s.since <= FOLLOWS {
                    at = place(&s.to).unwrap_or(at);
                } else {
                    stuck = Some(h.name.clone());
                }
            }
            let art = pictures.get(&h.key).cloned().flatten();
            App { key: h.key, name: h.name, art, at, level: h.level, quiet: h.on.is_empty() }
        })
        .collect();
    apps.sort_by_key(|a| (a.name.to_lowercase(), a.key.clone()));
    Sounds { outputs, apps, stuck }
}

/// What an output probably is, by its name.
fn guess(name: &str) -> usize {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match () {
        _ if has(&["projector", "epson", "benq"]) => 6,
        _ if has(&["airpods", "buds", "earphone"]) => 2,
        _ if has(&["headset", "hands-free"]) => 3,
        _ if has(&["headphone", "wh-1000"]) => 1,
        _ if has(&["bluetooth", "jbl", "boom", "flip", "charge"]) => 7,
        _ if has(&["tv", "bravia"]) => 4,
        _ if has(&["hdmi", "displayport", "monitor", "display"]) => 5,
        _ => 0,
    }
}

/// What the user chose, in `sound.txt`: an icon for an output, and the apps that were moved,
/// which can be found before they play.
#[derive(Default, PartialEq, Debug)]
struct Kept {
    kinds: BTreeMap<String, usize>,
    /// Program file and key, the last one first.
    apps: Vec<(String, String)>,
}

impl Kept {
    fn load() -> Self {
        Self::parse(&std::fs::read_to_string(dir().join("sound.txt")).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let mut kept = Self::default();
        for line in text.lines() {
            match line.splitn(3, '\t').collect::<Vec<_>>()[..] {
                ["icon", kind, id] => drop(kind.parse().map(|k| kept.kinds.insert(id.into(), k))),
                ["app", file, key] => kept.apps.push((file.into(), key.into())),
                _ => {}
            }
        }
        kept.apps.truncate(APPS);
        kept
    }

    fn text(&self) -> String {
        let icons = self.kinds.iter().map(|(id, k)| format!("icon\t{k}\t{id}\n"));
        icons.chain(self.apps.iter().map(|(file, key)| format!("app\t{file}\t{key}\n"))).collect()
    }

    fn remember(&mut self, file: String, key: String) {
        self.apps.retain(|a| a.1 != key);
        self.apps.insert(0, (file, key));
        self.apps.truncate(APPS);
    }

    fn save(&self) {
        let _ = std::fs::create_dir_all(dir());
        let _ = std::fs::write(dir().join("sound.txt"), self.text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(on: &[&str], sent: Option<&str>) -> Vec<Heard> {
        let on = on.iter().map(|s| s.to_string()).collect();
        vec![Heard { key: "a".into(), name: "A".into(), on, sent: sent.map(String::from), level: 1.0 }]
    }

    fn outputs() -> Vec<(String, String, bool)> {
        vec![("s".into(), "Speakers".into(), true), ("p".into(), "EPSON Projector".into(), false)]
    }

    #[test]
    fn apps_are_where_they_play() {
        let mut none = HashMap::new();
        let mut at = |h| {
            let s = arrange(outputs(), h, &BTreeMap::new(), &mut none, &Pictures::new(), Instant::now());
            (s.apps[0].at, s.apps[0].quiet)
        };
        assert_eq!(at(heard(&["p"], None)), (1, false));
        assert_eq!(at(heard(&[], Some("p"))), (1, true));
        assert_eq!(at(heard(&["s"], Some("p"))), (0, false));
        // Sent to an output that's gone: on the main one.
        assert_eq!(at(heard(&[], Some("gone"))), (0, true));
    }

    #[test]
    fn the_main_output_is_first() {
        let turned = outputs().into_iter().rev().collect();
        let s = arrange(turned, heard(&["p"], None), &BTreeMap::new(), &mut HashMap::new(), &Pictures::new(), Instant::now());
        assert!(s.outputs[0].main && s.apps[0].at == 1);
    }

    #[test]
    fn a_moved_app_gets_time_to_follow() {
        let start = Instant::now();
        let mut sent = HashMap::from([("a".to_string(), Sent { to: "p".into(), since: start })]);
        let mut at = |h, after: u64| {
            let now = start + Duration::from_secs(after);
            let s = arrange(outputs(), h, &BTreeMap::new(), &mut sent, &Pictures::new(), now);
            (s.apps[0].at, s.stuck)
        };
        assert_eq!(at(heard(&["s"], Some("p")), 1), (1, None));
        assert_eq!(at(heard(&["s"], Some("p")), 6), (0, Some("A".into())));
        assert_eq!(at(heard(&["p"], Some("p")), 7), (1, None));
        assert_eq!(at(heard(&["s"], None), 8), (0, None));
    }

    #[test]
    fn choices_are_saved_and_read_again() {
        let mut kept = Kept::default();
        kept.kinds.insert("{0.0.0}.{x}".into(), 6);
        kept.remember("a.exe".into(), r"c:\a.exe".into());
        kept.remember("b.exe".into(), r"c:\b.exe".into());
        kept.remember("a.exe".into(), r"c:\a.exe".into());
        assert_eq!(kept.apps.len(), 2);
        assert_eq!(kept.apps[0].0, "a.exe");
        assert_eq!(Kept::parse(&kept.text()), kept);
        assert_eq!(Kept::parse("icon\tx\ty\nwhat"), Kept::default());
    }

    #[test]
    fn outputs_are_guessed_by_name() {
        let all = ["EPSON Projector UD", "AirPods Pro", "Headset (Arctis)", "Headphones", "JBL Flip 5", "Speakers"];
        assert_eq!(all.map(guess), [6, 2, 3, 1, 7, 0]);
    }
}
