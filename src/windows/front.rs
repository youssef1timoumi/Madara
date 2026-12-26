//! Brings the app of a notification to the front. Starting an app that runs already is
//! left to the app, and some, like Discord, then stay behind the others.

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, PROPERTYKEY};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, HSTRING};

use super::watch::{id_of, path_of};

/// Whether the app had a window to bring to the front.
pub fn raise(id: &str) -> bool {
    let program = program(id).map(|p| p.to_lowercase()).unwrap_or_default();
    let mut look = Look { id, program, found: None };
    unsafe {
        // From the top one down.
        let _ = EnumWindows(Some(each), LPARAM(&raw mut look as isize));
        let Some(window) = look.found else { return false };
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window).as_bool()
    }
}

struct Look<'a> {
    id: &'a str,
    program: String,
    found: Option<HWND>,
}

unsafe extern "system" fn each(window: HWND, look: LPARAM) -> BOOL {
    unsafe {
        let look = &mut *(look.0 as *mut Look);
        let tool = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if tool || owned || !IsWindowVisible(window).as_bool() || GetWindowTextLengthW(window) == 0 {
            return true.into();
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true.into() };
        let (app, path) = (id_of(process), path_of(process).to_lowercase());
        let _ = CloseHandle(process);
        let same = app.map_or_else(|| belongs(&path, &look.program), |app| app.eq_ignore_ascii_case(look.id));
        if same {
            look.found = Some(window);
        }
        (!same).into()
    }
}

/// Whether a process is of an app that's started by `program`. Some are started by another
/// program that's in the folder above, which also keeps them up to date.
fn belongs(path: &str, program: &str) -> bool {
    let Some((folder, file)) = program.rsplit_once('\\') else { return false };
    let Some(below) = path.strip_prefix(folder).filter(|p| p.starts_with('\\')) else { return false };
    file == "update.exe" || below.rsplit('\\').next() == Some(file)
}

/// The program an installed app's shortcut starts.
fn program(id: &str) -> Option<String> {
    const TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };
    unsafe {
        let place = HSTRING::from(format!(r"shell:AppsFolder\{id}"));
        let item: IShellItem2 = SHCreateItemFromParsingName(&place, None::<&IBindCtx>).ok()?;
        let text = item.GetString(&TARGET).ok()?;
        let program = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        program
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processes_belong_to_their_app() {
        let discord = r"c:\u\discord\update.exe";
        assert!(belongs(r"c:\u\discord\app-1.0\discord.exe", discord));
        assert!(belongs(r"c:\u\discord\app-1.0\discord.exe", r"c:\u\discord\discord.exe"));
        assert!(!belongs(r"c:\u\discordptb\app-1.0\discord.exe", discord));
        assert!(belongs(r"c:\p\brave.exe", r"c:\p\brave.exe"));
        assert!(!belongs(r"c:\windows\notepad.exe", r"c:\windows\explorer.exe"));
        assert!(!belongs("", ""));
    }

    /// Brings an app (`RAISE`, its id) to the front, and what was there back after.
    #[test]
    #[ignore = "changes the window in front"]
    fn raises_live() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            // A key that means nothing: the last input is this process' then, like a press on the island.
            let press = || {
                keybd_event(0xE8, 0, Default::default(), 0);
                keybd_event(0xE8, 0, KEYEVENTF_KEYUP, 0);
            };
            let id = std::env::var("RAISE").unwrap();
            let before = GetForegroundWindow();
            println!("starts {:?}", program(&id));
            press();
            let raised = raise(&id);
            std::thread::sleep(std::time::Duration::from_millis(500));
            let mut title = [0; 200];
            let n = GetWindowTextW(GetForegroundWindow(), &mut title) as usize;
            println!("raised {raised}, another window in front: {}", GetForegroundWindow() != before);
            println!("in front: {}", String::from_utf16_lossy(&title[..n]));
            press();
            let _ = SetForegroundWindow(before);
        }
    }
}
