//! Who listens and who watches. A microphone is in use while an app records from it, which
//! the sound system knows, and cameras have a monitor of their own. (The times in Windows'
//! privacy settings aren't kept by every version of it.) Both tell by themselves, so nothing
//! runs until something changes.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::*;
use windows::core::{BOOL, GUID, HRESULT, HSTRING, Interface, PCSTR, PCWSTR, PWSTR, Ref, Result, implement, s, w};

use crate::watch::{CHANGED, set};

enum Do {
    Look,
    Mute(bool),
}

static TO: OnceLock<Sender<Do>> = OnceLock::new();
/// The processes that watch, by camera.
static CAMS: Mutex<Option<HashMap<String, Vec<u32>>>> = Mutex::new(None);

pub fn start(changed: impl Fn() + Send + Sync + 'static) {
    let _ = CHANGED.set(Box::new(changed));
    let (tx, rx) = channel();
    let _ = TO.set(tx.clone());
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let _cams = cameras(tx.clone()).inspect_err(|e| crate::log(&format!("cameras: {e}")));
        let devices: Result<IMMDeviceEnumerator> = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) };
        let devices = devices.inspect_err(|e| crate::log(&format!("microphones: {e}"))).ok();
        let ear = Ear(tx);
        let client: IMMNotificationClient = ear.clone().into();
        if let Some(devices) = &devices {
            unsafe {
                let _ = devices.RegisterEndpointNotificationCallback(&client);
            }
        }
        loop {
            let mics: Vec<Mic> = devices.as_ref().and_then(|d| Mic::all(d, &ear).ok()).unwrap_or_default();
            tell(&mics);
            let Ok(first) = rx.recv() else { return };
            // Changes come several at a time.
            std::thread::sleep(Duration::from_millis(120));
            for what in std::iter::once(first).chain(rx.try_iter()) {
                if let Do::Mute(on) = what {
                    for volume in mics.iter().filter(|m| !m.used.is_empty()).filter_map(|m| m.volume.as_ref()) {
                        unsafe {
                            let _ = volume.SetMute(on, std::ptr::null());
                        }
                    }
                    // The button shows it done already: say how it is, should that have failed.
                    set(|now| now.muted = !on);
                }
            }
        }
    });
}

/// Mutes the microphones in use, or lets them hear again.
pub fn mute(on: bool) {
    if let Some(to) = TO.get() {
        let _ = to.send(Do::Mute(on));
    }
}

fn tell(mics: &[Mic]) {
    let own = std::process::id();
    let names = |pids: &mut dyn Iterator<Item = u32>| pids.filter(|p| *p != own).map(name).collect::<Vec<_>>();
    let mic = names(&mut mics.iter().flat_map(|m| m.used.iter().copied()));
    let watching: Vec<u32> = CAMS.lock().unwrap().iter().flat_map(|c| c.values().flatten().copied()).collect();
    let cam = names(&mut watching.into_iter());
    let mut used = mics.iter().filter(|m| !m.used.is_empty()).peekable();
    let muted = used.peek().is_some() && used.all(|m| m.muted);
    set(|now| (now.mic, now.cam, now.muted) = (mic, cam, muted));
}

/// Hears of everything that could change who listens.
#[implement(IMMNotificationClient, IAudioSessionNotification, IAudioSessionEvents)]
#[derive(Clone)]
struct Ear(Sender<Do>);

impl Ear {
    fn look(&self) -> Result<()> {
        let _ = self.0.send(Do::Look);
        Ok(())
    }
}

impl IMMNotificationClient_Impl for Ear_Impl {
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.look()
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.look()
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.look()
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

impl IAudioSessionNotification_Impl for Ear_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.look()
    }
}

impl IAudioSessionEvents_Impl for Ear_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.look()
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.look()
    }
}

/// Muted or not, by whoever did it. Apps set how loud a microphone is all the time, which
/// isn't news.
#[implement(IAudioEndpointVolumeCallback)]
struct OnMute(Sender<Do>, bool);

impl IAudioEndpointVolumeCallback_Impl for OnMute_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if unsafe { data.as_ref() }.is_some_and(|d| d.bMuted.as_bool() != self.1) {
            let _ = self.0.send(Do::Look);
        }
        Ok(())
    }
}

struct Mic {
    manager: IAudioSessionManager2,
    on_new: IAudioSessionNotification,
    /// Kept, or they tell nothing.
    sessions: Vec<IAudioSessionControl>,
    on_state: IAudioSessionEvents,
    volume: Option<IAudioEndpointVolume>,
    on_mute: Option<IAudioEndpointVolumeCallback>,
    /// The processes that record from it.
    used: Vec<u32>,
    muted: bool,
}

impl Mic {
    fn all(devices: &IMMDeviceEnumerator, ear: &Ear) -> Result<Vec<Self>> {
        unsafe {
            let all = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            Ok((0..all.GetCount()?).filter_map(|i| Self::new(&all.Item(i).ok()?, ear).ok()).collect())
        }
    }

    fn new(device: &IMMDevice, ear: &Ear) -> Result<Self> {
        unsafe {
            let mut mic = Self {
                manager: device.Activate(CLSCTX_ALL, None)?,
                on_new: ear.clone().into(),
                sessions: Vec::new(),
                on_state: ear.clone().into(),
                volume: device.Activate(CLSCTX_ALL, None).ok(),
                on_mute: None,
                used: Vec::new(),
                muted: false,
            };
            mic.manager.RegisterSessionNotification(&mic.on_new)?;
            let all = mic.manager.GetSessionEnumerator()?;
            for i in 0..all.GetCount()? {
                let Ok(session) = all.GetSession(i) else { continue };
                // Followed before it's read, so no change is missed.
                let _ = session.RegisterAudioSessionNotification(&mic.on_state);
                if session.GetState() == Ok(AudioSessionStateActive)
                    && let Ok(pid) = session.cast::<IAudioSessionControl2>().and_then(|s| s.GetProcessId())
                {
                    mic.used.push(pid);
                }
                mic.sessions.push(session);
            }
            if let Some(volume) = &mic.volume {
                mic.muted = volume.GetMute().is_ok_and(|m| m.as_bool());
                let on_mute = OnMute(ear.0.clone(), mic.muted).into();
                let _ = volume.RegisterControlChangeNotify(&on_mute);
                mic.on_mute = Some(on_mute);
            }
            Ok(mic)
        }
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        unsafe {
            for session in &self.sessions {
                let _ = session.UnregisterAudioSessionNotification(&self.on_state);
            }
            let _ = self.manager.UnregisterSessionNotification(&self.on_new);
            if let (Some(volume), Some(on_mute)) = (&self.volume, &self.on_mute) {
                let _ = volume.UnregisterControlChangeNotify(on_mute);
            }
        }
    }
}

#[implement(IMFSensorActivitiesReportCallback)]
struct OnCamera(Sender<Do>);

impl IMFSensorActivitiesReportCallback_Impl for OnCamera_Impl {
    fn OnActivitiesReport(&self, report: Ref<IMFSensorActivitiesReport>) -> Result<()> {
        let report = report.ok()?;
        unsafe {
            for i in 0..report.GetCount()? {
                let camera = report.GetActivityReport(i)?;
                let (mut link, mut n) = ([0u16; 1024], 0);
                camera.GetSymbolicLink(&mut link, &mut n)?;
                let mut pids = Vec::new();
                for j in 0..camera.GetProcessCount()? {
                    let process = camera.GetProcessActivity(j)?;
                    if process.GetStreamingState()?.as_bool() {
                        pids.push(process.GetProcessId()?);
                    }
                }
                CAMS.lock().unwrap().get_or_insert_default().insert(text(&link), pids);
            }
        }
        let _ = self.0.send(Do::Look);
        Ok(())
    }
}

/// Follows the cameras for as long as what's returned is kept. Windows without its media
/// parts doesn't have this, so it's looked for instead of needed to start.
fn cameras(tx: Sender<Do>) -> Result<IMFSensorActivityMonitor> {
    type Begin = unsafe extern "system" fn(u32, u32) -> HRESULT;
    type Make = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    let find = |library: PCWSTR, name: PCSTR| unsafe {
        GetProcAddress(LoadLibraryW(library)?, name).ok_or_else(windows::core::Error::from_thread)
    };
    unsafe {
        let begin: Begin = std::mem::transmute(find(w!("mfplat.dll"), s!("MFStartup"))?);
        let make: Make = std::mem::transmute(find(w!("mfsensorgroup.dll"), s!("MFCreateSensorActivityMonitor"))?);
        begin(MF_VERSION, MFSTARTUP_LITE).ok()?;
        let on: IMFSensorActivitiesReportCallback = OnCamera(tx).into();
        let mut monitor = std::ptr::null_mut();
        make(on.as_raw(), &mut monitor).ok()?;
        let monitor = IMFSensorActivityMonitor::from_raw(monitor);
        monitor.Start()?;
        Ok(monitor)
    }
}

pub(super) fn text(utf16: &[u16]) -> String {
    let end = utf16.iter().position(|c| *c == 0).unwrap_or(utf16.len());
    String::from_utf16_lossy(&utf16[..end])
}

/// What to call a process: as its app is named, or its program describes itself.
pub(super) fn name(pid: u32) -> String {
    const UNKNOWN: &str = "Windows";
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return UNKNOWN.into() };
        let app = id_of(process).map(|id| super::media::app_name(&HSTRING::from(id)));
        let path = path_of(process);
        let _ = CloseHandle(process);
        let file = path.rsplit('\\').next().unwrap_or_default();
        let file = file.strip_suffix(".exe").unwrap_or(file);
        [app, described(&path), Some(file.into())]
            .into_iter()
            .flatten()
            .find(|n| !n.trim().is_empty())
            .map_or(UNKNOWN.into(), |n| n.trim().to_string())
    }
}

/// The id of a process' app, if it's one from a package.
pub(super) unsafe fn id_of(process: HANDLE) -> Option<String> {
    let (mut id, mut n) = ([0u16; 256], 256);
    let got = unsafe { GetApplicationUserModelId(process, &mut n, Some(PWSTR(id.as_mut_ptr()))) };
    got.is_ok().then(|| text(&id))
}

pub(super) unsafe fn path_of(process: HANDLE) -> String {
    let (mut path, mut n) = ([0u16; 1024], 1024);
    let got = unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n) };
    got.map(|_| text(&path)).unwrap_or_default()
}

/// A program's description of itself, in the first language it has one in.
fn described(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    unsafe {
        let mut info = vec![0u8; GetFileVersionInfoSizeW(&path, None) as usize];
        GetFileVersionInfoW(&path, None, info.len() as u32, info.as_mut_ptr().cast()).ok()?;
        let find = |what: &str| {
            let (mut at, mut n) = (std::ptr::null_mut(), 0);
            let found = VerQueryValueW(info.as_ptr().cast(), &HSTRING::from(what), &mut at, &mut n).as_bool();
            (found && n > 0 && !at.is_null()).then_some((at.cast::<u16>(), n as usize))
        };
        let (language, _) = find(r"\VarFileInfo\Translation").filter(|l| l.1 >= 4)?;
        let (a, b) = (language.read_unaligned(), language.add(1).read_unaligned());
        let (at, n) = find(&format!(r"\StringFileInfo\{a:04x}{b:04x}\FileDescription"))?;
        Some(text(std::slice::from_raw_parts(at, n)))
    }
}
