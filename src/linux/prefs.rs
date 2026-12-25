//! The settings' window on X11: an ordinary one.

use std::cell::Cell;
use std::error::Error;

use x11rb::connection::Connection;
use x11rb::properties::WmSizeHints;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::*;
use x11rb::wrapper::ConnectionExt as _;
use xkeysym::Keysym;

use super::Rect;
use super::window::{Desk, T_HELD, Window, class, desk, put};
use crate::draw::Painter;
use crate::prefs::{self, Key, SIZE};

#[derive(Clone, Copy)]
struct Shown {
    win: u32,
    gc: u32,
    depth: u8,
}

thread_local! {
    static SHOWN: Cell<Option<Shown>> = const { Cell::new(None) };
    static OLD: Cell<bool> = const { Cell::new(false) };
}

/// Shows changes made elsewhere, if the window is open.
pub fn refresh() {
    OLD.set(true);
}

/// `screen` is the main screen, and `scale` its.
pub fn open(screen: Rect, scale: f32) -> Result<(), Box<dyn Error>> {
    let d = desk().ok_or("no screen")?;
    if let Some(shown) = SHOWN.get() {
        // The desktop brings it to the front.
        let message = ClientMessageEvent::new(32, shown.win, d.atoms._NET_ACTIVE_WINDOW, [2, x11rb::CURRENT_TIME, 0, 0, 0]);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        d.conn.send_event(false, d.root, to, message)?;
        return Ok(());
    }
    let p = Painter::new(SIZE.0, SIZE.1, scale)?;
    let (w, h) = p.size;
    let (x, y) = ((screen.left + screen.right - w) / 2, (screen.top + screen.bottom - h) / 2);
    let win = d.conn.generate_id()?;
    let events = EventMask::EXPOSURE
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION
        | EventMask::LEAVE_WINDOW
        | EventMask::KEY_PRESS;
    let look = CreateWindowAux::new().background_pixel(0x0012_1215).event_mask(events);
    let (same, kind) = (x11rb::COPY_FROM_PARENT, WindowClass::INPUT_OUTPUT);
    d.conn.create_window(same as u8, win, d.root, x as i16, y as i16, w as u16, h as u16, 0, kind, same, &look)?;
    let title = crate::NAME.as_bytes();
    d.conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_NAME, AtomEnum::STRING, title)?;
    d.conn.change_property8(PropMode::REPLACE, win, d.atoms._NET_WM_NAME, d.atoms.UTF8_STRING, title)?;
    d.conn.change_property32(PropMode::REPLACE, win, d.atoms.WM_PROTOCOLS, AtomEnum::ATOM, &[d.atoms.WM_DELETE_WINDOW])?;
    class(&d.conn, win)?;
    let size = Some((w, h));
    WmSizeHints { min_size: size, max_size: size, ..Default::default() }.set_normal_hints(&d.conn, win)?;
    let gc = d.conn.generate_id()?;
    d.conn.create_gc(gc, win, &CreateGCAux::new())?;
    let depth = d.conn.get_geometry(win)?.reply()?.depth;
    d.conn.map_window(win)?;
    prefs::make(p);
    SHOWN.set(Some(Shown { win, gc, depth }));
    refresh();
    Ok(())
}

fn close(d: &Desk) {
    if let Some(shown) = SHOWN.take() {
        let _ = d.conn.destroy_window(shown.win);
    }
    prefs::close();
}

/// Draws it again if something changed.
pub fn draw() {
    if !OLD.take() || !prefs::is_open() {
        return;
    }
    let (Some(d), Some(shown)) = (desk(), SHOWN.get()) else { return };
    prefs::draw();
    prefs::with(|p| {
        let all = Rect { left: 0, top: 0, right: p.p.size.0, bottom: p.p.size.1 };
        let _ = put(&d.conn, shown.win, shown.gc, shown.depth, &p.p, all);
    });
}

/// A button is still held down.
pub fn held() {
    if prefs::again() {
        refresh();
        Window.timer(T_HELD, Some(60));
    }
}

/// Whether the event was this window's.
pub fn event(d: &Desk, event: &Event) -> bool {
    let Some(shown) = SHOWN.get() else { return false };
    let point = |x: i16, y: i16| {
        let s = prefs::with(|p| p.p.scale).unwrap_or(1.0);
        (x as f32 / s, y as f32 / s)
    };
    match event {
        Event::Expose(e) if e.window == shown.win => refresh(),
        Event::MotionNotify(e) if e.event == shown.win => {
            if prefs::pointer(point(e.event_x, e.event_y)) {
                refresh();
            }
        }
        Event::LeaveNotify(e) if e.event == shown.win => {
            if e.mode == NotifyMode::NORMAL {
                prefs::pointer_left();
                refresh();
            }
        }
        Event::ButtonPress(e) if e.event == shown.win => {
            if e.detail == 1 {
                let (_, holds) = prefs::pressed(point(e.event_x, e.event_y));
                if holds {
                    Window.timer(T_HELD, Some(400));
                }
                refresh();
            }
        }
        Event::ButtonRelease(e) if e.event == shown.win => {
            if e.detail == 1 {
                prefs::released();
            }
        }
        Event::KeyPress(e) if e.event == shown.win => {
            let state = u16::from(e.state);
            let key = match d.symbol(e.detail, state) {
                Keysym::Escape => {
                    close(d);
                    return true;
                }
                Keysym::ISO_Left_Tab | Keysym::Up => Key::Before,
                Keysym::Tab if state & 1 != 0 => Key::Before,
                Keysym::Tab | Keysym::Down => Key::Next,
                Keysym::Left => Key::Less,
                Keysym::space | Keysym::Return | Keysym::KP_Enter | Keysym::Right => Key::More,
                _ => return true,
            };
            prefs::key(key);
            refresh();
        }
        Event::ClientMessage(e) if e.window == shown.win => {
            if e.data.as_data32()[0] == d.atoms.WM_DELETE_WINDOW {
                close(d);
            }
        }
        _ => return false,
    }
    true
}
