//! The link with the user's phone: a shelf of files both can put things on and take them
//! from. The phone asks, this computer answers, over the home network or Tailscale's.
//!
//! The QR code has a key that's made here and goes nowhere else. All that's sent is sealed
//! with it, so nobody else on the network can read, change or repeat any of it. Without the
//! key there's no answer. Nothing listens before the user shows the code for the first time.

use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use serde_json::{Value, json};

use crate::art::Art;

/// Where it may listen; the phone knows them too. They're far apart, for WSL and Hyper-V
/// take thousands in a row, and others after each start.
const PORTS: [u16; 4] = [41837, 35291, 28461, 21739];
/// The most of a file that's sent at once, and with it a request.
const PIECE: usize = 1 << 20;
const MOST: usize = PIECE + (64 << 10);
const HEAD: usize = 8 << 10;
/// Connections at a time: the phone uses a few.
const SLOTS: usize = 24;
/// How long the phone may wait for news, and is taken to be there after it asked.
const WAIT: Duration = Duration::from_secs(25);
const HERE: Duration = Duration::from_secs(35);
/// How many files the shelf holds, and may be on their way at once.
const SHELF: usize = 30;
const COMING: usize = 16;
/// Requests that are remembered, so that none is done twice. Then a new round begins.
const ROUND: usize = 200_000;
/// The longest text that's one on the shelf. A longer one is a file like others.
const TEXT: u64 = 1 << 20;
/// What unfinished files end in.
const PART: &str = ".madara-part";

type Key = [u8; 32];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    File,
    /// What was copied: it's to be copied again on the other side.
    Text,
    Link,
}

#[derive(Clone)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    /// The file's, or how the text begins.
    pub name: String,
    pub size: u64,
    pub path: PathBuf,
    /// The phone sent it.
    pub from_phone: bool,
    /// The phone has it.
    pub there: bool,
    pub art: Option<Arc<Art>>,
}

/// How the link is, for the page.
#[derive(Clone, Default)]
pub struct Now {
    pub on: bool,
    /// What the QR code says.
    pub code: String,
    pub phone: Option<String>,
    pub here: bool,
    /// The newest first.
    pub items: Vec<Item>,
    /// Files on their way here: the name, and how much of it came.
    pub coming: Option<(String, f32)>,
    pub trouble: Option<&'static str>,
}

/// A file that's on its way.
struct Coming {
    name: String,
    text: bool,
    part: PathBuf,
    size: u64,
    got: u64,
    file: File,
    last: Instant,
}

#[derive(Default)]
struct State {
    key: Option<Key>,
    port: u16,
    phone: Option<String>,
    seen: Option<Instant>,
    items: Vec<Item>,
    /// Grows with every change to the items.
    rev: u64,
    coming: HashMap<String, Coming>,
    /// Names this run: a request from before it isn't done again.
    round: String,
    done: HashSet<[u8; 12]>,
    trouble: Option<&'static str>,
    /// Files that came and weren't told of yet.
    news: Vec<Item>,
}

pub struct Link {
    /// Where the link is kept, and where files go.
    kept: PathBuf,
    folder: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
    tell: Box<dyn Fn() + Send + Sync>,
    open: AtomicUsize,
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("the system's random numbers");
    b
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Key> {
    let mut key = [0; 32];
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    for (i, b) in key.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(key)
}

/// RFC 4648's, without padding: QR codes hold capitals in little room.
fn base32(bytes: &[u8]) -> String {
    let mut out = String::new();
    let (mut bits, mut n) = (0u32, 0);
    for b in bytes {
        bits = bits << 8 | *b as u32;
        n += 8;
        while n >= 5 {
            n -= 5;
            out.push(b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"[(bits >> n & 31) as usize] as char);
        }
    }
    if n > 0 {
        out.push(b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"[(bits << (5 - n) & 31) as usize] as char);
    }
    out
}

/// What's said to whom: an answer belongs to one request and can't be taken for another's.
const ASKS: &[u8] = b"madara 1 asks";
const SAYS: &[u8] = b"madara 1 says";

fn seal(key: &Key, about: &[u8], head: &Value, body: &[u8]) -> Vec<u8> {
    let head = head.to_string();
    let mut plain = Vec::with_capacity(4 + head.len() + body.len());
    plain.extend((head.len() as u32).to_be_bytes());
    plain.extend(head.as_bytes());
    plain.extend(body);
    let nonce = random::<12>();
    let sealed = ChaCha20Poly1305::new(key.into())
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: &plain, aad: about })
        .expect("it's short enough");
    [&nonce[..], &sealed].concat()
}

/// The nonce, what's asked or said, and what comes with it.
fn unseal(key: &Key, about: &[u8], sealed: &[u8]) -> Option<([u8; 12], Value, Vec<u8>)> {
    let (nonce, rest) = sealed.split_first_chunk::<12>()?;
    let plain = ChaCha20Poly1305::new(key.into())
        .decrypt(Nonce::from_slice(nonce), Payload { msg: rest, aad: about })
        .ok()?;
    let (long, rest) = plain.split_first_chunk::<4>()?;
    let (head, body) = rest.split_at_checked(u32::from_be_bytes(*long) as usize)?;
    Some((*nonce, serde_json::from_slice(head).ok()?, body.to_vec()))
}

/// A name for a file here, whatever the phone calls it: no folders, nothing Windows can't
/// have, and nothing that makes it look like another kind of file.
fn safe_name(raw: &str) -> String {
    let bad = |c: char| {
        c.is_control()
            || r#"<>:"/\|?*"#.contains(c)
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
    };
    let clean: String = raw.chars().map(|c| if bad(c) { '_' } else { c }).collect();
    let clean = clean.trim().trim_start_matches('.').trim_end_matches(['.', ' ']).trim();
    let (stem, end) = match clean.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && e.chars().count() <= 12 => (s, format!(".{e}")),
        _ => (clean, String::new()),
    };
    let mut stem: String = stem.chars().take(100).collect();
    if stem.is_empty() {
        stem = "File".into();
    }
    let base = stem.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let device = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ((base.starts_with("COM") || base.starts_with("LPT")) && base.chars().count() == 4);
    if device { format!("_{stem}{end}") } else { format!("{stem}{end}") }
}

/// How a text is shown in one line, and whether it's nothing but a link.
fn about_text(text: &str) -> Option<(String, Kind)> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let hidden = |c: &char| c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}');
    let mut name: String = line.chars().filter(|c| !hidden(c)).take(61).collect();
    if name.chars().count() > 60 {
        name = name.chars().take(59).chain(['…']).collect();
    }
    let all = text.trim();
    let web = ["http://", "https://"].iter().any(|s| all.get(..s.len()).is_some_and(|a| a.eq_ignore_ascii_case(s)));
    let one = !all.contains(|c: char| c.is_whitespace() || hidden(&c));
    Some((name, if web && one { Kind::Link } else { Kind::Text })).filter(|n| !n.0.is_empty())
}

/// Takes a name in the folder that's free: "photo.jpg", or "photo (2).jpg".
fn take_name(folder: &Path, name: &str) -> std::io::Result<PathBuf> {
    let (stem, end) = name.rsplit_once('.').map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    for n in 1..10_000 {
        let path = folder.join(if n == 1 { name.to_string() } else { format!("{stem} ({n}){end}") });
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// Files that open as a picture, a video, music or text. The rest is only shown in its
/// folder: a program must never start from a press on the island.
pub fn harmless(path: &Path) -> bool {
    const KINDS: [&str; 24] = [
        "jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "heif", "tif", "tiff", "avif", "mp4", "mov", "m4v", "mkv", "webm",
        "mp3", "m4a", "wav", "flac", "aac", "ogg", "pdf", "txt",
    ];
    let end = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    KINDS.contains(&end.as_str())
}

pub fn size_text(bytes: u64) -> String {
    match bytes as f64 {
        b if b < 1000.0 => format!("{bytes} B"),
        b if b < 999_500.0 => format!("{:.0} KB", b / 1e3),
        b if b < 999_500_000.0 => format!("{:.1} MB", b / 1e6),
        b => format!("{:.2} GB", b / 1e9),
    }
}

fn tailnet(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 100 && (64..128).contains(&b)
}

/// Only the home network, and Tailscale's.
fn near(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local() || tailnet(ip),
        IpAddr::V6(ip) => ip.is_loopback(),
    }
}

/// This computer's address on the way to another: the one in use, however many adapters
/// virtual machines added. Nothing is sent for it.
fn address_towards(to: [u8; 4]) -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::from(to), 53)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        _ => None,
    }
}

fn computer() -> String {
    let name = ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|v| std::env::var(v).ok().filter(|n| !n.is_empty()));
    name.or_else(|| Some(std::fs::read_to_string("/etc/hostname").ok()?.trim().to_string()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Computer".into())
}

/// Where the phone may find this computer: at home, through Tailscale, and by its name,
/// which stays when the address changes.
fn hosts() -> Vec<String> {
    let home = address_towards([1, 1, 1, 1]).filter(|ip| ip.is_private() || tailnet(*ip));
    let far = address_towards([100, 100, 100, 100]).filter(|ip| tailnet(*ip));
    let mut hosts: Vec<String> = Vec::new();
    for ip in home.into_iter().chain(far).map(|ip| ip.to_string()) {
        if !hosts.contains(&ip) {
            hosts.push(ip);
        }
    }
    let name = computer();
    if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        hosts.push(format!("{name}.local").to_ascii_lowercase());
    }
    hosts
}

/// What a QR code says after `madara://pair/`, in capitals: the key, the port and where.
fn code(key: &Key, port: u16, hosts: &[String]) -> String {
    format!("{}/{port}/{}", base32(key), hosts.join("/")).to_ascii_uppercase()
}

pub const SCHEME: &str = "madara://pair/";

/// The code's squares, dark or not, row by row, and how many are in a row.
pub fn squares(code: &str) -> Option<(usize, Vec<bool>)> {
    use qrcodegen::{QrCode, QrCodeEcc, QrSegment};
    let parts = [QrSegment::make_bytes(SCHEME.as_bytes()), QrSegment::make_alphanumeric(code)];
    let qr = QrCode::encode_segments(&parts, QrCodeEcc::Medium).ok()?;
    let n = qr.size();
    Some((n as usize, (0..n * n).map(|i| qr.get_module(i % n, i / n)).collect()))
}

impl Link {
    /// Knows what was linked before, and listens for it.
    pub fn start(kept: PathBuf, folder: PathBuf, tell: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        let mut state = State { port: PORTS[0], round: hex(&random::<8>()), ..Default::default() };
        let read = std::fs::read(&kept).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        if let Some(v) = read {
            state.key = v["key"].as_str().and_then(unhex);
            state.phone = v["phone"].as_str().map(str::to_string);
            state.port = v["port"].as_u64().and_then(|p| p.try_into().ok()).filter(|p| *p > 1023).unwrap_or(PORTS[0]);
            state.items = v["items"].as_array().into_iter().flatten().filter_map(item).take(SHELF).collect();
        }
        let on = state.key.is_some();
        let link = Arc::new(Self {
            kept,
            folder,
            state: Mutex::new(state),
            changed: Condvar::new(),
            tell: Box::new(tell),
            open: AtomicUsize::new(0),
        });
        if on {
            link.sweep();
            link.listen();
        }
        link
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[cfg(test)]
    fn on(&self) -> bool {
        self.state().key.is_some()
    }

    /// How it is now.
    pub fn now(&self) -> Now {
        let s = self.state();
        let sum = |f: fn(&Coming) -> u64| s.coming.values().map(f).sum::<u64>() as f32;
        let coming = s.coming.values().max_by_key(|c| c.last).map(|c| {
            let name = if s.coming.len() > 1 { format!("{} files", s.coming.len()) } else { c.name.clone() };
            (name, sum(|c| c.got) / sum(|c| c.size).max(1.0))
        });
        Now {
            on: s.key.is_some(),
            code: s.key.as_ref().map_or_else(String::new, |k| code(k, s.port, &hosts())),
            phone: s.phone.clone(),
            here: s.seen.is_some_and(|t| t.elapsed() < HERE),
            items: s.items.clone(),
            coming,
            trouble: s.trouble,
        }
    }

    /// Files that came since this was asked last.
    pub fn news(&self) -> Vec<Item> {
        std::mem::take(&mut self.state().news)
    }

    /// Something changed: keeps it, and tells the island and a phone that waits.
    fn note(&self, mut s: MutexGuard<'_, State>, items: bool) {
        if items {
            s.rev += 1;
            self.keep(&s);
        }
        drop(s);
        self.changed.notify_all();
        (self.tell)();
    }

    fn keep(&self, s: &State) {
        let items: Vec<Value> = s
            .items
            .iter()
            .map(|i| json!({"id": i.id, "name": i.name, "path": i.path, "from_phone": i.from_phone, "there": i.there, "text": i.kind != Kind::File}))
            .collect();
        let all = json!({"key": s.key.map(|k| hex(&k)), "port": s.port, "phone": s.phone, "items": items});
        let new = self.kept.with_extension("new");
        let done = self.kept.parent().map_or(Ok(()), std::fs::create_dir_all);
        let done = done.and_then(|_| std::fs::write(&new, all.to_string())).and_then(|_| std::fs::rename(&new, &self.kept));
        if let Err(e) = done {
            crate::log(&format!("phone: can't keep the link: {e}"));
        }
        // A text that left the shelf is of no use to anybody.
        for file in std::fs::read_dir(self.texts()).into_iter().flatten().flatten().map(|f| f.path()) {
            if !file.to_string_lossy().ends_with(PART) && !s.items.iter().any(|i| i.path == file) {
                let _ = std::fs::remove_file(file);
            }
        }
    }

    /// Texts aren't files to the user, so they aren't among theirs.
    fn texts(&self) -> PathBuf {
        self.kept.with_file_name("texts")
    }

    /// Turns it on, for a phone to scan the code.
    pub fn turn_on(self: &Arc<Self>) {
        let mut s = self.state();
        if s.key.is_none() {
            s.key = Some(random());
            self.note(s, true);
            self.listen();
        }
    }

    /// Forgets the phone: its key is of no use any more. What it sent stays.
    pub fn turn_off(&self) {
        let mut s = self.state();
        let port = s.port;
        for c in s.coming.drain().map(|c| c.1).collect::<Vec<_>>() {
            drop(c.file);
            let _ = std::fs::remove_file(c.part);
        }
        (s.key, s.phone, s.seen, s.trouble) = (None, None, None, None);
        s.items.clear();
        self.note(s, true);
        // The one who listens finds out.
        let _ = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(300));
    }

    /// Puts files of this computer on the shelf: how many. Folders don't go.
    pub fn add(&self, paths: Vec<PathBuf>) -> usize {
        let new: Vec<Item> = paths
            .into_iter()
            .filter_map(|path| {
                let about = std::fs::metadata(&path).ok().filter(|m| m.is_file())?;
                let name = path.file_name()?.to_string_lossy().into_owned();
                let art = picture(&path);
                Some(Item {
                    id: hex(&random::<16>()),
                    kind: Kind::File,
                    name,
                    size: about.len(),
                    path,
                    from_phone: false,
                    there: false,
                    art,
                })
            })
            .take(SHELF)
            .collect();
        let n = new.len();
        if n > 0 {
            let mut s = self.state();
            for item in new {
                // Again means on top, not twice.
                s.items.retain(|i| i.path != item.path);
                s.items.insert(0, item);
            }
            s.items.truncate(SHELF);
            self.note(s, true);
        }
        n
    }

    /// Puts a text on the shelf, if there is any and it isn't a whole book.
    pub fn add_text(&self, text: &str) -> bool {
        let Some((name, kind)) = about_text(text).filter(|_| text.len() as u64 <= TEXT) else { return false };
        let mut s = self.state();
        let id = hex(&random::<16>());
        let path = self.texts().join(format!("{id}.txt"));
        if let Err(e) = std::fs::create_dir_all(self.texts()).and_then(|_| std::fs::write(&path, text)) {
            crate::log(&format!("phone: can't keep the text: {e}"));
            return false;
        }
        // Again means on top, not twice.
        s.items.retain(|i| i.kind != kind || i.name != name || std::fs::read(&i.path).ok().as_deref() != Some(text.as_bytes()));
        s.items.insert(0, Item { id, kind, name, size: text.len() as u64, path, from_phone: false, there: false, art: None });
        s.items.truncate(SHELF);
        self.note(s, true);
        true
    }

    /// Takes one off the shelf. The file stays.
    pub fn remove(&self, id: &str) {
        let mut s = self.state();
        s.items.retain(|i| i.id != id);
        self.note(s, true);
    }

    /// Where a new file goes, as a name that's free.
    pub fn place(&self, name: &str) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(&self.folder)?;
        take_name(&self.folder, &safe_name(name))
    }

    /// What was left when the app was closed on the way.
    fn sweep(&self) {
        for entry in [&self.folder, &self.texts()].into_iter().flat_map(std::fs::read_dir).flatten().flatten() {
            if entry.file_name().to_string_lossy().ends_with(PART) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    fn listen(self: &Arc<Self>) {
        let me = self.clone();
        std::thread::spawn(move || {
            // Pictures for what was on the shelf before.
            let paths: Vec<(String, PathBuf)> = {
                let s = me.state();
                s.items.iter().filter(|i| i.kind == Kind::File).map(|i| (i.id.clone(), i.path.clone())).collect()
            };
            for (id, path) in paths {
                let art = picture(&path);
                if let Some(i) = me.state().items.iter_mut().find(|i| i.id == id) {
                    i.art = art;
                }
            }
            let key = me.state().key;
            // Turned off and on again, another one listens with the new key.
            while key.is_some() && me.state().key == key {
                // Tests stay on this computer, or the firewall would ask about them.
                #[cfg(test)]
                let (on, ports) = (Ipv4Addr::LOCALHOST, [0]);
                #[cfg(not(test))]
                let (on, ports) = (Ipv4Addr::UNSPECIFIED, PORTS);
                let port = me.state().port;
                let listener = [port].into_iter().chain(ports).find_map(|p| TcpListener::bind((on, p)).ok());
                let mut s = me.state();
                let Some(listener) = listener else {
                    s.trouble = Some("Another app is in the way");
                    me.note(s, false);
                    std::thread::sleep(Duration::from_secs(5));
                    continue;
                };
                s.trouble = None;
                s.port = listener.local_addr().map_or(port, |a| a.port());
                me.note(s, true);
                for stream in listener.incoming() {
                    if me.state().key != key {
                        return;
                    }
                    let Ok(stream) = stream else {
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    };
                    let near = stream.peer_addr().is_ok_and(|a| near(a.ip()));
                    if !near || me.open.load(Ordering::Relaxed) >= SLOTS {
                        continue;
                    }
                    me.open.fetch_add(1, Ordering::Relaxed);
                    let link = me.clone();
                    let served = std::thread::Builder::new().stack_size(256 << 10).spawn(move || {
                        // Counted down however it ends.
                        struct Slot(Arc<Link>);
                        impl Drop for Slot {
                            fn drop(&mut self) {
                                self.0.open.fetch_sub(1, Ordering::Relaxed);
                            }
                        }
                        let slot = Slot(link);
                        let _ = slot.0.serve(stream);
                    });
                    if served.is_err() {
                        me.open.fetch_sub(1, Ordering::Relaxed);
                    }
                }
            }
        });
    }

    /// One connection: a request after the other.
    fn serve(self: &Arc<Self>, mut stream: TcpStream) -> std::io::Result<()> {
        let _ = stream.set_nodelay(true);
        stream.set_write_timeout(Some(Duration::from_secs(30)))?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        let mut buf = Vec::new();
        while let Some(body) = read_request(&mut stream, &mut buf)? {
            let Some(answer) = self.answer(&body) else {
                // It doesn't say why.
                let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                let _ = stream.shutdown(Shutdown::Write);
                return Ok(());
            };
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n", answer.len());
            stream.write_all(&[head.as_bytes(), &answer].concat())?;
            // It's the phone: it may keep the connection a while.
            stream.set_read_timeout(Some(Duration::from_secs(60)))?;
        }
        Ok(())
    }

    /// The sealed answer to a sealed request, or nothing for one without the key.
    fn answer(self: &Arc<Self>, sealed: &[u8]) -> Option<Vec<u8>> {
        let key = self.state().key?;
        let (nonce, ask, body) = unseal(&key, ASKS, sealed)?;
        let about = [SAYS, &nonce].concat();
        let fresh = {
            let mut s = self.state();
            // Unlinked meanwhile.
            if s.key != Some(key) {
                return None;
            }
            if s.done.len() >= ROUND {
                s.done.clear();
                s.round = hex(&random::<8>());
            }
            ask["round"].as_str() == Some(&s.round) && s.done.insert(nonce)
        };
        let round = self.state().round.clone();
        if !fresh {
            return Some(seal(&key, &about, &json!({"ok": false, "round": round, "again": true}), &[]));
        }
        let (mut says, out) = match self.act(&ask, &body) {
            Ok(done) => done,
            Err(why) => (json!({"ok": false, "why": why}), Vec::new()),
        };
        says["round"] = round.into();
        if says["ok"].is_null() {
            says["ok"] = true.into();
        }
        Some(seal(&key, &about, &says, &out))
    }

    fn act(self: &Arc<Self>, ask: &Value, body: &[u8]) -> Result<(Value, Vec<u8>), &'static str> {
        let id = || ask["id"].as_str().filter(|i| i.len() == 32 && i.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("no such file");
        let mut s = self.state();
        let came = s.seen.is_none_or(|t| t.elapsed() >= HERE);
        s.seen = Some(Instant::now());
        match ask["op"].as_str().unwrap_or("") {
            "hello" => {
                let name: String = ask["name"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(40).collect();
                let name = if name.trim().is_empty() { "Phone".into() } else { name.trim().to_string() };
                let new = s.phone.as_ref() != Some(&name);
                s.phone = Some(name);
                if new {
                    self.keep(&s);
                }
                self.note(s, false);
                Ok((json!({"name": computer(), "hosts": hosts()}), Vec::new()))
            }
            "list" => {
                let known = ask["rev"].as_u64();
                if came {
                    self.note(s, false);
                    s = self.state();
                }
                let wait = Duration::from_secs(ask["wait"].as_u64().unwrap_or(0)).min(WAIT);
                let key = s.key;
                let same = |s: &mut State| Some(s.rev) == known && s.key == key;
                let (mut s, _) = self.changed.wait_timeout_while(s, wait, same).unwrap_or_else(|e| e.into_inner());
                s.seen = Some(Instant::now());
                let there = |i: &&Item| i.path.is_file();
                let items: Vec<Value> = s
                    .items
                    .iter()
                    .filter(there)
                    .map(|i| json!({"id": i.id, "name": i.name, "size": i.size, "mine": i.from_phone, "text": i.kind != Kind::File}))
                    .collect();
                Ok((json!({"rev": s.rev, "items": items}), Vec::new()))
            }
            "get" => {
                let id = id()?;
                let path = s.items.iter().find(|i| i.id == id).map(|i| i.path.clone()).ok_or("it's not on the shelf any more")?;
                drop(s);
                let mut file = File::open(&path).map_err(|_| "the file isn't there any more")?;
                let size = file.metadata().map_err(|_| "the file can't be read")?.len();
                let at = ask["at"].as_u64().ok_or("where from?")?;
                let long = (ask["long"].as_u64().unwrap_or(PIECE as u64) as usize).min(PIECE);
                let mut out = Vec::new();
                file.seek(SeekFrom::Start(at)).map_err(|_| "the file can't be read")?;
                file.take(long as u64).read_to_end(&mut out).map_err(|_| "the file can't be read")?;
                if at + out.len() as u64 >= size {
                    let mut s = self.state();
                    if let Some(i) = s.items.iter_mut().find(|i| i.id == id && !i.there) {
                        i.there = true;
                        self.keep(&s);
                        self.note(s, false);
                    }
                }
                Ok((json!({"size": size}), out))
            }
            "put" => {
                let id = id()?;
                drop(s);
                self.put(id, ask, body)
            }
            "drop" => {
                let id = id()?;
                let gone = s.coming.remove(id);
                s.items.retain(|i| i.id != id);
                self.note(s, true);
                if let Some(c) = gone {
                    drop(c.file);
                    let _ = std::fs::remove_file(c.part);
                }
                Ok((json!({}), Vec::new()))
            }
            _ => Err("this Madara is too old for that"),
        }
    }

    /// A piece of a file from the phone. It's told how much is here, so it goes on from there.
    fn put(self: &Arc<Self>, id: &str, ask: &Value, body: &[u8]) -> Result<(Value, Vec<u8>), &'static str> {
        let (size, at) = (ask["size"].as_u64().ok_or("how large?")?, ask["at"].as_u64().ok_or("where to?")?);
        let mut s = self.state();
        if s.items.iter().any(|i| i.id == id) {
            // The answer to the last piece got lost.
            return Ok((json!({"got": size, "done": true}), Vec::new()));
        }
        if !s.coming.contains_key(id) {
            // Those that stopped coming make room.
            let old: Vec<String> = s.coming.iter().filter(|c| c.1.last.elapsed().as_secs() > 600).map(|c| c.0.clone()).collect();
            for c in old.iter().filter_map(|id| s.coming.remove(id)) {
                drop(c.file);
                let _ = std::fs::remove_file(c.part);
            }
            if s.coming.len() >= COMING {
                return Err("too many files at once");
            }
            let text = ask["text"] == true && size <= TEXT;
            let folder = if text { self.texts() } else { self.folder.clone() };
            std::fs::create_dir_all(&folder).map_err(|_| "can't make the folder for it")?;
            let part = folder.join(format!("{id}{PART}"));
            let file = File::create(&part).map_err(|_| "can't write to the folder for it")?;
            let name = safe_name(ask["name"].as_str().unwrap_or(""));
            s.coming.insert(id.into(), Coming { name, text, part, size, got: 0, file, last: Instant::now() });
        }
        let c = s.coming.get_mut(id).ok_or("no such file")?;
        if c.size != size || size.saturating_sub(c.got) < body.len() as u64 {
            return Err("the file changed on the way");
        }
        c.last = Instant::now();
        if at != c.got {
            return Ok((json!({"got": c.got, "done": false}), Vec::new()));
        }
        if c.file.write_all(body).is_err() {
            // Part of it may have been written: none of it can be used.
            if let Some(c) = s.coming.remove(id) {
                drop(c.file);
                let _ = std::fs::remove_file(c.part);
            }
            self.note(s, false);
            return Err("the computer's disk is full");
        }
        c.got += body.len() as u64;
        let got = c.got;
        if got < size {
            self.note(s, false);
            return Ok((json!({"got": got, "done": false}), Vec::new()));
        }
        let Some(c) = s.coming.remove(id) else { return Err("no such file") };
        drop(c.file);
        if c.text {
            let path = c.part.with_file_name(format!("{id}.txt"));
            let about = std::fs::read_to_string(&c.part).ok().and_then(|t| about_text(&t));
            let kept = about.filter(|_| std::fs::rename(&c.part, &path).is_ok());
            let Some((name, kind)) = kept else {
                let _ = std::fs::remove_file(&c.part);
                self.note(s, false);
                return Err("there's no text in it");
            };
            let item = Item { id: id.into(), kind, name, size, path, from_phone: true, there: true, art: None };
            self.came(s, item);
            return Ok((json!({"got": size, "done": true}), Vec::new()));
        }
        drop(s);
        let path = take_name(&self.folder, &c.name).and_then(|p| std::fs::rename(&c.part, &p).map(|_| p));
        let path = path.map_err(|_| "can't write to the folder for it")?;
        let name = path.file_name().map_or(c.name, |n| n.to_string_lossy().into_owned());
        let art = picture(&path);
        let item = Item { id: id.into(), kind: Kind::File, name, size, path, from_phone: true, there: true, art };
        self.came(self.state(), item);
        Ok((json!({"got": size, "done": true}), Vec::new()))
    }

    fn came(&self, mut s: MutexGuard<'_, State>, item: Item) {
        s.news.push(item.clone());
        s.items.insert(0, item);
        s.items.truncate(SHELF);
        self.note(s, true);
    }
}

/// What a file looks like, small.
fn picture(path: &Path) -> Option<Arc<Art>> {
    crate::sys::share::picture(path).map(Arc::new)
}

fn item(v: &Value) -> Option<Item> {
    let path = PathBuf::from(v["path"].as_str()?);
    let size = std::fs::metadata(&path).ok().filter(|m| m.is_file())?.len();
    let text = |k: &str| v[k].as_str().map(str::to_string);
    let (name, kind) = match v["text"] == true {
        true => about_text(&std::fs::read_to_string(&path).ok()?)?,
        false => (text("name")?, Kind::File),
    };
    let is = |k: &str| v[k].as_bool().unwrap_or(false);
    Some(Item { id: text("id")?, kind, name, size, path, from_phone: is("from_phone"), there: is("there"), art: None })
}

/// The next request's body. `buf` keeps what came after it.
fn read_request(stream: &mut impl Read, buf: &mut Vec<u8>) -> std::io::Result<Option<Vec<u8>>> {
    let bad = || std::io::Error::from(std::io::ErrorKind::InvalidData);
    let mut part = vec![0; 32 << 10];
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > HEAD {
            return Err(bad());
        }
        match stream.read(&mut part)? {
            0 if buf.is_empty() => return Ok(None),
            0 => return Err(bad()),
            n => buf.extend(&part[..n]),
        }
    };
    let head = std::str::from_utf8(&buf[..end]).map_err(|_| bad())?;
    let mut lines = head.split("\r\n");
    if !lines.next().is_some_and(|l| l.starts_with("POST /v1 HTTP/1.")) {
        return Err(bad());
    }
    let long = lines.filter_map(|l| l.split_once(':')).find(|l| l.0.eq_ignore_ascii_case("content-length"));
    let long: usize = long.and_then(|l| l.1.trim().parse().ok()).filter(|n| *n <= MOST).ok_or_else(bad)?;
    let all = end + 4 + long;
    while buf.len() < all {
        match stream.read(&mut part)? {
            0 => return Err(bad()),
            n => buf.extend(&part[..n]),
        }
    }
    let rest = buf.split_off(all);
    let body = std::mem::replace(buf, rest).split_off(end + 4);
    Ok(Some(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Phone {
        key: Key,
        port: u16,
        round: String,
    }

    impl Phone {
        fn post(&self, body: &[u8]) -> Option<Vec<u8>> {
            let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)).unwrap();
            let head = format!("POST /v1 HTTP/1.1\r\nHost: x\r\ncontent-length: {}\r\nConnection: close\r\n\r\n", body.len());
            s.write_all(&[head.as_bytes(), body].concat()).unwrap();
            let mut got = Vec::new();
            let mut part = [0; 4096];
            loop {
                if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8(got[..i].to_vec()).unwrap();
                    if !head.starts_with("HTTP/1.1 200") {
                        return None;
                    }
                    let long: usize = head.split("Content-Length: ").nth(1).unwrap().split("\r\n").next().unwrap().parse().unwrap();
                    if got.len() >= i + 4 + long {
                        return Some(got[i + 4..].to_vec());
                    }
                }
                let n = s.read(&mut part).unwrap();
                assert!(n > 0, "closed early");
                got.extend(&part[..n]);
            }
        }

        fn ask(&mut self, mut ask: Value, body: &[u8]) -> (Value, Vec<u8>) {
            loop {
                ask["round"] = self.round.clone().into();
                let sealed = seal(&self.key, ASKS, &ask, body);
                let answer = self.post(&sealed).expect("it knows the key");
                let (_, says, out) = unseal(&self.key, &[SAYS, &sealed[..12]].concat(), &answer).unwrap();
                if says["again"] == true {
                    assert_ne!(says["round"], self.round.as_str());
                    self.round = says["round"].as_str().unwrap().into();
                    continue;
                }
                return (says, out);
            }
        }
    }

    fn linked(name: &str) -> (Arc<Link>, Phone, PathBuf) {
        let dir = std::env::temp_dir().join(format!("madara-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let link = Link::start(dir.join("link.json"), dir.join("in"), || {});
        assert!(!link.on());
        link.turn_on();
        // It's told once more when it listens.
        for _ in 0..300 {
            if link.state().rev > 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let (key, port) = {
            let s = link.state();
            (s.key.unwrap(), s.port)
        };
        (link, Phone { key, port, round: String::new() }, dir)
    }

    #[test]
    fn files_go_both_ways() {
        let (link, mut phone, dir) = linked("both");
        assert_eq!(phone.ask(json!({"op": "hello", "name": "My iPhone\n"}), &[]).0["ok"], true);
        assert!(link.now().here && link.now().phone.as_deref() == Some("My iPhone"));
        // From the phone, in three pieces, one of them sent again.
        let file: Vec<u8> = (0..2_300_000u32).map(|i| (i * 7 + i / 251) as u8).collect();
        let id = "0123456789abcdef0123456789abcdef";
        let mut at = 0;
        while at < file.len() {
            let to = (at + PIECE).min(file.len());
            let ask = json!({"op": "put", "id": id, "name": "../../IMG 1.jpg", "size": file.len(), "at": at});
            let (says, _) = phone.ask(ask.clone(), &file[at..to]);
            assert_eq!(says["got"], to);
            if at == 0 {
                assert_eq!(phone.ask(ask, &file[at..to]).0["got"], to, "not written twice");
            }
            at = to;
        }
        let news = link.news();
        assert_eq!((news.len(), news[0].name.as_str()), (1, "_.._IMG 1.jpg"));
        assert_eq!(std::fs::read(&news[0].path).unwrap(), file);
        assert!(news[0].path.starts_with(dir.join("in")));
        // To the phone.
        let mine = dir.join("notes.txt");
        std::fs::write(&mine, &file[..1_500_000]).unwrap();
        assert_eq!(link.add(vec![mine.clone(), dir.clone(), mine]), 2, "a folder doesn't go");
        let (says, _) = phone.ask(json!({"op": "list"}), &[]);
        assert_eq!(says["items"].as_array().unwrap().len(), 2, "the same file is there once");
        let item = &says["items"][0];
        let mut got = Vec::new();
        while (got.len() as u64) < item["size"].as_u64().unwrap() {
            got.extend(phone.ask(json!({"op": "get", "id": item["id"], "at": got.len()}), &[]).1);
        }
        assert_eq!(got, file[..1_500_000]);
        assert!(link.now().items[0].there);
        // It's all still there the next time.
        let again = Link::start(dir.join("link.json"), dir.join("in"), || {});
        assert_eq!(again.state().items.len(), 2);
        assert_eq!(again.state().key, Some(phone.key));
        again.turn_off();
        link.turn_off();
        assert!(!link.on());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn texts_go_both_ways() {
        let (link, mut phone, dir) = linked("texts");
        let files = || std::fs::read_dir(dir.join("texts")).unwrap().count();
        // To the phone: the same again is there once.
        assert!(!link.add_text(" \n ") && !link.add_text(&"x".repeat(TEXT as usize + 1)));
        assert!(link.add_text("https://example.com/a?b=c\n") && link.add_text("Two\nlines") && link.add_text("https://example.com/a?b=c\n"));
        assert_eq!(files(), 2);
        let (says, _) = phone.ask(json!({"op": "list"}), &[]);
        assert_eq!((says["items"].as_array().unwrap().len(), &says["items"][0]["text"]), (2, &json!(true)));
        assert_eq!(phone.ask(json!({"op": "get", "id": says["items"][0]["id"], "at": 0}), &[]).1, b"https://example.com/a?b=c\n");
        // From the phone.
        let mut put = |id: &str, text: &[u8]| phone.ask(json!({"op": "put", "id": id, "name": "Text.txt", "size": text.len(), "at": 0, "text": true}), text).0;
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(put(id, "  Grüße 🎉\nmore".as_bytes())["done"], true);
        for (i, bad) in [&b"\xFF\xFE"[..], b"", b" "].into_iter().enumerate() {
            assert_eq!(put(&format!("{i:032}"), bad)["ok"], false);
        }
        let news = link.news();
        assert_eq!((news.len(), news[0].name.as_str(), news[0].kind), (1, "Grüße 🎉", Kind::Text));
        assert_eq!(std::fs::read_to_string(&news[0].path).unwrap(), "  Grüße 🎉\nmore");
        assert!(!dir.join("in").exists(), "it isn't among the user's files");
        let again = Link::start(dir.join("link.json"), dir.join("in"), || {});
        assert_eq!(again.now().items.iter().map(|i| i.kind).collect::<Vec<_>>(), [Kind::Text, Kind::Link, Kind::Text]);
        // What leaves the shelf leaves the disk.
        link.remove(id);
        assert_eq!(files(), 2);
        link.turn_off();
        assert_eq!(files(), 0);
        again.turn_off();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_link_is_only_a_link() {
        let kind = |t: &str| about_text(t).map(|a| a.1);
        assert_eq!(kind(" HTTPS://a.b/c \n"), Some(Kind::Link));
        for text in ["see https://a.b", "https://a.b c", "file:///c:/a.exe", "http://a\u{202E}b", "é"] {
            assert_eq!(kind(text), Some(Kind::Text), "{text}");
        }
        assert_eq!(about_text(&"ü".repeat(70)).unwrap().0.chars().count(), 60);
    }

    #[test]
    fn a_waiting_phone_hears_of_news() {
        let (link, mut phone, dir) = linked("wait");
        let (says, _) = phone.ask(json!({"op": "list"}), &[]);
        let (file, other) = (dir.join("a.txt"), link.clone());
        std::fs::write(&file, "a").unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            other.add(vec![file]);
        });
        let start = Instant::now();
        let (says, _) = phone.ask(json!({"op": "list", "rev": says["rev"], "wait": 20}), &[]);
        assert_eq!(says["items"].as_array().unwrap().len(), 1);
        assert!(start.elapsed() < Duration::from_secs(5));
        link.turn_off();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_without_the_key_and_nothing_twice() {
        let (link, mut phone, dir) = linked("key");
        phone.ask(json!({"op": "hello", "name": "a"}), &[]);
        let stranger = Phone { key: [7; 32], ..phone };
        assert!(stranger.post(&seal(&stranger.key, ASKS, &json!({"op": "list"}), &[])).is_none());
        assert!(stranger.post(b"short").is_none());
        let phone = Phone { key: link.state().key.unwrap(), ..stranger };
        // Heard on the network and sent again, it isn't done again.
        let id = "00000000000000000000000000000001";
        let ask = json!({"op": "put", "id": id, "name": "a", "size": 10, "at": 0, "round": phone.round});
        let sealed = seal(&phone.key, ASKS, &ask, b"hello");
        let about = [SAYS, &sealed[..12]].concat();
        let first = unseal(&phone.key, &about, &phone.post(&sealed).unwrap()).unwrap().1;
        assert_eq!(first["got"], 5);
        let second = unseal(&phone.key, &about, &phone.post(&sealed).unwrap()).unwrap().1;
        assert_eq!((&second["ok"], &second["got"]), (&json!(false), &Value::Null));
        // Changed on the way it's nothing, and an answer isn't a request.
        let mut changed = seal(&phone.key, ASKS, &ask, b"hello");
        *changed.last_mut().unwrap() ^= 1;
        assert!(phone.post(&changed).is_none());
        assert!(phone.post(&seal(&phone.key, SAYS, &ask, b"hello")).is_none());
        link.turn_off();
        assert_eq!(std::fs::read_dir(dir.join("in")).unwrap().count(), 0, "what was on its way is gone");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names_are_safe() {
        for (raw, safe) in [
            ("IMG_0001.HEIC", "IMG_0001.HEIC"),
            (r"..\..\Startup\a.exe", "_.._Startup_a.exe"),
            ("a:b?.txt", "a_b_.txt"),
            ("photo\u{202E}gpj.exe", "photo_gpj.exe"),
            ("  ", "File"),
            ("..", "File"),
            ("con.txt", "_con.txt"),
            ("LPT1", "_LPT1"),
            ("name. . ", "name"),
            ("été 🎉.png", "été 🎉.png"),
        ] {
            assert_eq!(safe_name(raw), safe, "{raw:?}");
        }
        assert!(safe_name(&"x".repeat(500)).len() <= 100);
        assert!(harmless(Path::new("a.JPG")) && !harmless(Path::new("a.jpg.exe")) && !harmless(Path::new("a.lnk")));
    }

    #[test]
    fn the_code_is_small() {
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI");
        let code = code(&[0xAB; 32], PORTS[0], &["192.168.1.20".into(), "100.101.102.103".into(), "desktop-abc1234.local".into()]);
        let (n, dark) = squares(&code).unwrap();
        assert!(n <= 45, "{n}");
        assert!(dark[0] && dark[n - 1] && dark[n * (n - 1)], "its three corners");
        assert!(near("192.168.1.4".parse().unwrap()) && near("100.64.1.1".parse().unwrap()));
        assert!(!near("8.8.8.8".parse().unwrap()) && !near("100.1.1.1".parse().unwrap()));
    }

    /// For the live tests of the phone apps: answers them for a minute. The code goes in the file
    /// that MADARA_CODE names.
    #[test]
    #[ignore = "waits for a phone app's test"]
    fn serves_live() {
        let dir = std::env::temp_dir().join(format!("madara-test-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("link.json"), format!("{{\"port\":{}}}", PORTS[1])).unwrap();
        let link = Link::start(dir.join("link.json"), dir.join("in"), || {});
        link.turn_on();
        std::thread::sleep(Duration::from_millis(300));
        let code = {
            let s = link.state();
            code(&s.key.unwrap(), s.port, &["127.0.0.1".into()])
        };
        std::fs::write(std::env::var("MADARA_CODE").unwrap(), format!("{SCHEME}{code}")).unwrap();
        std::thread::sleep(Duration::from_secs(60));
        let names: Vec<String> = link.news().into_iter().map(|i| i.name).collect();
        link.turn_off();
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(names, ["From the phone 🎉.bin", "https://example.com/é?a=b", "empty.txt"]);
    }

    /// For android/try.sh: a computer for the app in an emulator, until the file that
    /// MADARA_STOP names is there. Shares what's in MADARA_SHELF, and what comes goes in MADARA_GOT.
    #[test]
    #[ignore = "waits for the Android app"]
    fn serves_an_emulator() {
        let of = |name: &str| PathBuf::from(std::env::var(name).unwrap());
        let (got, stop) = (of("MADARA_GOT"), of("MADARA_STOP"));
        std::fs::create_dir_all(&got).unwrap();
        let link = Link::start(got.join("link.json"), got.clone(), || {});
        link.turn_on();
        std::thread::sleep(Duration::from_millis(300));
        link.add(std::fs::read_dir(of("MADARA_SHELF")).unwrap().map(|f| f.unwrap().path()).collect());
        link.add_text("https://example.com/copied");
        let code = {
            let s = link.state();
            // What the emulator calls the computer it's on.
            code(&s.key.unwrap(), s.port, &["10.0.2.2".into()])
        };
        std::fs::write(of("MADARA_CODE"), format!("{SCHEME}{code}")).unwrap();
        let end = Instant::now() + Duration::from_secs(1200);
        while !stop.exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(200));
        }
        link.turn_off();
    }

    /// The apps have to agree on this, to the bit: their tests have the same bytes.
    #[test]
    fn sealed_as_on_the_phone() {
        let key: Key = std::array::from_fn(|i| i as u8);
        let sealed = "000102030405060708090a0b";
        let nonce: [u8; 12] = std::array::from_fn(|i| i as u8);
        let plain = [&13u32.to_be_bytes()[..], b"{\"op\":\"list\"}", b"piece"].concat();
        let out = ChaCha20Poly1305::new(&key.into()).encrypt(&nonce.into(), Payload { msg: &plain, aad: ASKS }).unwrap();
        println!("SEALED {sealed}{}", hex(&out));
        let (_, ask, body) = unseal(&key, ASKS, &[&nonce[..], &out].concat()).unwrap();
        assert_eq!((ask["op"].as_str(), body.as_slice()), (Some("list"), &b"piece"[..]));
        println!("CODE {}{}", SCHEME, code(&key, PORTS[0], &["192.168.1.20".into(), "my-pc.local".into()]));
    }
}
