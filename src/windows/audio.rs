//! The speakers' volume, told by events, and how loud they are right now.

use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::{CLSCTX_ALL, CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{GUID, PCWSTR, Result, implement};

use crate::audio::{Event, Tell};

/// Marks the changes made here, which need no volume pill.
const OURS: GUID = GUID::from_u128(0x3c1d7a52_90be_4f0b_a7d5_5b0e6f3a9c11);

#[implement(IAudioEndpointVolumeCallback)]
struct OnVolume(Tell);

impl IAudioEndpointVolumeCallback_Impl for OnVolume_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let ours = unsafe { data.as_ref() }.is_some_and(|d| d.guidEventContext == OURS);
        (self.0)(Event::Volume { ours });
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct OnDevice(Tell);

impl IMMNotificationClient_Impl for OnDevice_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            (self.0)(Event::Device);
        }
        Ok(())
    }
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

pub struct Audio {
    devices: Option<IMMDeviceEnumerator>,
    volume: Option<IAudioEndpointVolume>,
    meter: Option<IAudioMeterInformation>,
    on_volume: Option<IAudioEndpointVolumeCallback>,
    _on_device: Option<IMMNotificationClient>,
    pub level: f32,
    pub muted: bool,
}

impl Audio {
    pub fn silent() -> Self {
        Self { devices: None, volume: None, meter: None, on_volume: None, _on_device: None, level: 0.6, muted: false }
    }

    pub fn new(tell: Tell) -> Self {
        let mut audio = Self::silent();
        audio.on_volume = Some(OnVolume(tell.clone()).into());
        unsafe {
            audio.devices = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).ok();
            if let Some(devices) = &audio.devices {
                let client: IMMNotificationClient = OnDevice(tell).into();
                let _ = devices.RegisterEndpointNotificationCallback(&client);
                audio._on_device = Some(client);
            }
        }
        audio.reopen();
        audio
    }

    /// Follow the default speakers, which changed.
    pub fn reopen(&mut self) {
        unsafe {
            if let (Some(old), Some(cb)) = (self.volume.take(), &self.on_volume) {
                let _ = old.UnregisterControlChangeNotify(cb);
            }
            self.meter = None;
            let Some(devices) = &self.devices else { return };
            let Ok(device) = devices.GetDefaultAudioEndpoint(eRender, eMultimedia) else { return };
            self.volume = device.Activate(CLSCTX_ALL, None).ok();
            self.meter = device.Activate(CLSCTX_ALL, None).ok();
            if let (Some(volume), Some(cb)) = (&self.volume, &self.on_volume) {
                let _ = volume.RegisterControlChangeNotify(cb);
            }
        }
        self.refresh();
    }

    /// Reads the volume: whether it's another than before.
    pub fn refresh(&mut self) -> bool {
        let Some(volume) = &self.volume else { return false };
        let old = (self.level, self.muted);
        unsafe {
            self.level = volume.GetMasterVolumeLevelScalar().unwrap_or(self.level);
            self.muted = volume.GetMute().map(|m| m.as_bool()).unwrap_or(self.muted);
        }
        (old.0 - self.level).abs() > 0.001 || old.1 != self.muted
    }

    pub fn set(&mut self, level: f32) {
        self.level = level.clamp(0.0, 1.0);
        if let Some(volume) = &self.volume {
            unsafe {
                let _ = volume.SetMasterVolumeLevelScalar(self.level, &OURS);
                if self.muted && self.level > 0.0 {
                    let _ = volume.SetMute(false, &OURS);
                }
            }
        }
        self.muted &= self.level == 0.0;
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if let Some(volume) = &self.volume {
            unsafe {
                let _ = volume.SetMute(self.muted, &OURS);
            }
        }
    }

    /// The microphones that are in use.
    pub fn mute_mic(&self, on: bool) {
        super::watch::mute(on);
    }

    /// Nobody asks how loud it is for now, which costs nothing here.
    pub fn rest(&self) {}

    pub fn peak(&self) -> f32 {
        self.meter.as_ref().and_then(|m| unsafe { m.GetPeakValue() }.ok()).unwrap_or(0.0)
    }
}
