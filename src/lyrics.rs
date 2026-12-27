//! Synced lyrics, word by word where someone timed the words. From LRCLIB (lrclib.net) and,
//! when that has no words' times, Unison (unison.betterlyrics.org), both free and open.
//! They're asked once per song and only while the lyrics are on: the song's name, artist
//! and length are all that's sent.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::sys::net::get;

/// Times are seconds into the song. The text has the space after the word.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub at: f64,
    pub end: f64,
    pub text: String,
}

/// A line, or without words a while in which nobody sings.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: f64,
    pub end: f64,
    /// When it takes the place of the one before: a little early, but not before that's sung.
    pub show: f64,
    pub words: Vec<Word>,
}

impl Line {
    pub fn text(&self) -> String {
        self.words.iter().map(|w| w.text.as_str()).collect()
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    /// Unison wants to be named, with who made the lyrics, and linked.
    pub credit: Option<(String, String)>,
}

/// Which song lyrics are for.
#[derive(Clone, PartialEq, Debug)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub dur: f64,
}

impl Song {
    /// Players round the length, and some correct it while playing.
    pub fn same(&self, other: &Song) -> bool {
        self.title == other.title && self.artist == other.artist && (self.dur - other.dur).abs() < 3.0
    }
}

#[derive(Clone)]
pub enum Found {
    Lines(Arc<Lyrics>),
    Nothing,
    Offline,
}

/// Answers, until the window takes them.
pub static ANSWERS: Mutex<Vec<(Song, Found)>> = Mutex::new(Vec::new());

/// The lookup runs in a process of its own that ends with it: the network libraries and
/// the answers take more memory than all the rest of the app, and would keep it.
pub fn ask(song: Song, answered: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let found = helper(&song).unwrap_or(Found::Offline);
        ANSWERS.lock().unwrap().push((song, found));
        answered();
    });
}

/// What the app is started with to be that process, before the title, artist and length.
pub const HELPER: &str = "--lyrics";

fn helper(song: &Song) -> Option<Found> {
    let mut command = std::process::Command::new(std::env::current_exe().ok()?);
    command.args([HELPER, &song.title, &song.artist, &song.dur.to_string()]);
    let out = command.output().ok().filter(|o| o.status.success())?;
    let lyrics = read(&String::from_utf8_lossy(&out.stdout));
    Some(if lyrics.lines.is_empty() { Found::Nothing } else { Found::Lines(Arc::new(lyrics)) })
}

/// The helper: prints the lyrics, and returns its exit code.
pub fn serve(mut args: impl Iterator<Item = String>) -> i32 {
    let mut next = || args.next().unwrap_or_default();
    let song = Song { title: next(), artist: next(), dur: next().parse().unwrap_or(0.0) };
    match find(&song) {
        Ok(lyrics) => std::io::stdout().write_all(write(&lyrics).as_bytes()).is_err() as i32,
        Err(e) => {
            crate::log(&format!("lyrics: {e}"));
            1
        }
    }
}

fn write(lyrics: &Lyrics) -> String {
    let mut out = String::new();
    if let Some((name, link)) = &lyrics.credit {
        out += &format!("C\t{name}\t{link}\n");
    }
    for l in &lyrics.lines {
        out += &format!("L\t{}\t{}\t{}\n", l.at, l.end, l.show);
        l.words.iter().for_each(|w| out += &format!("W\t{}\t{}\t{}\n", w.at, w.end, w.text));
    }
    out
}

fn read(text: &str) -> Lyrics {
    let mut out = Lyrics::default();
    for line in text.lines() {
        let mut parts = line.splitn(4, '\t');
        let (kind, a, b, c) = (parts.next(), parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let number = |s: &str| s.parse::<f64>().unwrap_or(0.0);
        match kind {
            Some("C") => out.credit = Some((a.into(), b.into())),
            Some("L") => out.lines.push(Line { at: number(a), end: number(b), show: number(c), words: Vec::new() }),
            Some("W") => {
                if let Some(l) = out.lines.last_mut() {
                    l.words.push(Word { at: number(a), end: number(b), text: c.into() });
                }
            }
            _ => {}
        }
    }
    out
}

// ---- Finding them ----

/// A line as a source has it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Raw {
    at: f64,
    end: Option<f64>,
    text: String,
    /// With their times, if it has them. Those without an end last until the next.
    words: Vec<Word>,
}

struct Entry {
    title: String,
    artist: String,
    dur: f64,
    timed_words: bool,
    lines: Vec<Raw>,
}

fn find(song: &Song) -> Result<Lyrics> {
    let mut best = None;
    let mut failed = None;
    let mut asked = Vec::new();
    let title = clean(&song.title);
    // The channel that uploaded a video is often not the artist, which its title has.
    for query in [format!("{title} {}", artist(&song.artist)), title] {
        let query = query.trim().to_string();
        if query.is_empty() || asked.contains(&query) {
            continue;
        }
        match lrclib(&query) {
            Ok(entries) => {
                best = pick(song, &entries).map(|(e, speed)| (e.lines.clone(), speed, e.timed_words));
                if best.is_some() {
                    break;
                }
            }
            Err(e) => failed = Some(e),
        }
        asked.push(query);
    }
    if !matches!(best, Some((_, _, true))) && edit(&song.title) == Edit::None {
        // Without it there still are the others'.
        match unison(song) {
            Ok(Some((lines, credit))) if fits(&lines, best.as_ref().map(|b| &b.0[..]), song.dur) => {
                return Ok(Lyrics { lines: build(lines, 1.0, song.dur), credit: Some(credit) });
            }
            Err(e) if best.is_none() => failed = failed.or(Some(e)),
            _ => {}
        }
    }
    match (best, failed) {
        (Some((lines, speed, _)), _) => Ok(Lyrics { lines: build(lines, speed, song.dur), credit: None }),
        (None, Some(e)) => Err(e),
        (None, None) => Ok(Lyrics::default()),
    }
}

type Result<T> = std::result::Result<T, String>;

fn text<'a>(o: &'a Value, name: &str) -> &'a str {
    o[name].as_str().unwrap_or_default()
}

fn lrclib(query: &str) -> Result<Vec<Entry>> {
    let json = get("lrclib.net", &format!("/api/search?q={}", encode(query)))?.unwrap_or_else(|| "[]".into());
    let all: Vec<Value> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    Ok(all
        .iter()
        .map(|o| {
            let timed = from_yaml(text(o, "lyricsfile"));
            let timed_words = timed.iter().filter(|l| l.words.len() > 1).count() * 2 > timed.len();
            Entry {
                title: text(o, "trackName").into(),
                artist: text(o, "artistName").into(),
                dur: o["duration"].as_f64().unwrap_or(0.0),
                timed_words,
                lines: if timed_words { timed } else { from_lrc(text(o, "syncedLyrics")) },
            }
        })
        .filter(|e| !e.lines.is_empty())
        .collect())
}

type Credit = (String, String);

fn unison(song: &Song) -> Result<Option<(Vec<Raw>, Credit)>> {
    let (by, title) = match song.title.split_once(" - ") {
        Some((by, title)) => (clean(by), clean(title)),
        None => (artist(&song.artist), clean(&song.title)),
    };
    if by.is_empty() || title.is_empty() {
        // It needs both.
        return Ok(None);
    }
    let path = format!("/lyrics?song={}&artist={}&duration={}", encode(&title), encode(&by), song.dur.round());
    let Some(json) = get("unison.betterlyrics.org", &path)? else { return Ok(None) };
    let answer: Value = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    let data = &answer["data"];
    if words(&clean(text(data, "song"))) != words(&title) {
        return Ok(None);
    }
    let lines = match text(data, "format") {
        "ttml" => from_ttml(text(data, "lyrics")),
        "lrc" => from_lrc(text(data, "lyrics")),
        _ => Vec::new(),
    };
    let id: String = text(data, "videoId").chars().filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c)).collect();
    let by = text(&data["submitter"], "displayName");
    let by: String = by.chars().filter(|c| !c.is_control()).take(40).collect();
    let name = if by.is_empty() { "Lyrics from Unison".into() } else { format!("Lyrics by {by} on Unison") };
    Ok((!lines.is_empty()).then(|| (lines, (name, format!("https://unison.betterlyrics.org/song/{id}")))))
}

/// Whether Unison's lyrics are of this recording, as it doesn't say how long its own is:
/// they have to end with the song and start their lines when LRCLIB's do.
fn fits(lines: &[Raw], other: Option<&[Raw]>, dur: f64) -> bool {
    if lines.last().is_none_or(|l| l.at > dur || dur - l.at > 90.0) {
        return false;
    }
    let Some(other) = other else { return true };
    if lines.iter().all(|l| l.words.is_empty()) {
        return false;
    }
    let same = |a: &Raw, b: &Raw| words(&a.text) == words(&b.text);
    let mut off: Vec<f64> = lines
        .iter()
        .filter_map(|l| other.iter().filter(|o| same(l, o)).map(|o| (o.at - l.at).abs()).min_by(f64::total_cmp))
        .collect();
    off.sort_by(f64::total_cmp);
    off.len() > 3 && off[off.len() / 2] < 0.8
}

/// How an upload was changed from the song it's of.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Edit {
    None,
    Slowed,
    Sped,
    /// Said to be changed, but not how.
    Other,
}

fn edit(title: &str) -> Edit {
    let lower = title.to_lowercase().replace('-', " ");
    let has = |all: &[&str]| all.iter().any(|a| lower.contains(a));
    match () {
        _ if has(&["slowed", "daycore", "slow version"]) => Edit::Slowed,
        _ if has(&["sped up", "speed up", "spedup", "nightcore", "fast version"]) => Edit::Sped,
        _ if has(&["reverb"]) => Edit::Other,
        _ => Edit::None,
    }
}

/// The entry for `song`, and what its times have to be multiplied by.
fn pick<'a>(song: &Song, entries: &'a [Entry]) -> Option<(&'a Entry, f64)> {
    let title = words(&clean(&song.title));
    let known: HashSet<String> = title.union(&words(&artist(&song.artist))).cloned().collect();
    let part = |of: &HashSet<String>, within: &HashSet<String>| {
        if of.is_empty() { 0.0 } else { of.intersection(within).count() as f64 / of.len() as f64 }
    };
    let named: Vec<&Entry> = entries
        .iter()
        .filter(|e| {
            let (t, a) = (words(&clean(&e.title)), words(&e.artist));
            let all = t.union(&a).cloned().collect();
            part(&t, &known) > 0.79 && part(&a, &known) > 0.49 && part(&title, &all) > 0.59
        })
        .collect();
    // As long as the song: the closer the better, but words' times are worth a second or two.
    let off = |e: &Entry| (e.dur - song.dur).abs();
    let near = |most: f64| {
        let key = |e: &&&Entry| ((off(e) / 2.0) as u32, !e.timed_words, (off(e) * 10.0) as u32);
        named.iter().filter(|e| off(e) <= most).min_by_key(key).map(|e| (*e, 1.0))
    };
    let speeds = match edit(&song.title) {
        // A video can have a little more at its start or end than the song.
        Edit::None => return near(10.0),
        Edit::Slowed => 1.02..2.0,
        Edit::Sped => 0.5..0.98,
        Edit::Other => 0.5..2.0,
    };
    // The original's. How long that is, is what most say.
    let original = || {
        let fit: Vec<&&Entry> = named.iter().filter(|e| e.dur > 0.0 && speeds.contains(&(song.dur / e.dur))).collect();
        let alike = |e: &Entry| fit.iter().filter(|o| (o.dur - e.dur).abs() <= 1.5).count();
        let common = fit.iter().max_by_key(|e| alike(e))?.dur;
        let best = fit.iter().filter(|e| (e.dur - common).abs() <= 1.5).min_by_key(|e| !e.timed_words)?;
        Some((**best, song.dur / best.dur))
    };
    match (near(2.5), original()) {
        // One as long as the edit is often the original's with a wrong length: then its
        // lines come as fast as there, not as much slower or faster as the edit is.
        (Some((e, _)), Some((o, speed))) if pace(&e.lines, &o.lines).is_some_and(|p| (p - 1.0).abs() < (p - speed).abs()) => {
            Some((o, speed))
        }
        (Some(made), _) => Some(made),
        (None, other) => other,
    }
}

/// How many times longer `a` takes than `b` from one line to another, going by the lines
/// both have.
fn pace(a: &[Raw], b: &[Raw]) -> Option<f64> {
    let first = |lines: &[Raw]| {
        let mut all = HashMap::new();
        for l in lines {
            let key: String = l.text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
            if !key.is_empty() {
                all.entry(key).or_insert(l.at);
            }
        }
        all
    };
    let other = first(b);
    let both: Vec<(f64, f64)> = first(a).into_iter().filter_map(|(k, at)| Some((at, *other.get(&k)?))).collect();
    let mut all: Vec<f64> = Vec::new();
    for (i, x) in both.iter().enumerate() {
        // Far enough apart for a moment more or less not to matter.
        all.extend(both[i + 1..].iter().filter(|y| (y.1 - x.1).abs() > 15.0).map(|y| (y.0 - x.0) / (y.1 - x.1)));
    }
    all.sort_by(f64::total_cmp);
    (all.len() > 2).then(|| all[all.len() / 2])
}

/// A title without what's in brackets and what isn't part of a song's name.
fn clean(title: &str) -> String {
    let (mut out, mut depth) = (String::new(), 0u32);
    for c in title.chars() {
        match c {
            '(' | '[' | '{' | '【' => depth += 1,
            ')' | ']' | '}' | '】' => depth = depth.saturating_sub(1),
            '|' if depth == 0 && !out.trim().is_empty() => break,
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    const NOISE: [&str; 24] = [
        "official", "video", "audio", "lyrics", "lyric", "visualizer", "hd", "hq", "4k", "mv", "ft.", "feat.", "ft",
        "feat", "-", "–", "+", "slowed", "reverb", "sped", "nightcore", "daycore", "spedup", "&",
    ];
    let mut kept: Vec<&str> = Vec::new();
    let mut before = String::new();
    for word in out.split_whitespace() {
        let lower = word.to_lowercase();
        // "Sped up", but not every "up".
        let noise = NOISE.contains(&lower.as_str()) || (lower == "up" && before == "sped");
        before = lower;
        if !noise {
            kept.push(word);
        }
    }
    if kept.is_empty() { title.trim().to_string() } else { kept.join(" ") }
}

fn artist(name: &str) -> String {
    name.trim_end_matches(" - Topic").trim_end_matches("VEVO").trim().to_string()
}

fn words(text: &str) -> HashSet<String> {
    let text = text.to_lowercase().replace(['\'', '’'], "");
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

// ---- What they come as ----

/// `1:02.5`, `0:01:02.5`, `62.5` or `62.5s`.
fn time(text: &str) -> Option<f64> {
    let mut all = 0.0;
    for part in text.trim().trim_end_matches('s').split(':') {
        all = all * 60.0 + part.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)?;
    }
    Some(all)
}

/// An .lrc file. A line can have several times, and its words theirs, as `<00:12.34>`.
fn from_lrc(lrc: &str) -> Vec<Raw> {
    let mut lines = Vec::new();
    for line in lrc.lines() {
        let (mut rest, mut times) = (line.trim(), Vec::new());
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(at) = time(tag).filter(|_| tag.contains(':')) else { break };
            times.push(at);
            rest = after.trim_start();
        }
        let (mut text, mut timed, mut end) = (String::new(), Vec::<Word>::new(), None);
        for (i, part) in rest.split('<').enumerate() {
            let tag = part.split_once('>').and_then(|(tag, after)| Some((time(tag).filter(|_| tag.contains(':'))?, after)));
            match tag {
                Some((at, after)) if i > 0 => {
                    text += after;
                    if after.trim().is_empty() {
                        end = Some(at);
                    } else {
                        timed.push(Word { at, end: 0.0, text: after.into() });
                    }
                }
                _ => {
                    if i > 0 {
                        text.push('<');
                    }
                    text += part;
                }
            }
        }
        // Repeated, the words' times are only right the first time.
        let single = times.len() == 1;
        lines.extend(times.into_iter().map(|at| Raw {
            at,
            end: end.filter(|_| single),
            text: text.clone(),
            words: if single { timed.clone() } else { Vec::new() },
        }));
    }
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    lines
}

/// LRCLIB's own format: the part of YAML it's written in. Nothing if there's more to it.
fn from_yaml(yaml: &str) -> Vec<Raw> {
    let (mut lines, mut within) = (Vec::<Raw>::new(), false);
    for line in yaml.lines().filter(|l| !l.trim().is_empty()) {
        let content = line.trim_start();
        let mut level = line.len() - content.len();
        let (item, content) = match content.strip_prefix("- ") {
            Some(rest) => (true, rest),
            None => (false, content),
        };
        if level == 0 && !item {
            within = content == "lines:";
            continue;
        }
        if !within {
            continue;
        }
        if item {
            level += 2;
            match (level, lines.last_mut()) {
                (2, _) => lines.push(Raw::default()),
                (4, Some(l)) => l.words.push(Word { at: 0.0, end: 0.0, text: String::new() }),
                _ => return Vec::new(),
            }
        }
        let (Some(l), Some((key, value))) = (lines.last_mut(), content.split_once(':')) else { return Vec::new() };
        let value = value.trim();
        let ms = || value.parse::<f64>().map(|v| v / 1000.0);
        match (level, key, l.words.last_mut()) {
            (_, "text", _) if value.starts_with(['|', '>']) => return Vec::new(),
            (2, "text", _) => l.text = scalar(value),
            (2, "start_ms", _) => l.at = ms().unwrap_or(0.0),
            (2, "end_ms", _) => l.end = ms().ok(),
            (4, "text", Some(w)) => w.text = scalar(value),
            (4, "start_ms", Some(w)) => w.at = ms().unwrap_or(0.0),
            (4, "end_ms", Some(w)) => w.end = ms().unwrap_or(0.0),
            _ => {}
        }
    }
    lines
}

fn scalar(value: &str) -> String {
    if let Some(v) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return v.replace("''", "'");
    }
    let Some(v) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else { return value.into() };
    let (mut out, mut chars) = (String::new(), v.chars());
    while let Some(c) = chars.next() {
        let code = |chars: &mut std::str::Chars, n: usize| {
            let hex: String = chars.by_ref().take(n).collect();
            u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or(' ')
        };
        out.push(match c {
            '\\' => match chars.next() {
                Some('x') => code(&mut chars, 2),
                Some('u') => code(&mut chars, 4),
                Some('U') => code(&mut chars, 8),
                Some('n' | 't' | 'r') | None => ' ',
                Some(c) => c,
            },
            c => c,
        });
    }
    out
}

/// Apple's format, used by Unison. Backing vocals and translations are left out.
fn from_ttml(xml: &str) -> Vec<Raw> {
    struct Open {
        skip: bool,
        span: Option<(f64, f64)>,
    }
    fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
        rest.split_once('"').map(|v| v.0)
    }
    let (mut lines, mut open, mut line) = (Vec::new(), Vec::<Open>::new(), None::<Raw>);
    for chunk in xml.split('<').skip(1) {
        let Some((tag, text)) = chunk.split_once('>') else { continue };
        let name = tag.trim_start_matches('/').split([' ', '\n', '/']).next().unwrap_or("");
        if tag.starts_with(['?', '!']) {
            continue;
        }
        if tag.starts_with('/') {
            open.pop();
            if name == "p" {
                lines.extend(line.take().filter(|l| !l.text.trim().is_empty()));
            }
        } else if !tag.ends_with('/') {
            let tag = tag.replace('\n', " ");
            let span = attr(&tag, "begin").and_then(time).map(|at| (at, attr(&tag, "end").and_then(time).unwrap_or(0.0)));
            if name == "p" {
                let (at, end) = span.unwrap_or((0.0, 0.0));
                line = Some(Raw { at, end: Some(end).filter(|e| *e > at), ..Raw::default() });
            }
            let role = ["ttm:role", "role"].iter().find_map(|n| attr(&tag, n)).unwrap_or("");
            let skip = role.starts_with("x-") || open.last().is_some_and(|o| o.skip);
            open.push(Open { skip, span: span.filter(|_| name == "span") });
        }
        let (Some(l), Some(o)) = (&mut line, open.last()) else { continue };
        // Line breaks are only there to lay the file out.
        if o.skip || text.is_empty() || (text.trim().is_empty() && text.contains('\n')) {
            continue;
        }
        let text = entities(text);
        l.text += &text;
        match (o.span, l.words.last_mut()) {
            (Some((at, end)), _) => l.words.push(Word { at, end, text }),
            (None, Some(w)) => w.text += &text,
            _ => {}
        }
    }
    lines
}

fn entities(text: &str) -> String {
    let mut parts = text.split('&');
    let mut out = parts.next().unwrap_or("").to_string();
    for part in parts {
        let (name, rest) = part.split_once(';').unwrap_or(("", part));
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n => match n.strip_prefix("#x") {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => n.strip_prefix('#').and_then(|n| n.parse().ok()),
            }
            .and_then(char::from_u32),
        };
        out.push(c.unwrap_or('&'));
        out += rest;
    }
    out
}

// ---- What's shown ----

/// About as wide as the panel; Chinese, Japanese and Korean letters are twice as wide.
const FITS: usize = 40;
/// How long nobody has to sing for the dots to show.
const BREAK: f64 = 5.0;

fn wide(c: char) -> bool {
    c as u32 >= 0x1100 && !('\u{2000}'..'\u{2E00}').contains(&c)
}

fn width(text: &str) -> usize {
    text.chars().map(|c| 1 + wide(c) as usize).sum()
}

fn build(raws: Vec<Raw>, speed: f64, dur: f64) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::with_capacity(raws.len());
    for (i, raw) in raws.iter().enumerate() {
        let text: String = raw.text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        if text.trim().is_empty() || text.trim() == "♪" {
            continue;
        }
        let next = raws.get(i + 1).map_or(dur / speed, |n| n.at).max(raw.at + 0.2);
        let mut words = if raw.words.is_empty() { spread(&text, raw.at, raw.end, next) } else { raw.words.clone() };
        let count = words.len();
        for w in 0..count {
            let until = words.get(w + 1).map(|n| n.at).or(raw.end).unwrap_or(next);
            let first = if w > 0 { words[w - 1].at } else { raw.at };
            let word = &mut words[w];
            word.text = word.text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
            word.at = word.at.max(first);
            if word.end <= word.at {
                // Nobody holds a word forever: a source without ends has the pause in it.
                word.end = until.clamp(word.at + 0.05, word.at + 1.2 + 0.25 * width(&word.text) as f64);
            }
        }
        let end = words.last().map_or(next, |w| w.end);
        lines.push(Line { at: raw.at, end, show: 0.0, words });
    }
    for t in lines.iter_mut().flat_map(|l| {
        [&mut l.at, &mut l.end].into_iter().chain(l.words.iter_mut().flat_map(|w| [&mut w.at, &mut w.end]))
    }) {
        *t *= speed;
    }
    let mut out: Vec<Line> = Vec::with_capacity(lines.len() + 8);
    let rest = |at: f64, end: f64| Line { at, end, show: at, words: Vec::new() };
    out.extend(lines.first().filter(|l| l.at > BREAK).map(|l| rest(0.0, l.at)));
    let starts: Vec<f64> = lines.iter().map(|l| l.at).skip(1).chain([dur]).collect();
    for (line, next) in lines.into_iter().zip(starts) {
        let end = line.end;
        split(line, &mut out);
        if next - end > BREAK {
            out.push(rest(end + 1.2, next));
        }
    }
    for i in 0..out.len() {
        let before = if i > 0 { out[i - 1].end } else { 0.0 };
        let l = &mut out[i];
        if !l.words.is_empty() {
            l.show = (l.at - 0.25).max(before.min(l.at));
        }
    }
    out
}

/// Words for a line that only has its own time: as long as they take to say, by their
/// letters.
fn spread(text: &str, at: f64, end: Option<f64>, next: f64) -> Vec<Word> {
    let mut parts: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        // Without spaces between them, letter by letter.
        if word.chars().filter(|c| wide(*c)).count() > 4 {
            parts.extend(word.chars().map(String::from));
        } else {
            parts.push(word.into());
        }
        if let Some(last) = parts.last_mut() {
            last.push(' ');
        }
    }
    let letters = |s: &str| width(s) as f64 + 1.0;
    let all: f64 = parts.iter().map(|p| letters(p)).sum();
    let long = end.unwrap_or(at + 0.35 + all * 0.075).min(next - 0.05).max(at + 0.15) - at;
    let mut from = at;
    let mut word = |text: String| {
        let until = from + long * letters(&text) / all;
        Word { at: std::mem::replace(&mut from, until), end: until, text }
    };
    parts.into_iter().map(&mut word).collect()
}

/// A line too long for the panel becomes two.
fn split(line: Line, out: &mut Vec<Line>) {
    let all = width(&line.text());
    if all <= FITS || line.words.len() < 2 {
        out.push(line);
        return;
    }
    let mut so_far = 0;
    let mut best = (usize::MAX, 1);
    for (i, w) in line.words.iter().enumerate().skip(1) {
        let before = &line.words[i - 1].text;
        so_far += width(before);
        // Not within a word that's in parts.
        if before.ends_with([' ', '-']) || w.text.starts_with(' ') || before.chars().any(wide) {
            best = best.min((so_far.abs_diff(all / 2), i));
        }
    }
    if best.0 == usize::MAX {
        out.push(line);
        return;
    }
    let mut first = line;
    let words = first.words.split_off(best.1);
    let second = Line { at: words[0].at, end: first.end, show: 0.0, words };
    first.end = first.words.last().map_or(first.end, |w| w.end);
    split(first, out);
    split(second, out);
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

#[cfg(feature = "snapshot")]
pub fn demo(lrc: &str) -> Lyrics {
    Lyrics { lines: build(from_lrc(lrc), 1.0, 201.0), credit: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str, artist: &str, dur: f64) -> Entry {
        Entry { title: title.into(), artist: artist.into(), dur, timed_words: false, lines: from_lrc("[00:01.00]x") }
    }

    fn song(title: &str, artist: &str, dur: f64) -> Song {
        Song { title: title.into(), artist: artist.into(), dur }
    }

    #[test]
    fn titles() {
        assert_eq!(clean("No Love [Slowed + Reverb] - Summer Walker"), "No Love Summer Walker");
        assert_eq!(clean("No Love slowed + reverb"), "No Love");
        assert_eq!(clean("Get Up (Sped Up)"), "Get Up");
        assert_eq!(clean("Get Up sped up"), "Get Up");
        assert_eq!(clean("Song (Official Video) | Some Label"), "Song");
        assert_eq!(clean("(Intro)"), "(Intro)");
        assert_eq!(artist("AdeleVEVO"), "Adele");
    }

    #[test]
    fn finds_the_right_song() {
        let mut all = vec![
            entry("Love", "Lana Del Rey", 280.0),
            entry("No Love", "Someone Else", 232.0),
            entry("No Love", "Summer Walker", 250.0),
            entry("No Love (ft. SZA)", "Summer Walker", 232.0),
            entry("No Love", "Summer Walker", 233.0),
        ];
        // An upload by a channel that isn't the artist, slowed down: the length most have.
        let slowed = song("No Love [Slowed + Reverb] - Summer Walker & SZA", "florezlaloca", 280.0);
        let (e, speed) = pick(&slowed, &all).unwrap();
        assert_eq!((e.artist.as_str(), e.dur), ("Summer Walker", 232.0));
        assert!((speed - 280.0 / 232.0).abs() < 1e-9);
        // Slower can't be shorter.
        assert!(pick(&song("No Love (slowed)", "Summer Walker", 200.0), &all).is_none());
        assert!(pick(&song("No Love (sped up)", "Summer Walker", 200.0), &all).unwrap().1 < 0.9);
        assert_eq!(pick(&song("No Love", "Summer Walker", 230.0), &all).unwrap().1, 1.0);
        assert!(pick(&song("No Love", "Summer Walker", 300.0), &all).is_none());
        assert!(pick(&song("Something New", "Summer Walker", 232.0), &all).is_none());
        // Words' times win over a second, not over another version.
        all[4].timed_words = true;
        all[2].timed_words = true;
        assert_eq!(pick(&song("No Love", "Summer Walker", 232.0), &all).unwrap().0.dur, 233.0);
    }

    #[test]
    fn a_slowed_song_isnt_as_fast_as_the_original() {
        let timed = |dur: f64, speed: f64| {
            let lrc: String = (1..9).map(|i| format!("[{:.2}:{:05.2}]line {i}\n", 0, i as f64 * 6.0 * speed)).collect();
            Entry { lines: from_lrc(&lrc.replace("0.00:", "0:")), ..entry("No Love", "Summer Walker", dur) }
        };
        let slowed = song("No Love [Slowed + Reverb] - Summer Walker & SZA", "florezlaloca", 281.541);
        // As long as the edit, but with the times of the original.
        let mut all = vec![timed(232.0, 1.0), timed(232.0, 1.0), timed(280.0, 1.0)];
        let (e, speed) = pick(&slowed, &all).unwrap();
        assert_eq!(e.dur, 232.0);
        assert!((speed - 281.541 / 232.0).abs() < 1e-9);
        // Really made for the edit.
        all[2] = timed(280.0, 1.2);
        let (e, speed) = pick(&slowed, &all).unwrap();
        assert_eq!((e.dur, speed), (280.0, 1.0));
    }

    #[test]
    fn lrc() {
        let lines = from_lrc("[ar:X]\n[00:10.50]b\n[00:02.00][00:20.00] a c\n[00:30.00]<00:30.00>Oh, <00:31.00>you<00:32.50>\nnothing");
        assert_eq!(lines.iter().map(|l| (l.at, l.text.as_str())).collect::<Vec<_>>(), [
            (2.0, "a c"), (10.5, "b"), (20.0, "a c"), (30.0, "Oh, you"),
        ]);
        assert_eq!((lines[3].words.len(), lines[3].words[1].at, lines[3].end), (2, 31.0, Some(32.5)));
        assert_eq!(from_lrc("[00:01.00]I <3 you")[0].text, "I <3 you");
    }

    #[test]
    fn yaml() {
        let text = "version: '1.0'\nmetadata:\n  title: x\nlines:\n- text: 'It''s: me'\n  start_ms: 1500\n  end_ms: 2500\n  words:\n  - text: 'It''s: '\n    start_ms: 1500\n  - text: \"m\\u00E9\\\"\"\n    start_ms: 2000\n- text: Two\n  start_ms: 3000\nplain: |\n  - text: no\n";
        let lines = from_yaml(text);
        assert_eq!(lines.len(), 2);
        assert_eq!((lines[0].at, lines[0].end, lines[0].text.as_str()), (1.5, Some(2.5), "It's: me"));
        assert_eq!((lines[0].words[0].text.as_str(), lines[0].words[1].text.as_str()), ("It's: ", "mé\""));
        assert_eq!((lines[1].at, lines[1].words.len()), (3.0, 0));
        assert!(from_yaml("lines:\n- text: |\n    a\n").is_empty());
    }

    #[test]
    fn ttml() {
        let text = "<?xml version=\"1.0\"?><tt><head><x a=\"b\"/></head><body><div>\n<p begin=\"1.0\" end=\"0:03.5\" ttm:agent=\"v1\">\n<span begin=\"1.0\" end=\"1.5\">Rock</span> <span begin=\"1.6\" end=\"2.0\">&amp; ro</span><span begin=\"2.0\" end=\"3.5\">ll</span><span ttm:role=\"x-bg\"><span begin=\"3\" end=\"4\">(yeah)</span></span></p>\n<p begin=\"5s\" end=\"6s\">Plain</p></div></body></tt>";
        let lines = from_ttml(text);
        assert_eq!(lines.len(), 2);
        assert_eq!((lines[0].text.as_str(), lines[0].end), ("Rock & roll", Some(3.5)));
        assert_eq!(lines[0].words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["Rock ", "& ro", "ll"]);
        assert_eq!((lines[1].at, lines[1].words.len()), (5.0, 0));
    }

    #[test]
    fn built_in_order_with_breaks() {
        let lines = build(from_lrc("[00:10.00]one two\n[00:12.00]three\n[00:14.00]\n[00:30.00]four"), 2.0, 90.0);
        // Dots, two lines, dots, the last, and dots until the end.
        assert_eq!(lines.iter().map(|l| l.words.len()).collect::<Vec<_>>(), [0, 2, 1, 0, 1, 0]);
        assert_eq!((lines[1].at, lines[4].at, lines[5].end), (20.0, 60.0, 90.0));
        for pair in lines.windows(2) {
            assert!(pair[0].show <= pair[1].show && pair[1].show <= pair[1].at, "{pair:?}");
        }
        for l in &lines {
            assert!(l.end >= l.at);
            assert!(l.words.windows(2).all(|w| w[0].at <= w[1].at && w[0].end <= w[1].end + 1e-9));
        }
        // Said in a moment, not for as long as the next line takes to come.
        assert!(lines[4].end < 64.0);
    }

    #[test]
    fn long_lines_become_two() {
        let text = "one two three four five six seven eight nine ten eleven";
        let lines = build(from_lrc(&format!("[00:01.00]{text}\n[00:05.00]next")), 1.0, 8.0);
        assert_eq!(lines.len(), 3);
        assert_eq!(format!("{}{}", lines[0].text(), lines[1].text()).trim(), text);
        assert!(lines[1].at > 2.0 && lines[1].at < 4.0);
        // No spaces, and nothing to split at.
        assert_eq!(build(from_lrc(&format!("[00:01.00]{}", "x".repeat(90))), 1.0, 3.0).len(), 1);
        assert!(build(from_lrc(&format!("[00:01.00]{}", "愛".repeat(50))), 1.0, 9.0).len() > 2);
    }

    #[test]
    fn unison_has_to_be_the_same_recording() {
        let a = from_lrc("[00:10.00]a\n[00:20.00]b\n[00:30.00]c\n[00:40.00]d");
        let timed = |by: f64| {
            let word = |at| vec![Word { at, end: at + 1.0, text: "x".into() }];
            a.iter().map(|l| Raw { at: l.at + by, words: word(l.at + by), ..l.clone() }).collect::<Vec<_>>()
        };
        assert!(fits(&timed(0.2), Some(&a), 60.0));
        assert!(!fits(&timed(2.0), Some(&a), 60.0));
        assert!(!fits(&timed(0.2), None, 30.0));
    }

    #[test]
    fn from_the_helper() {
        let mut lyrics = Lyrics { lines: build(from_lrc("[00:09.25]Où, \"là\""), 1.0, 11.0), credit: None };
        lyrics.credit = Some(("Lyrics by a".into(), "https://b".into()));
        assert_eq!(read(&write(&lyrics)), lyrics);
        assert_eq!(read(""), Lyrics::default());
    }

    #[test]
    fn queries() {
        assert_eq!(encode("a é&"), "a%20%C3%A9%26");
    }
}
