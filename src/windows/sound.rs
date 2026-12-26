//! Apps and the outputs they play on. Windows has no documented way to send an app to
//! another output, so this takes the one its own volume mixer takes.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{MaybeUninit, transmute};
use std::sync::Arc;

use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, STGM_READ,
};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows::core::{GUID, HRESULT, HSTRING, IInspectable, Interface, Result};

use super::watch::{id_of, name, path_of, text};
use crate::sound::{Heard, Pictures};

/// The part of a browser that some apps are made of.
const WEB: &str = "msedgewebview2.exe";

struct Session {
    app: String,
    pid: u32,
    volume: ISimpleAudioVolume,
}

pub struct Mixer {
    devices: Option<IMMDeviceEnumerator>,
    policy: Option<Policy>,
    sessions: Vec<Session>,
    /// The apps' program files.
    files: HashMap<String, String>,
}

impl Mixer {
    pub fn new() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let devices = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER);
            Self {
                devices: devices.inspect_err(|e| crate::log(&format!("outputs: {e}"))).ok(),
                policy: Policy::new().inspect_err(|e| crate::log(&format!("moving apps: {e}"))).ok(),
                sessions: Vec::new(),
                files: HashMap::new(),
            }
        }
    }

    /// The outputs, each with its id, its name and whether it's the main one, and the apps:
    /// all that have played, and of the `known` ones also those that only run.
    pub fn look(&mut self, known: &[(String, String)], pictures: &mut Pictures) -> (Vec<(String, String, bool)>, Vec<Heard>) {
        self.sessions.clear();
        self.files.clear();
        let mut apps: Vec<(Heard, u32)> = Vec::new();
        let outputs = self.outputs(&mut apps).unwrap_or_default();
        let running = if known.is_empty() { Vec::new() } else { processes() };
        for (file, key) in known.iter().filter(|k| !k.0.is_empty()) {
            if apps.iter().any(|a| a.0.key == *key) {
                continue;
            }
            let mut same = running.iter().filter(|p| p.2.eq_ignore_ascii_case(file));
            if let Some((pid, who)) = same.find_map(|p| Some((p.0, Who::of(p.0)?)).filter(|(_, w)| w.key == *key)) {
                self.files.insert(who.key.clone(), who.file.clone());
                apps.push((Heard { key: who.key, level: 1.0, ..Default::default() }, pid));
            }
        }
        for (app, pid) in &mut apps {
            app.name = name(host(*pid));
            app.sent = self.policy.as_ref().and_then(|p| p.get(self.pid(&app.key).unwrap_or(*pid)));
            pictures.entry(app.key.clone()).or_insert_with(|| super::art::of_app(&Who::of(host(*pid))?.place).map(Arc::new));
        }
        (outputs, apps.into_iter().map(|a| a.0).collect())
    }

    fn outputs(&mut self, apps: &mut Vec<(Heard, u32)>) -> Result<Vec<(String, String, bool)>> {
        let devices = self.devices.clone().ok_or_else(windows::core::Error::empty)?;
        let mut outputs = Vec::new();
        unsafe {
            let main = devices.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| id(&d)).unwrap_or_default();
            let all = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..all.GetCount()? {
                let device = all.Item(i)?;
                let id = id(&device)?;
                let _ = self.sessions_on(&device, &id, apps);
                outputs.push((id.clone(), named(&device), id == main));
            }
        }
        Ok(outputs)
    }

    unsafe fn sessions_on(&mut self, device: &IMMDevice, id: &str, apps: &mut Vec<(Heard, u32)>) -> Result<()> {
        unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let all = manager.GetSessionEnumerator()?;
            for i in 0..all.GetCount()? {
                let Ok(session) = all.GetSession(i) else { continue };
                let (Ok(state), Ok(control)) = (session.GetState(), session.cast::<IAudioSessionControl2>()) else { continue };
                // Windows' own sounds always play on the main output.
                if state == AudioSessionStateExpired || control.IsSystemSoundsSession() == S_OK {
                    continue;
                }
                let pid = control.GetProcessId().unwrap_or(0);
                if pid == 0 || pid == std::process::id() {
                    continue;
                }
                let Some(who) = Who::of(host(pid)) else { continue };
                let volume: ISimpleAudioVolume = session.cast()?;
                let level = volume.GetMasterVolume().unwrap_or(1.0);
                self.sessions.push(Session { app: who.key.clone(), pid, volume });
                let i = apps.iter().position(|a| a.0.key == who.key).unwrap_or_else(|| {
                    self.files.insert(who.key.clone(), who.file.clone());
                    apps.push((Heard { key: who.key, level, ..Default::default() }, pid));
                    apps.len() - 1
                });
                if state == AudioSessionStateActive {
                    let app = &mut apps[i].0;
                    if !app.on.iter().any(|o| o == id) {
                        app.on.push(id.to_string());
                    }
                    app.level = level;
                }
            }
            Ok(())
        }
    }

    fn pid(&self, app: &str) -> Option<u32> {
        self.sessions.iter().find(|s| s.app == app).map(|s| s.pid)
    }

    pub fn file(&self, app: &str) -> Option<String> {
        self.files.get(app).cloned()
    }

    /// Sends an app to an output, or back to the main one: whether Windows does it.
    pub fn send(&mut self, app: &str, to: Option<&str>) -> bool {
        if self.sessions.is_empty() && self.files.is_empty() {
            self.look(&[], &mut Pictures::new());
        }
        let mut pids: Vec<u32> = self.sessions.iter().filter(|s| s.app == app).map(|s| s.pid).collect();
        pids.dedup();
        if pids.is_empty() {
            // It hasn't played yet, but it runs.
            let file = app.rsplit('\\').next().unwrap_or(app);
            let file = self.files.get(app).map_or(file, |f| f);
            let all = processes();
            let mut same = all.iter().filter(|p| p.2.eq_ignore_ascii_case(file)).map(|p| p.0);
            pids.extend(same.find(|p| Who::of(*p).is_some_and(|w| w.key == app)));
        }
        let done = self.policy.as_ref().is_some_and(|p| !pids.is_empty() && pids.iter().all(|pid| p.set(*pid, to)));
        if !done {
            crate::log("an app couldn't be moved to another output");
            // Windows' own page can.
            crate::sys::open("ms-settings:apps-volume".into());
        }
        done
    }

    pub fn set_level(&mut self, app: &str, level: f32) {
        for s in self.sessions.iter().filter(|s| s.app == app) {
            unsafe {
                let _ = s.volume.SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null());
                if level > 0.0 {
                    let _ = s.volume.SetMute(false, std::ptr::null());
                }
            }
        }
    }
}

/// An app: what tells it from others, its program's file, and where the shell has it.
struct Who {
    key: String,
    file: String,
    place: String,
}

impl Who {
    fn of(pid: u32) -> Option<Self> {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let (id, path) = (id_of(process), path_of(process));
            let _ = CloseHandle(process);
            let file = path.rsplit('\\').next().unwrap_or_default().to_string();
            match id {
                Some(id) => Some(Self { place: format!(r"shell:AppsFolder\{id}"), key: id, file }),
                None if path.is_empty() => None,
                None => Some(Self { key: path.to_lowercase(), file, place: path }),
            }
        }
    }
}

/// The app that shows web pages in a borrowed browser, for a process of that browser.
fn host(pid: u32) -> u32 {
    let web = |pid| Who::of(pid).is_some_and(|w| w.file.eq_ignore_ascii_case(WEB));
    if !web(pid) {
        return pid;
    }
    let all = processes();
    let mut at = pid;
    for _ in 0..8 {
        match all.iter().find(|p| p.0 == at) {
            Some(p) if p.2.eq_ignore_ascii_case(WEB) => at = p.1,
            Some(_) => return at,
            None => break,
        }
    }
    pid
}

/// What runs: process, parent and program file.
fn processes() -> Vec<(u32, u32, String)> {
    let mut all = Vec::new();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut one);
        while more.is_ok() {
            all.push((one.th32ProcessID, one.th32ParentProcessID, text(&one.szExeFile)));
            more = Process32NextW(list, &mut one);
        }
        let _ = CloseHandle(list);
    }
    all
}

fn id(device: &IMMDevice) -> Result<String> {
    unsafe {
        let id = device.GetId()?;
        let text = id.to_string().unwrap_or_default();
        windows::Win32::System::Com::CoTaskMemFree(Some(id.0.cast()));
        Ok(text)
    }
}

/// An output's own name. That's what it's plugged into for a sound card, which many have,
/// and what the device calls itself for others.
fn named(device: &IMMDevice) -> String {
    const PLUG: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 2 };
    const CARD: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822), pid: 2 };
    let read = |key: &PROPERTYKEY| unsafe {
        device.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(key)).map(|v| v.to_string()).unwrap_or_default()
    };
    short(&read(&PLUG), &read(&CARD))
}

fn short(plug: &str, card: &str) -> String {
    const BUILT_IN: [&str; 7] = ["Realtek", "High Definition Audio", "Intel", "NVIDIA", "AMD", "Conexant", "USB Audio"];
    let plain = |s: &str| {
        let s = s.replace("(R)", "").replace("(TM)", "");
        // "2- AirPods" once it was plugged in elsewhere.
        let s = s.trim().trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches("- ");
        s.trim_end_matches(" Audio Device").trim_end_matches(" Stereo").trim().to_string()
    };
    let generic = card.is_empty() || BUILT_IN.iter().any(|b| card.contains(b));
    let name = if generic { plug.trim().to_string() } else { plain(card) };
    if name.is_empty() { "Output".into() } else { name }
}

/// What Windows' volume mixer keeps the apps' outputs with. Its interface isn't in the
/// headers: before Windows 11 it only had another id.
struct Policy(IInspectable);

impl Policy {
    const NOW: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
    const BEFORE: GUID = GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258);
    /// Its place among the interface's functions.
    const SET: usize = 25;
    const GET: usize = 26;
    const HEAD: &str = r"\\?\SWD#MMDEVAPI#";
    const TAIL: &str = "#{e6327cad-dcec-4949-ae8a-991e976a79d2}";

    fn new() -> Result<Self> {
        unsafe {
            let factory: IInspectable = RoGetActivationFactory(&HSTRING::from("Windows.Media.Internal.AudioPolicyConfig"))?;
            for iid in [Self::NOW, Self::BEFORE] {
                let mut found = std::ptr::null_mut();
                if factory.query(&iid, &mut found).is_ok() && !found.is_null() {
                    return Ok(Self(IInspectable::from_raw(found)));
                }
            }
        }
        Err(windows::core::Error::new(windows::Win32::Foundation::E_NOINTERFACE, "Windows changed it"))
    }

    unsafe fn function(&self, i: usize) -> *const c_void {
        unsafe { *(*self.0.as_raw().cast::<*const *const c_void>()).add(i) }
    }

    fn set(&self, pid: u32, to: Option<&str>) -> bool {
        type Set = unsafe extern "system" fn(*mut c_void, u32, EDataFlow, ERole, *mut c_void) -> HRESULT;
        let id = to.map(|id| HSTRING::from(format!("{}{id}{}", Self::HEAD, Self::TAIL)));
        let id: *mut c_void = id.as_ref().map_or(std::ptr::null_mut(), |id| unsafe { std::mem::transmute_copy(id) });
        let one = |role| unsafe { transmute::<*const c_void, Set>(self.function(Self::SET))(self.0.as_raw(), pid, eRender, role, id) };
        // Calls have a place of their own, which older versions can't keep.
        let _ = one(eCommunications);
        one(eMultimedia).is_ok() && one(eConsole).is_ok()
    }

    /// The output an app was sent to.
    fn get(&self, pid: u32) -> Option<String> {
        type Get = unsafe extern "system" fn(*mut c_void, u32, EDataFlow, ERole, *mut MaybeUninit<HSTRING>) -> HRESULT;
        let mut id = MaybeUninit::<HSTRING>::zeroed();
        let id = unsafe {
            let get: Get = transmute(self.function(Self::GET));
            get(self.0.as_raw(), pid, eRender, eMultimedia, &mut id).ok().ok()?;
            id.assume_init().to_string()
        };
        id.strip_prefix(Self::HEAD)?.strip_suffix(Self::TAIL).map(String::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_have_short_names() {
        assert_eq!(short("Speakers", "Realtek(R) Audio"), "Speakers");
        assert_eq!(short("Speakers", "EPSON Projector UD Audio Device"), "EPSON Projector UD");
        assert_eq!(short("Headphones", "2- AirPods Pro Stereo"), "AirPods Pro");
        assert_eq!(short("LG ULTRAWIDE", "NVIDIA High Definition Audio"), "LG ULTRAWIDE");
        assert_eq!(short("", ""), "Output");
    }

    /// Prints what plays where.
    #[test]
    #[ignore = "reads this PC"]
    fn what_plays() {
        let mut mixer = Mixer::new();
        let start = std::time::Instant::now();
        let mut pictures = Pictures::new();
        let (outputs, apps) = mixer.look(&[], &mut pictures);
        println!("first look: {:?}", start.elapsed());
        let start = std::time::Instant::now();
        mixer.look(&[], &mut pictures);
        println!("again: {:?}", start.elapsed());
        outputs.iter().for_each(|o| println!("{o:?}"));
        for a in apps {
            println!("{} | {} | on {:?} | sent {:?} | {:.2} | icon {}", a.name, a.key, a.on, a.sent, a.level, pictures[&a.key].is_some());
        }
    }

    /// Moves a program that plays (`MOVE`, its file) to each output and back.
    #[test]
    #[ignore = "moves a program's sound"]
    fn moves_live() {
        let file = std::env::var("MOVE").unwrap();
        let mut mixer = Mixer::new();
        let find = |mixer: &mut Mixer| {
            let (outputs, apps) = mixer.look(&[], &mut Pictures::new());
            (outputs, apps.into_iter().find(|a| mixer.files.get(&a.key).is_some_and(|f| f.eq_ignore_ascii_case(&file))).expect("it doesn't play"))
        };
        let (outputs, app) = find(&mut mixer);
        let before = app.sent.clone();
        println!("{} on {:?}, sent {before:?}", app.name, app.on);
        let mut all: Vec<Option<String>> = outputs.iter().filter(|o| !o.2).map(|o| Some(o.0.clone())).collect();
        all.push(before);
        for to in all {
            let start = std::time::Instant::now();
            let ok = mixer.send(&app.key, to.as_deref());
            let want = to.clone().unwrap_or_else(|| outputs.iter().find(|o| o.2).unwrap().0.clone());
            let mut now = Vec::new();
            while start.elapsed().as_secs() < 8 && now != [want.clone()] {
                std::thread::sleep(std::time::Duration::from_millis(100));
                now = find(&mut mixer).1.on;
            }
            println!("to {to:?}: {ok}, follows {} after {:?}, on {now:?}", now == [want.clone()], start.elapsed());
        }
    }
}
