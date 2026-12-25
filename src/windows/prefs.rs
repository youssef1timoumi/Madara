//! The settings' window on Windows.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

use crate::draw::Painter;
use crate::prefs::{self, Key, SIZE};

const CLASS: PCWSTR = w!("MadaraSettings");

fn window() -> Option<HWND> {
    unsafe { FindWindowW(CLASS, None) }.ok().filter(|h| !h.is_invalid())
}

/// Shows changes made elsewhere, if the window is open.
pub fn refresh() {
    if prefs::is_open()
        && let Some(hwnd) = window()
    {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

/// `screen` is the main screen, and `scale` its.
pub fn open(screen: RECT, scale: f32) -> windows::core::Result<()> {
    let dpi = (scale * 96.0).round() as u32;
    unsafe {
        if let Some(hwnd) = window() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
            return Ok(());
        }
        let instance = GetModuleHandleW(None)?;
        // Fails when it's there from the last time, which is fine.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _))?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        });
        let p = Painter::new(SIZE.0, SIZE.1, scale)?;
        let mut rect = RECT { left: 0, top: 0, right: p.size.0, bottom: p.size.1 };
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        AdjustWindowRectExForDpi(&mut rect, style, false, WINDOW_EX_STYLE(0), dpi)?;
        let (wide, high) = (rect.right - rect.left, rect.bottom - rect.top);
        let x = screen.left + (screen.right - screen.left - wide) / 2;
        let y = screen.top + (screen.bottom - screen.top - high) / 2;
        let (ex, title) = (WINDOW_EX_STYLE(0), &HSTRING::from(crate::NAME));
        prefs::make(p);
        let hwnd = CreateWindowExW(ex, CLASS, title, style, x, y, wide, high, None, None, Some(instance.into()), None)?;
        // A dark title bar, on Windows 11 in the window's own color.
        let dark = 1i32;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let color = 0x0015_1212u32;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, (&raw const color).cast(), 4);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let again = || unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    };
    let point = || {
        let s = prefs::with(|p| p.p.scale).unwrap_or(1.0);
        ((lp.0 as i16) as f32 / s, ((lp.0 >> 16) as i16) as f32 / s)
    };
    match msg {
        WM_PAINT => {
            prefs::draw();
            let mut paint = PAINTSTRUCT::default();
            unsafe {
                let dc = BeginPaint(hwnd, &mut paint);
                prefs::with(|p| p.p.blit(dc));
                let _ = EndPaint(hwnd, &paint);
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut t) };
            if prefs::pointer(point()) {
                again();
            }
        }
        WM_MOUSELEAVE => {
            prefs::pointer_left();
            again();
        }
        WM_LBUTTONDOWN => {
            let (drags, holds) = prefs::pressed(point());
            if drags {
                unsafe { SetCapture(hwnd) };
            }
            if holds {
                unsafe { SetTimer(Some(hwnd), 1, 400, None) };
            }
            again();
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if prefs::released() && msg == WM_LBUTTONUP {
                let _ = unsafe { ReleaseCapture() };
            }
        }
        WM_TIMER => {
            let _ = unsafe { KillTimer(Some(hwnd), 1) };
            if prefs::again() {
                again();
                unsafe { SetTimer(Some(hwnd), 1, 60, None) };
            }
        }
        WM_KEYDOWN => {
            let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            let key = match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => {
                    let _ = unsafe { DestroyWindow(hwnd) };
                    return LRESULT(0);
                }
                VK_TAB if back => Key::Before,
                VK_UP => Key::Before,
                VK_TAB | VK_DOWN => Key::Next,
                VK_LEFT => Key::Less,
                VK_SPACE | VK_RETURN | VK_RIGHT => Key::More,
                _ => return LRESULT(0),
            };
            prefs::key(key);
            again();
        }
        WM_DPICHANGED => {
            // Made anew at the other scale the next time it's opened.
            let _ = unsafe { DestroyWindow(hwnd) };
        }
        WM_DESTROY => prefs::close(),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
