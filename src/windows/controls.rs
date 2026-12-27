//! What Windows lets an app turn on and off: its radios, and sharing the internet. The
//! brightness is the built-in screen's; others have no way that all of them know.

use std::ffi::c_void;

use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Networking::Connectivity::{ConnectionProfile, NetworkConnectivityLevel, NetworkInformation};
use windows::Networking::NetworkOperators::{
    NetworkOperatorTetheringManager as Sharing, TetheringCapability, TetheringOperationStatus, TetheringOperationalState,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, Result, interface, w};

use crate::controls::{Switches, What};

const NOT_ALLOWED: &str = "Not allowed";

pub struct Controls;

impl Controls {
    pub fn new() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        Self
    }

    pub fn look(&self) -> Switches {
        let radios = radios().unwrap_or_default();
        let on = |kind| {
            let mut all = radios.iter().filter(|r| r.0 == kind).peekable();
            all.peek().is_some().then(|| all.any(|r| r.1))
        };
        let wifi = on(RadioKind::WiFi);
        Switches {
            wifi,
            network: if wifi == Some(true) { network().unwrap_or_default() } else { String::new() },
            bluetooth: on(RadioKind::Bluetooth),
            hotspot: wifi.and_then(|_| hotspot()),
            light: light(),
            ..Switches::default()
        }
    }

    pub fn turn(&self, what: What, on: bool) -> std::result::Result<(), &'static str> {
        let done = match what {
            What::Wifi => turn(RadioKind::WiFi, on),
            What::Bluetooth => turn(RadioKind::Bluetooth, on),
            What::Hotspot if internet().is_none() => return Err("No internet"),
            What::Hotspot => share(on),
            What::Flight => fly(on).map(|_| true),
        };
        match done {
            Ok(true) => Ok(()),
            Ok(false) => Err(NOT_ALLOWED),
            Err(e) => {
                crate::log(&format!("turning {what:?} {}: {e}", if on { "on" } else { "off" }));
                Err("Didn't work")
            }
        }
    }

    /// Windows' own flight mode, or none if it doesn't tell.
    pub fn flight(&self) -> Option<bool> {
        let (mut radios, mut other, mut why) = (1, 0, 0);
        unsafe { manager().ok()?.state(&mut radios, &mut other, &mut why).ok().ok()? };
        Some(radios == 0)
    }

    pub fn join(&self) {
        if let Err(e) = unsafe { join() } {
            crate::log(&format!("looking for a known network: {e}"));
        }
    }

    pub fn set_light(&self, part: f32) {
        // The same plugged in and on battery.
        let to = (part * 100.0).round() as u8;
        let _ = screen(SET_BRIGHTNESS, &[3, to, to], &mut []);
    }
}

/// What Windows' own panel turns flight mode on with. It isn't documented, so nothing here
/// counts on it being there.
const RADIO_MANAGER: GUID = GUID::from_u128(0x581333f6_28db_41be_bc7a_ff201f12f3f6);

#[interface("db3afbfb-08e6-46c6-aa70-bf9a34c30ab7")]
unsafe trait IRadioManager: IUnknown {
    fn is_supported(&self, supported: *mut u32) -> HRESULT;
    fn radios(&self, all: *mut *mut c_void) -> HRESULT;
    fn state(&self, on: *mut i32, other: *mut i32, why: *mut i32) -> HRESULT;
    fn set_state(&self, on: i32) -> HRESULT;
}

fn manager() -> Result<IRadioManager> {
    unsafe { CoCreateInstance(&RADIO_MANAGER, None, CLSCTX_LOCAL_SERVER) }
}

fn fly(on: bool) -> Result<()> {
    unsafe { manager()?.set_state(!on as i32).ok() }
}

fn radios() -> Result<Vec<(RadioKind, bool)>> {
    let all = Radio::GetRadiosAsync()?.join()?;
    Ok(all.into_iter().filter_map(|r| Some((r.Kind().ok()?, r.State().ok()? == RadioState::On))).collect())
}

fn turn(kind: RadioKind, on: bool) -> Result<bool> {
    if Radio::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed {
        return Ok(false);
    }
    let to = if on { RadioState::On } else { RadioState::Off };
    let mut all = true;
    for radio in Radio::GetRadiosAsync()?.join()? {
        if radio.Kind()? == kind {
            all &= radio.SetStateAsync(to)?.join()? == RadioAccessStatus::Allowed;
        }
    }
    Ok(all)
}

fn network() -> Result<String> {
    for profile in NetworkInformation::GetConnectionProfiles()? {
        if profile.IsWlanConnectionProfile()? && profile.GetNetworkConnectivityLevel()? != NetworkConnectivityLevel::None {
            return Ok(profile.ProfileName()?.to_string());
        }
    }
    Ok(String::new())
}

fn internet() -> Option<ConnectionProfile> {
    NetworkInformation::GetInternetConnectionProfile().ok()
}

/// None if this computer can't. Without internet that isn't known, and it's off.
fn hotspot() -> Option<bool> {
    let Some(profile) = internet() else { return Some(false) };
    if Sharing::GetTetheringCapabilityFromConnectionProfile(&profile).ok()? != TetheringCapability::Enabled {
        return None;
    }
    let state = Sharing::CreateFromConnectionProfile(&profile).ok()?.TetheringOperationalState().ok()?;
    Some(state == TetheringOperationalState::On)
}

fn share(on: bool) -> Result<bool> {
    let Some(profile) = internet() else { return Ok(false) };
    // It's Wi-Fi others connect to, also when the internet comes by cable.
    if on && !turn(RadioKind::WiFi, true)? {
        return Ok(false);
    }
    let sharing = Sharing::CreateFromConnectionProfile(&profile)?;
    let done = if on { sharing.StartTetheringAsync()? } else { sharing.StopTetheringAsync()? }.join()?;
    let status = done.Status()?;
    if status != TetheringOperationStatus::Success {
        crate::log(&format!("hotspot: status {}", status.0));
    }
    Ok(status == TetheringOperationStatus::Success)
}

/// Connects to the strongest network that's known, unless there's a connection by now.
unsafe fn join() -> Result<()> {
    let ok = |code: u32| windows::Win32::Foundation::WIN32_ERROR(code).ok();
    unsafe {
        let (mut wlan, mut version) = (HANDLE::default(), 0);
        ok(WlanOpenHandle(2, None, &mut version, &mut wlan))?;
        let done = (|| {
            let mut cards = std::ptr::null_mut();
            ok(WlanEnumInterfaces(wlan, None, &mut cards))?;
            let all = std::slice::from_raw_parts((*cards).InterfaceInfo.as_ptr(), (*cards).dwNumberOfItems as usize);
            let free: Vec<_> = all.iter().filter(|c| c.isState == wlan_interface_state_disconnected).map(|c| c.InterfaceGuid).collect();
            WlanFreeMemory(cards.cast());
            for card in free {
                let mut list = std::ptr::null_mut();
                ok(WlanGetAvailableNetworkList(wlan, &card, 0, None, &mut list))?;
                let near = std::slice::from_raw_parts((*list).Network.as_ptr(), (*list).dwNumberOfItems as usize);
                let known = |n: &&WLAN_AVAILABLE_NETWORK| n.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0 && n.bNetworkConnectable.as_bool();
                let best = near.iter().filter(known).max_by_key(|n| n.wlanSignalQuality).copied();
                WlanFreeMemory(list.cast());
                if let Some(best) = best {
                    let to = WLAN_CONNECTION_PARAMETERS {
                        wlanConnectionMode: wlan_connection_mode_profile,
                        strProfile: PCWSTR(best.strProfileName.as_ptr()),
                        dot11BssType: best.dot11BssType,
                        ..Default::default()
                    };
                    ok(WlanConnect(wlan, &card, &to, None))?;
                }
            }
            Ok(())
        })();
        WlanCloseHandle(wlan, None);
        done
    }
}

// The three calls every built-in screen's driver has, from ntddvdeo.h.
const BRIGHTNESSES: u32 = 0x230494;
const BRIGHTNESS: u32 = 0x230498;
const SET_BRIGHTNESS: u32 = 0x23049C;

fn light() -> Option<f32> {
    // Screens that can't be set have no steps.
    let mut steps = [0u8; 256];
    if screen(BRIGHTNESSES, &[], &mut steps)? < 2 {
        return None;
    }
    // Which of the two counts, plugged in, and on battery.
    let mut now = [0u8; 3];
    screen(BRIGHTNESS, &[], &mut now)?;
    let level = if now[0] == 2 { now[2] } else { now[1] };
    Some(level.min(100) as f32 / 100.0)
}

fn screen(what: u32, give: &[u8], get: &mut [u8]) -> Option<u32> {
    unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        // To read and to write.
        let lcd = CreateFileW(w!(r"\\.\LCD"), 0xC000_0000, share, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).ok()?;
        let mut got = 0;
        let give = (!give.is_empty()).then_some((give.as_ptr().cast::<c_void>(), give.len() as u32));
        let done = DeviceIoControl(
            lcd,
            what,
            give.map(|g| g.0),
            give.map_or(0, |g| g.1),
            Some(get.as_mut_ptr().cast()),
            get.len() as u32,
            Some(&mut got),
            None,
        );
        let _ = CloseHandle(lcd);
        done.ok().map(|_| got)
    }
}

/// Turns nothing on or off: it sets what's already so.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "asks this computer"]
    fn what_this_computer_has() {
        let controls = Controls::new();
        let now = controls.look();
        println!("{now:?}");
        if let Some(light) = now.light {
            controls.set_light(light);
            assert_eq!(controls.look().light, Some(light));
        }
        println!("flight mode: {:?}", controls.flight());
        assert!(controls.flight().is_some());
        if now.wifi == Some(true) {
            assert_eq!(controls.turn(What::Wifi, true), Ok(()));
        }
    }
}
