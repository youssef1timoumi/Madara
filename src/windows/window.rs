//! The island's window on Windows: layered, always on top, and never in the way of the
//! keyboard.

use std::cell::Cell;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use crate::app::{self, T_FULL, Typed, Wake, with};
use crate::draw::Painter;
use crate::island::Power;

const WM_TRACK: u32 = WM_APP + 1;
const WM_TOASTS: u32 = WM_APP + 2;
const WM_VOLUME: u32 = WM_APP + 3;
const WM_DEVICE: u32 = WM_APP + 4;
const WM_TRAY: u32 = WM_APP + 5;
const WM_BAR: u32 = WM_APP + 6;
const WM_LYRICS: u32 = WM_APP + 7;
const WM_EYES: u32 = WM_APP + 20;
const WM_SOUNDS: u32 = WM_APP + 21;
const WM_CONTROLS: u32 = WM_APP + 22;
const WM_LINK: u32 = WM_APP + 23;

thread_local! {
    /// The window that had the keyboard before a reason was typed.
    static TYPED_IN: Cell<HWND> = Cell::default();
    /// The first half of a letter that comes in two.
    static HALF: Cell<Option<u16>> = const { Cell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

#[derive(Clone, Copy)]
pub struct Window(HWND);
// Posting a message is fine from any thread, and the rest is only used on the window's.
unsafe impl Send for Window {}
unsafe impl Sync for Window {}

impl Window {
    pub fn send(&self, news: Wake) {
        let (msg, w) = match news {
            Wake::Track => (WM_TRACK, 0),
            Wake::Toasts => (WM_TOASTS, 0),
            Wake::Lyrics => (WM_LYRICS, 0),
            Wake::Volume { ours } => (WM_VOLUME, ours as usize),
            Wake::Device => (WM_DEVICE, 0),
            Wake::Eyes => (WM_EYES, 0),
            Wake::Sounds => (WM_SOUNDS, 0),
            Wake::Controls => (WM_CONTROLS, 0),
            Wake::Link => (WM_LINK, 0),
        };
        unsafe {
            let _ = PostMessageW(Some(self.0), msg, WPARAM(w), LPARAM(0));
        }
    }

    /// Wakes the app after so many milliseconds, or not any more.
    pub fn timer(&self, id: usize, ms: Option<u32>) {
        unsafe {
            match ms {
                Some(ms) => {
                    SetTimer(Some(self.0), id, ms, None);
                }
                None => {
                    let _ = KillTimer(Some(self.0), id);
                }
            }
        }
    }

    pub fn present(&self, p: &Painter, at: POINT, area: RECT) {
        p.show(self.0, at, area);
    }

    /// The part of the window that takes the pointer: here that's what isn't see-through.
    pub fn reach(&self, _: RECT) {}

    pub fn handle(&self) -> HWND {
        self.0
    }

    #[cfg(test)]
    pub fn none() -> Self {
        Self(HWND::default())
    }

    pub fn show(&self, on: bool) {
        unsafe {
            let _ = ShowWindow(self.0, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        if on {
            self.raise();
        }
    }

    fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(self.0, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// Goes back in front of ordinary windows. Windows can leave it behind them, even while
    /// it still counts as always on top. Others that are always on top are left alone.
    pub fn stay_on_top(&self) {
        let ordinary = |w: HWND| unsafe { GetWindowLongW(w, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 == 0;
        // The order can change on the way up, so there's an end to it.
        let mut above = std::iter::successors(Some(self.0), |w| unsafe { GetWindow(*w, GW_HWNDPREV) }.ok()).take(500);
        if above.any(ordinary) {
            self.raise();
        }
    }
}

/// Nothing else is run by the app on Windows.
pub fn helper() -> Option<i32> {
    None
}

pub fn cursor() -> Option<POINT> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok().map(|_| p)
}

/// How many milliseconds ago the mouse or a key was used. Only when, not what.
pub fn idle() -> Option<u32> {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut last).as_bool().then(|| GetTickCount().wrapping_sub(last.dwTime)) }
}

pub fn animations() -> bool {
    let mut on = BOOL(1);
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), flags) };
    on.as_bool()
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    unsafe {
        let _one = CreateMutexW(None, true, w!("Madara"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let instance = GetModuleHandleW(None)?;
        let class = w!("Madara");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hIcon: LoadIconW(Some(instance.into()), PCWSTR(1 as _))?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        });
        let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let title = &HSTRING::from(crate::NAME);
        let hwnd = CreateWindowExW(style, class, title, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance.into()), None)?;

        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        if let Err(e) = app::start(Window(hwnd)) {
            return Err(e.into());
        }
        tray(hwnd, NIM_ADD);
        // An app bar without a place of its own: it's told when an app goes full screen.
        let mut bar = app_bar(hwnd);
        SHAppBarMessage(ABM_NEW, &mut bar);
        super::share::take_drops(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let mut msg = MSG::default();
        'run: loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    break 'run;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if with(|a| a.draw()).unwrap_or(false) {
                // Moving: once for each picture the screen shows.
                if DwmFlush().is_err() {
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
            } else {
                let _ = WaitMessage();
            }
        }
        SHAppBarMessage(ABM_REMOVE, &mut bar);
        tray(hwnd, NIM_DELETE);
        app::stop();
    }
    Ok(())
}

/// Windows' own that can be in front of everything, and fill the screen: the desktop, the
/// taskbar, Start and search, and the list of windows.
const SHELL: [&str; 7] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "ForegroundStaging",
];

/// Whether an app fills the screen: the system `told` so, or the window in front covers
/// exactly the screen. A maximized one leaves out the taskbar, or reaches a little past the
/// edges. The system says it of the desktop as well, where there's nothing to hide from.
pub fn filled(screen: &RECT, told: bool) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if front.is_invalid() {
            return false;
        }
        let mut name = [0; 64];
        let n = GetClassNameW(front, &mut name) as usize;
        if SHELL.contains(&String::from_utf16_lossy(&name[..n]).as_str()) {
            return false;
        }
        let mut rect = RECT::default();
        told || GetWindowRect(front, &mut rect).is_ok() && rect == *screen
    }
}

fn app_bar(hwnd: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, uCallbackMessage: WM_BAR, ..Default::default() }
}

/// The main screen, the part of it the taskbar leaves, and its scale.
pub fn screen() -> (RECT, RECT, f32) {
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (info.rcMonitor, info.rcWork, x as f32 / 96.0)
    }
}

pub fn power() -> Power {
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
        return Power::default();
    }
    Power {
        battery: s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100,
        percent: s.BatteryLifePercent.min(100),
        plugged: s.ACLineStatus == 1,
        saver: s.SystemStatusFlag == 1,
    }
}

fn point(lp: LPARAM) -> (f32, f32) {
    let s = with(|a| a.island.p.scale).unwrap_or(1.0);
    ((lp.0 as i16) as f32 / s, ((lp.0 >> 16) as i16) as f32 / s)
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_DESTROY => {
            super::share::no_drops(hwnd);
            unsafe { PostQuitMessage(0) }
        }
        // The app may not start with Windows the next time.
        WM_ENDSESSION if wp.0 != 0 => super::banners::end(),
        WM_TRAY => match lp.0 as u32 {
            WM_RBUTTONUP | WM_CONTEXTMENU => menu(hwnd),
            WM_LBUTTONUP => {
                with(|a| a.open_for_a_while());
            }
            _ => {}
        },
        WM_RBUTTONUP => menu(hwnd),
        WM_BAR if wp.0 as u32 == ABN_FULLSCREENAPP => {
            with(|a| a.told = lp.0 != 0);
            app::step_aside();
        }
        WM_TIMER if wp.0 == T_FULL => {
            app::step_aside();
            if let Some(Some(win)) = with(|a| (!a.hidden).then_some(a.win)) {
                win.stay_on_top();
            }
            with(|a| {
                a.remind();
                a.look_around();
                a.look_at_phone();
            });
        }
        WM_TIMER => {
            with(|a| a.on_timer(wp.0));
        }
        WM_LBUTTONDOWN => {
            if app::pressed(point(lp)) {
                unsafe { SetCapture(hwnd) };
            }
        }
        WM_LBUTTONUP => {
            app::released(point(lp));
            let _ = unsafe { ReleaseCapture() };
        }
        WM_KEYDOWN => {
            if let Some(key) = match VIRTUAL_KEY(wp.0 as u16) {
                VK_LEFT => Some(Typed::Left),
                VK_RIGHT => Some(Typed::Right),
                VK_HOME => Some(Typed::Home),
                VK_END => Some(Typed::End),
                VK_DELETE => Some(Typed::Delete),
                _ => None,
            } {
                app::typed(key);
            }
        }
        WM_CHAR => match wp.0 as u16 {
            13 => app::typed(Typed::Enter),
            27 => app::typed(Typed::Escape),
            8 => app::typed(Typed::Back),
            22 => {
                if let Some(text) = clipboard(hwnd) {
                    app::typed(Typed::Text(text));
                }
            }
            half @ 0xD800..0xDC00 => HALF.set(Some(half)),
            unit => {
                let units: Vec<u16> = HALF.take().into_iter().chain([unit]).collect();
                if let Ok(text) = String::from_utf16(&units) {
                    app::typed(Typed::Text(text));
                }
            }
        },
        // Pressing elsewhere keeps what was typed.
        WM_ACTIVATE if wp.0 & 0xFFFF == 0 => app::keyboard_left(),
        WM_TRACK => {
            with(|a| a.wake(Wake::Track));
        }
        WM_TOASTS => {
            with(|a| a.wake(Wake::Toasts));
        }
        WM_LYRICS => {
            with(|a| a.wake(Wake::Lyrics));
        }
        WM_VOLUME => {
            with(|a| a.wake(Wake::Volume { ours: wp.0 != 0 }));
        }
        WM_DEVICE => {
            with(|a| a.wake(Wake::Device));
        }
        WM_EYES => {
            with(|a| a.wake(Wake::Eyes));
        }
        WM_SOUNDS => {
            with(|a| a.wake(Wake::Sounds));
        }
        WM_CONTROLS => {
            with(|a| a.wake(Wake::Controls));
        }
        WM_LINK => {
            with(|a| a.wake(Wake::Link));
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut t) };
            let at = point(lp);
            with(|a| a.pointer(at));
        }
        WM_MOUSELEAVE => {
            with(|a| a.pointer_left());
        }
        WM_CAPTURECHANGED => {
            with(|a| a.pointer_lost());
        }
        WM_MOUSEWHEEL => {
            with(|a| a.wheel(((wp.0 >> 16) as i16) as f32 / 120.0));
        }
        WM_POWERBROADCAST => {
            with(|a| {
                a.power_changed();
                // Back from sleep, minutes have passed.
                a.arm_clock();
                a.tell_time();
            });
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
        WM_TIMECHANGE => {
            with(|a| {
                a.arm_clock();
                a.tell_time();
            });
        }
        WM_SETTINGCHANGE => {
            with(|a| {
                a.read_animations();
                a.tell_time();
                a.work_changed();
            });
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            with(|a| a.move_to_screen());
        }
        m if m == TASKBAR_CREATED.get() && m != 0 => tray(hwnd, NIM_ADD),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

/// The island never takes the keyboard, except to type in it.
pub fn take_keyboard() {
    let Some(hwnd) = with(|a| a.win.0) else { return };
    unsafe {
        let front = GetForegroundWindow();
        if front != hwnd {
            TYPED_IN.set(front);
        }
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
    }
}

pub fn give_keyboard_back() {
    let to = TYPED_IN.take();
    if !to.is_invalid() {
        unsafe {
            let _ = SetForegroundWindow(to);
        }
    }
}

fn clipboard(hwnd: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(hwnd)).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let memory = HGLOBAL(h.0);
            let at = GlobalLock(memory) as *const u16;
            if at.is_null() {
                return None;
            }
            // Never past the memory, whether or not the text ends in it.
            let most = (GlobalSize(memory) / 2).min(4096);
            let text = std::slice::from_raw_parts(at, most);
            let end = text.iter().position(|c| *c == 0).unwrap_or(most);
            let text = String::from_utf16_lossy(&text[..end]);
            let _ = GlobalUnlock(memory);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}

/// Starts an app from its id.
pub fn open_app(id: String) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        if !super::front::raise(&id) {
            open(format!(r"shell:AppsFolder\{id}"));
        }
    });
}

/// Opens a link.
pub fn open(what: String) {
    // Starting an app can take a while: not on the window's thread.
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL);
    });
}

fn tray(hwnd: HWND, what: NOTIFY_ICON_MESSAGE) {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            ..Default::default()
        };
        if let Ok(module) = GetModuleHandleW(None) {
            data.hIcon = LoadIconW(Some(module.into()), PCWSTR(1 as _)).unwrap_or_default();
        }
        for (to, from) in data.szTip.iter_mut().zip(crate::NAME.encode_utf16()) {
            *to = from;
        }
        let _ = Shell_NotifyIconW(what, &data);
    }
}

fn menu(hwnd: HWND) {
    let picked = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, 1, w!("Settings"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, 2, w!("Quit"));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // Without this the menu stays open when the user clicks elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        picked.0
    };
    match picked {
        1 => app::open_settings(),
        2 => {
            let _ = unsafe { DestroyWindow(hwnd) };
        }
        _ => {}
    }
}

