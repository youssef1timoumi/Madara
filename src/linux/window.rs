//! The island's window on X11, which desktops with Wayland have too, as XWayland: there it
//! can be where it wants and above the others, which Wayland's own windows can't.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::error::Error;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::screensaver::ConnectionExt as _;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::keys::Keys;
use super::{Point, Rect};
use crate::app::{self, T_FULL, Typed, Wake, with};
use crate::draw::{Align, Color, Face, Painter, r, white};

type Fail = Box<dyn Error>;

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        CLIPBOARD,
        UTF8_STRING,
        WM_PROTOCOLS,
        WM_DELETE_WINDOW,
        _NET_ACTIVE_WINDOW,
        _NET_WM_NAME,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WORKAREA,
        ISLAND_OPEN,
        ISLAND_PASTE,
    }
}

/// The battery is looked at every so many times the screen is.
const POWER: u32 = 5;

pub struct Desk {
    pub conn: RustConnection,
    pub root: u32,
    pub atoms: Atoms,
    /// The island's window.
    win: u32,
    gc: u32,
    /// See-through pixels, if the screen has them.
    depth: u8,
    visual: u32,
    colors: u32,
    /// Nothing mixes the windows: the island's has to be cut out.
    cut: bool,
    pub timers: RefCell<BTreeMap<usize, Instant>>,
    keys: RefCell<Keys>,
    /// Where the pointer last was, and whether on the island.
    pointer: Cell<Point>,
    inside: Cell<bool>,
    /// Where the window is, and what of it takes the pointer.
    at: Cell<Point>,
    size: Cell<(i32, i32)>,
    reach: Cell<Rect>,
    /// The window that had the keyboard before a reason was typed.
    typed_in: Cell<Option<u32>>,
    menu: RefCell<Option<Menu>>,
    raised: Cell<Instant>,
    quit: Cell<bool>,
}

thread_local! {
    static DESK: OnceCell<Rc<Desk>> = const { OnceCell::new() };
}

pub fn desk() -> Option<Rc<Desk>> {
    DESK.with(|d| d.get().cloned())
}

/// News from the other threads, and what wakes this one for them.
static NEWS: Mutex<Vec<Wake>> = Mutex::new(Vec::new());
static BELL: OnceLock<UnixStream> = OnceLock::new();

#[derive(Clone, Copy)]
pub struct Window;

impl Window {
    pub fn send(&self, news: Wake) {
        NEWS.lock().unwrap().push(news);
        if let Some(mut bell) = BELL.get() {
            // Full only if it's ringing already.
            let _ = bell.write(&[1]);
        }
    }

    /// Wakes the app after so many milliseconds, or not any more.
    pub fn timer(&self, id: usize, ms: Option<u32>) {
        let Some(d) = desk() else { return };
        match ms {
            Some(ms) => d.timers.borrow_mut().insert(id, Instant::now() + Duration::from_millis(ms as u64)),
            None => d.timers.borrow_mut().remove(&id),
        };
    }

    pub fn present(&self, p: &Painter, at: Point, area: Rect) {
        if let Some(d) = desk() {
            let _ = d.present(p, at, area);
        }
    }

    /// The part of the window that takes the pointer. The rest is see-through.
    pub fn reach(&self, area: Rect) {
        let Some(d) = desk() else { return };
        if d.reach.replace(area) != area {
            let _ = d.conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, d.win, 0, 0, &[rectangle(area)]);
        }
    }

    pub fn show(&self, on: bool) {
        let Some(d) = desk() else { return };
        if on {
            let _ = d.conn.map_window(d.win);
            d.raise();
            with(|a| a.island.dirty = true);
        } else {
            let _ = d.conn.unmap_window(d.win);
            d.inside.set(false);
        }
    }
}

fn rectangle(a: Rect) -> Rectangle {
    Rectangle { x: a.left as i16, y: a.top as i16, width: (a.right - a.left).max(0) as u16, height: (a.bottom - a.top).max(0) as u16 }
}

impl Desk {
    fn open() -> Result<Option<Self>, Fail> {
        let (conn, number) = x11rb::connect(None)?;
        let atoms = Atoms::new(&conn)?.reply()?;
        // Whoever has this is the island that's already running: it's asked to open.
        let one = conn.intern_atom(false, format!("_{}_S{number}", env!("CARGO_PKG_NAME")).as_bytes())?.reply()?.atom;
        let owner = conn.get_selection_owner(one)?.reply()?.owner;
        if owner != x11rb::NONE {
            let message = ClientMessageEvent::new(32, owner, atoms.ISLAND_OPEN, [0u32; 5]);
            conn.send_event(false, owner, EventMask::NO_EVENT, message)?;
            conn.sync()?;
            return Ok(None);
        }
        let screen = conn.setup().roots[number].clone();
        let clear = screen.allowed_depths.iter().find(|d| d.depth == 32).and_then(|d| {
            d.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR && v.red_mask == 0xFF0000).map(|v| v.visual_id)
        });
        let mixer = conn.intern_atom(false, format!("_NET_WM_CM_S{number}").as_bytes())?.reply()?.atom;
        let mixed = conn.get_selection_owner(mixer)?.reply()?.owner != x11rb::NONE;
        let (depth, visual) = clear.map_or((screen.root_depth, screen.root_visual), |v| (32, v));
        let colors = conn.generate_id()?;
        conn.create_colormap(ColormapAlloc::NONE, colors, screen.root, visual)?;
        let win = conn.generate_id()?;
        let events = EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::POINTER_MOTION
            | EventMask::ENTER_WINDOW
            | EventMask::LEAVE_WINDOW
            | EventMask::KEY_PRESS
            | EventMask::FOCUS_CHANGE
            | EventMask::VISIBILITY_CHANGE
            | EventMask::EXPOSURE;
        let look = CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .colormap(colors)
            .override_redirect(1)
            .event_mask(events);
        conn.create_window(depth, win, screen.root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, visual, &look)?;
        conn.change_property8(PropMode::REPLACE, win, atoms._NET_WM_NAME, atoms.UTF8_STRING, crate::NAME.as_bytes())?;
        class(&conn, win)?;
        let dock = [atoms._NET_WM_WINDOW_TYPE_DOCK];
        conn.change_property32(PropMode::REPLACE, win, atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &dock)?;
        conn.set_selection_owner(win, one, x11rb::CURRENT_TIME)?;
        let gc = conn.generate_id()?;
        conn.create_gc(gc, win, &CreateGCAux::new())?;
        conn.change_window_attributes(screen.root, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE))?;
        let _ = conn.randr_select_input(screen.root, randr::NotifyMask::SCREEN_CHANGE);
        let keys = RefCell::new(read_keys(&conn)?);
        Ok(Some(Self {
            root: screen.root,
            conn,
            atoms,
            win,
            gc,
            depth,
            visual,
            colors,
            cut: !mixed || clear.is_none(),
            timers: RefCell::default(),
            keys,
            pointer: Cell::default(),
            inside: Cell::new(false),
            at: Cell::new(Point { x: i32::MIN, y: 0 }),
            size: Cell::new((0, 0)),
            reach: Cell::default(),
            typed_in: Cell::new(None),
            menu: RefCell::new(None),
            raised: Cell::new(Instant::now()),
            quit: Cell::new(false),
        }))
    }

    fn present(&self, p: &Painter, at: Point, area: Rect) -> Result<(), Fail> {
        let mut area = area;
        let mut change = ConfigureWindowAux::new();
        let (moved, sized) = (self.at.replace(at) != at, self.size.replace(p.size) != p.size);
        if sized {
            change = change.width(p.size.0 as u32).height(p.size.1 as u32);
            area = Rect { left: 0, top: 0, right: p.size.0, bottom: p.size.1 };
        }
        if moved || sized {
            self.conn.configure_window(self.win, &change.x(at.x).y(at.y))?;
        }
        if self.cut {
            let rows = solid(p);
            self.conn.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::YX_SORTED, self.win, 0, 0, &rows)?;
        }
        put(&self.conn, self.win, self.gc, self.depth, p, area)
    }

    fn raise(&self) {
        self.raised.set(Instant::now());
        let _ = self.conn.configure_window(self.win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
    }

    pub fn property(&self, window: u32, name: u32, kind: impl Into<u32>) -> Option<GetPropertyReply> {
        let kind: u32 = kind.into();
        self.conn.get_property(false, window, name, kind, 0, 1 << 16).ok()?.reply().ok().filter(|r| r.format != 0)
    }

    fn numbers(&self, window: u32, name: u32, kind: impl Into<u32>) -> Vec<u32> {
        self.property(window, name, kind).and_then(|p| Some(p.value32()?.collect())).unwrap_or_default()
    }
}

/// What the desktop knows the app's windows by.
pub fn class(conn: &RustConnection, win: u32) -> Result<(), Fail> {
    let id = env!("CARGO_PKG_NAME");
    let names = format!("{id}\0{id}\0");
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, names.as_bytes())?;
    Ok(())
}

/// Sends `area` of the bitmap to a window.
pub fn put(conn: &RustConnection, win: u32, gc: u32, depth: u8, p: &Painter, area: Rect) -> Result<(), Fail> {
    let (wide, high) = (area.right - area.left, area.bottom - area.top);
    if wide <= 0 || high <= 0 {
        return Ok(());
    }
    let pixels = p.copy(area);
    // As many rows at once as a request can be long.
    let rows = ((conn.maximum_request_bytes() - 64) / (wide as usize * 4)).max(1);
    for (i, part) in pixels.as_flattened().chunks(rows * wide as usize * 4).enumerate() {
        let (y, h) = (area.top + (i * rows) as i32, part.len() / (wide as usize * 4));
        conn.put_image(ImageFormat::Z_PIXMAP, win, gc, wide as u16, h as u16, area.left as i16, y as i16, 0, depth, part)?;
    }
    Ok(())
}

/// The rows of what isn't see-through.
fn solid(p: &Painter) -> Vec<Rectangle> {
    let all = p.copy(Rect { left: 0, top: 0, right: p.size.0, bottom: p.size.1 });
    all.chunks(p.size.0 as usize)
        .enumerate()
        .filter_map(|(y, row)| {
            let from = row.iter().position(|c| c[3] > 160)?;
            let to = row.iter().rposition(|c| c[3] > 160)?;
            Some(Rectangle { x: from as i16, y: y as i16, width: (to - from + 1) as u16, height: 1 })
        })
        .collect()
}

fn read_keys(conn: &RustConnection) -> Result<Keys, Fail> {
    let (first, last) = (conn.setup().min_keycode, conn.setup().max_keycode);
    Ok(Keys::new(first, conn.get_keyboard_mapping(first, last - first + 1)?.reply()?))
}

/// Where the pointer is, as far as X11 knows: on Wayland that's only while it's on one of
/// its windows, so elsewhere it's nowhere.
pub fn cursor() -> Option<Point> {
    desk().filter(|d| d.inside.get()).map(|d| d.pointer.get())
}

/// How many milliseconds ago the mouse or a key was used. On Wayland X11 only hears of what's
/// done in its own windows, which says nothing.
pub fn idle() -> Option<u32> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return None;
    }
    let d = desk()?;
    let last = d.conn.screensaver_query_info(d.root).ok()?.reply().ok()?;
    Some(last.ms_since_user_input)
}

/// The main screen, the part of it the desktop's bars leave, and its scale.
pub fn screen() -> (Rect, Rect, f32) {
    let plain = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
    let Some(d) = desk() else { return (plain, plain, 1.0) };
    let monitors = d.conn.randr_get_monitors(d.root, true).ok().and_then(|m| m.reply().ok()).map(|m| m.monitors);
    let main = monitors.as_ref().and_then(|m| m.iter().find(|m| m.primary).or(m.first()));
    let rect = match main {
        Some(m) => {
            let (x, y) = (m.x as i32, m.y as i32);
            Rect { left: x, top: y, right: x + m.width as i32, bottom: y + m.height as i32 }
        }
        None => {
            let size = d.conn.get_geometry(d.root).ok().and_then(|g| g.reply().ok());
            size.map_or(plain, |g| Rect { left: 0, top: 0, right: g.width as i32, bottom: g.height as i32 })
        }
    };
    let mut work = rect;
    // Of all the screens together.
    if let [x, y, w, h, ..] = d.numbers(d.root, d.atoms._NET_WORKAREA, AtomEnum::CARDINAL)[..] {
        let (x, y) = (x as i32, y as i32);
        let cut = Rect {
            left: rect.left.max(x),
            top: rect.top.max(y),
            right: rect.right.min(x + w as i32),
            bottom: rect.bottom.min(y + h as i32),
        };
        // A bar between two screens isn't at this one's edge.
        if cut.right - cut.left > (rect.right - rect.left) / 2 && cut.bottom - cut.top > (rect.bottom - rect.top) / 2 {
            work = cut;
        }
    }
    let set = d.property(d.root, AtomEnum::RESOURCE_MANAGER.into(), AtomEnum::STRING);
    let set = set.map(|p| String::from_utf8_lossy(&p.value).into_owned()).unwrap_or_default();
    let dpi = set.lines().find_map(|l| l.strip_prefix("Xft.dpi:")?.trim().parse::<f32>().ok());
    (rect, work, (dpi.unwrap_or(96.0) / 96.0).clamp(1.0, 4.0))
}

/// Whether the window in front fills the screen. Nothing here is `told` about it.
pub fn filled(screen: &Rect, _told: bool) -> bool {
    let Some(d) = desk() else { return false };
    let Some(&front) = d.numbers(d.root, d.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW).first() else { return false };
    if front == 0 || !d.numbers(front, d.atoms._NET_WM_STATE, AtomEnum::ATOM).contains(&d.atoms._NET_WM_STATE_FULLSCREEN) {
        return false;
    }
    let at = d.conn.translate_coordinates(front, d.root, 0, 0).ok().and_then(|t| t.reply().ok());
    at.is_none_or(|at| {
        let (x, y) = (at.dst_x as i32, at.dst_y as i32);
        (screen.left..screen.right).contains(&x) && (screen.top..screen.bottom).contains(&y)
    })
}

/// The island never takes the keyboard, except to type in it.
pub fn take_keyboard() {
    let Some(d) = desk() else { return };
    let front = d.conn.get_input_focus().ok().and_then(|f| f.reply().ok()).map(|f| f.focus);
    if front.is_some_and(|f| f != d.win) {
        d.typed_in.set(front);
    }
    let _ = d.conn.set_input_focus(InputFocus::POINTER_ROOT, d.win, x11rb::CURRENT_TIME);
}

pub fn give_keyboard_back() {
    if let Some(d) = desk()
        && let Some(to) = d.typed_in.take()
    {
        let _ = d.conn.set_input_focus(InputFocus::POINTER_ROOT, to, x11rb::CURRENT_TIME);
    }
}

pub fn run() -> Result<(), Fail> {
    let Some(new) = Desk::open()? else { return Ok(()) };
    DESK.with(|d| d.set(Rc::new(new)).ok());
    let d = desk().ok_or("no screen")?;
    let (mut heard, bell) = UnixStream::pair()?;
    heard.set_nonblocking(true)?;
    bell.set_nonblocking(true)?;
    let _ = BELL.set(bell);
    app::start(Window)?;
    d.conn.map_window(d.win)?;

    let mut frame = Instant::now();
    let mut looks = 0;
    while !d.quit.get() {
        while let Some(event) = d.conn.poll_for_event()? {
            d.event(event);
        }
        let _ = heard.read(&mut [0; 64]);
        let news = std::mem::take(&mut *NEWS.lock().unwrap());
        for news in news {
            with(|a| a.wake(news));
        }
        let now = Instant::now();
        let due: Vec<usize> = d.timers.borrow().iter().filter(|t| *t.1 <= now).map(|t| *t.0).collect();
        for id in due {
            // Windows' timers go on until they're stopped, and the app counts on that.
            match id {
                T_FULL => {
                    d.timers.borrow_mut().insert(id, now + Duration::from_secs(1));
                    app::step_aside();
                    with(|a| {
                        a.remind();
                        a.look_around();
                        a.look_at_phone();
                    });
                    looks += 1;
                    if looks % POWER == 0 {
                        with(|a| a.power_changed());
                    }
                }
                _ => {
                    let bars = id == app::T_BARS;
                    let next = now + Duration::from_millis(50);
                    if bars { d.timers.borrow_mut().insert(id, next) } else { d.timers.borrow_mut().remove(&id) };
                    with(|a| a.on_timer(id));
                }
            }
        }
        let moving = with(|a| a.draw()).unwrap_or(false);
        super::prefs::draw();
        d.conn.flush()?;
        // Answers to questions asked meanwhile may have brought events with them.
        if let Some(event) = d.conn.poll_for_event()? {
            d.event(event);
            continue;
        }
        let wait = if moving {
            let next = frame + Duration::from_micros(16_600);
            frame = next.max(Instant::now());
            Some(frame)
        } else {
            d.timers.borrow().values().min().copied()
        };
        sleep(&[d.conn.stream().as_raw_fd(), heard.as_raw_fd()], wait);
    }
    app::stop();
    d.conn.destroy_window(d.win)?;
    d.conn.flush()?;
    Ok(())
}

/// Until there's something to read, or the time comes.
fn sleep(files: &[RawFd], until: Option<Instant>) {
    let mut polls: Vec<_> = files.iter().map(|&fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
    let ms = until.map_or(-1, |t| {
        let left = t.saturating_duration_since(Instant::now());
        left.as_micros().div_ceil(1000).min(60_000) as i32
    });
    unsafe {
        libc::poll(polls.as_mut_ptr(), polls.len() as libc::nfds_t, ms);
    }
}

impl Desk {
    pub fn symbol(&self, code: u8, state: u16) -> xkeysym::Keysym {
        self.keys.borrow().symbol(code, state)
    }

    fn point(&self, x: i16, y: i16) -> (f32, f32) {
        let s = with(|a| a.island.p.scale).unwrap_or(1.0);
        (x as f32 / s, y as f32 / s)
    }

    fn event(&self, event: Event) {
        if super::prefs::event(self, &event) || self.menu_event(&event) {
            return;
        }
        match event {
            Event::MotionNotify(e) => {
                self.pointer.set(Point { x: e.root_x as i32, y: e.root_y as i32 });
                self.inside.set(true);
                let at = self.point(e.event_x, e.event_y);
                with(|a| a.pointer(at));
            }
            Event::EnterNotify(e) => {
                self.pointer.set(Point { x: e.root_x as i32, y: e.root_y as i32 });
                self.inside.set(true);
                let at = self.point(e.event_x, e.event_y);
                with(|a| a.pointer(at));
            }
            // Pressing a button counts as leaving and entering, too.
            Event::LeaveNotify(e) if e.mode != NotifyMode::GRAB => {
                self.inside.set(false);
                with(|a| a.pointer_left());
            }
            Event::ButtonPress(e) => {
                self.pointer.set(Point { x: e.root_x as i32, y: e.root_y as i32 });
                self.inside.set(true);
                match e.detail {
                    1 => {
                        app::pressed(self.point(e.event_x, e.event_y));
                    }
                    4 | 5 => {
                        with(|a| a.wheel(if e.detail == 4 { 1.0 } else { -1.0 }));
                    }
                    _ => {}
                }
            }
            Event::ButtonRelease(e) => match e.detail {
                1 => app::released(self.point(e.event_x, e.event_y)),
                3 => self.open_menu(Point { x: e.root_x as i32, y: e.root_y as i32 }),
                _ => {}
            },
            Event::KeyPress(e) => {
                let state = u16::from(e.state);
                let paste = state & 4 != 0 && matches!(self.symbol(e.detail, state).key_char(), Some('v' | 'V'));
                if paste {
                    let (from, kind, to) = (self.atoms.CLIPBOARD, self.atoms.UTF8_STRING, self.atoms.ISLAND_PASTE);
                    let _ = self.conn.convert_selection(self.win, from, kind, to, e.time);
                    return;
                }
                let key = self.keys.borrow_mut().typed(e.detail, state);
                if let Some(key) = key {
                    app::typed(key);
                }
            }
            Event::SelectionNotify(e) if e.property == self.atoms.ISLAND_PASTE => {
                let text = self.property(self.win, e.property, self.atoms.UTF8_STRING);
                let _ = self.conn.delete_property(self.win, e.property);
                if let Some(text) = text {
                    app::typed(Typed::Text(String::from_utf8_lossy(&text.value).chars().take(4096).collect()));
                }
            }
            // Pressing elsewhere keeps what was typed.
            Event::FocusOut(e) if matches!(e.mode, NotifyMode::NORMAL | NotifyMode::WHILE_GRABBED) => {
                self.typed_in.set(None);
                app::keyboard_left();
            }
            Event::VisibilityNotify(e) if e.state != Visibility::UNOBSCURED => {
                // Not in a race with another that wants to be on top as well.
                if self.raised.get().elapsed() > Duration::from_secs(1) {
                    self.raise();
                }
            }
            Event::Expose(_) => {
                with(|a| a.island.dirty = true);
            }
            Event::MappingNotify(_) => {
                if let Ok(keys) = read_keys(&self.conn) {
                    *self.keys.borrow_mut() = keys;
                }
            }
            Event::RandrScreenChangeNotify(_) => {
                with(|a| a.move_to_screen());
            }
            Event::PropertyNotify(e) if e.window == self.root => {
                if e.atom == self.atoms._NET_WORKAREA {
                    with(|a| a.work_changed());
                } else if e.atom == u32::from(AtomEnum::RESOURCE_MANAGER) {
                    with(|a| a.move_to_screen());
                } else if e.atom == self.atoms._NET_ACTIVE_WINDOW {
                    app::step_aside();
                }
            }
            Event::ClientMessage(e) if e.type_ == self.atoms.ISLAND_OPEN => {
                with(|a| a.open_for_a_while());
            }
            _ => {}
        }
    }
}

// ---- The menu ----

struct Menu {
    win: u32,
    gc: u32,
    p: Painter,
    hot: Option<usize>,
}

const ITEMS: [&str; 2] = ["Settings", "Quit"];
const WIDE: f32 = 150.0;
const ROW: f32 = 34.0;

impl Menu {
    fn item(&self, x: i16, y: i16) -> Option<usize> {
        let (x, y) = (x as f32 / self.p.scale, y as f32 / self.p.scale - 6.0);
        ((0.0..WIDE).contains(&x) && y >= 0.0).then_some((y / ROW) as usize).filter(|i| *i < ITEMS.len())
    }

    fn draw(&self, d: &Desk) -> Result<(), Fail> {
        let all = Rect { left: 0, top: 0, right: self.p.size.0, bottom: self.p.size.1 };
        let high = ROW * ITEMS.len() as f32 + 12.0;
        self.p.begin(all)?;
        self.p.fill(r(0.0, 0.0, WIDE, high), 12.0, Color(0.11, 0.11, 0.125, 1.0));
        self.p.outline(r(0.5, 0.5, WIDE - 1.0, high - 1.0), 11.5, 1.0, white(0.12));
        for (i, name) in ITEMS.iter().enumerate() {
            let a = r(6.0, 6.0 + ROW * i as f32, WIDE - 12.0, ROW);
            if self.hot == Some(i) {
                self.p.fill(a, 8.0, white(0.1));
            }
            self.p.text(name, r(a.x + 12.0, a.y, a.w - 24.0, a.h), 13.5, Face::Regular, Align::Left, white(0.94));
        }
        self.p.end()?;
        if d.cut {
            d.conn.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::YX_SORTED, self.win, 0, 0, &solid(&self.p))?;
        }
        put(&d.conn, self.win, self.gc, d.depth, &self.p, all)
    }
}

impl Desk {
    fn open_menu(&self, at: Point) {
        self.close_menu();
        let make = || -> Result<Menu, Fail> {
            let (screen, _, scale) = screen();
            let p = Painter::new(WIDE, ROW * ITEMS.len() as f32 + 12.0, scale)?;
            let (w, h) = p.size;
            let (x, y) = (at.x.min(screen.right - w).max(screen.left), at.y.min(screen.bottom - h).max(screen.top));
            let win = self.conn.generate_id()?;
            let look = CreateWindowAux::new()
                .background_pixel(0)
                .border_pixel(0)
                .colormap(self.colors)
                .override_redirect(1)
                .event_mask(EventMask::EXPOSURE);
            let kind = WindowClass::INPUT_OUTPUT;
            let (x, y, w, h) = (x as i16, y as i16, w as u16, h as u16);
            self.conn.create_window(self.depth, win, self.root, x, y, w, h, 0, kind, self.visual, &look)?;
            let gc = self.conn.generate_id()?;
            self.conn.create_gc(gc, win, &CreateGCAux::new())?;
            self.conn.map_window(win)?;
            // A press anywhere else closes it.
            let mask = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;
            let mode = GrabMode::ASYNC;
            self.conn.grab_pointer(false, win, mask, mode, mode, x11rb::NONE, x11rb::NONE, x11rb::CURRENT_TIME)?;
            Ok(Menu { win, gc, p, hot: None })
        };
        match make() {
            Ok(menu) => {
                let _ = menu.draw(self);
                *self.menu.borrow_mut() = Some(menu);
            }
            Err(e) => crate::log(&format!("menu: {e}")),
        }
    }

    fn close_menu(&self) {
        if let Some(menu) = self.menu.borrow_mut().take() {
            let _ = self.conn.ungrab_pointer(x11rb::CURRENT_TIME);
            let _ = self.conn.destroy_window(menu.win);
        }
    }

    /// Whether the event was the menu's.
    fn menu_event(&self, event: &Event) -> bool {
        let mut picked = None;
        {
            let mut menu = self.menu.borrow_mut();
            let Some(menu) = menu.as_mut() else { return false };
            match event {
                Event::MotionNotify(e) if e.event == menu.win => {
                    let hot = menu.item(e.event_x, e.event_y);
                    if std::mem::replace(&mut menu.hot, hot) != hot {
                        let _ = menu.draw(self);
                    }
                    return true;
                }
                Event::Expose(e) if e.window == menu.win => {
                    let _ = menu.draw(self);
                    return true;
                }
                Event::ButtonPress(e) if e.event == menu.win => {
                    if menu.item(e.event_x, e.event_y).is_some() {
                        return true;
                    }
                }
                Event::ButtonRelease(e) if e.event == menu.win => {
                    picked = menu.item(e.event_x, e.event_y);
                    if picked.is_none() {
                        return true; // The button that opened it.
                    }
                }
                _ => return false,
            }
        }
        self.close_menu();
        match picked {
            Some(0) => app::open_settings(),
            Some(_) => self.quit.set(true),
            None => {}
        }
        true
    }
}
