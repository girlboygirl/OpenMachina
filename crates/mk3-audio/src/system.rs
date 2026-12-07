//! Windows render-endpoint peak metering.
//!
//! This uses `IAudioMeterInformation`, not a WASAPI loopback stream. The
//! endpoint meter remains readable while Ableton owns the MK3 through native
//! ASIO, which is what makes system-audio reference metering possible without
//! switching Live to FlexASIO.

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::core::{HSTRING, IUnknown};

use crate::SystemSnapshot;

#[derive(Debug, Clone, Serialize)]
pub struct SystemEndpoint {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct SystemPeak {
    pub peak: f32,
    pub peak_l: f32,
    pub peak_r: f32,
}

pub struct SystemMeter {
    _device: IMMDevice,
    meter: IAudioMeterInformation,
    id: String,
    name: String,
    channels: usize,
    // Drop the COM apartment after the interfaces above.
    _com: ComApartment,
}

impl SystemMeter {
    pub fn connect_default() -> Result<Self> {
        let com = ComApartment::init()?;
        let enumerator = create_enumerator()?;
        let device = unsafe {
            enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .context("failed to get the default render endpoint")?
        };
        Self::from_device(com, device)
    }

    pub fn connect(endpoint_id: Option<&str>) -> Result<Self> {
        let com = ComApartment::init()?;
        let enumerator = create_enumerator()?;
        let device = match endpoint_id {
            Some(id) if !id.trim().is_empty() => {
                let id = HSTRING::from(id);
                unsafe {
                    enumerator
                        .GetDevice(&id)
                        .with_context(|| format!("failed to open audio endpoint {}", id))
                }
            }
            _ => unsafe {
                enumerator
                    .GetDefaultAudioEndpoint(eRender, eMultimedia)
                    .context("failed to get the default render endpoint")
            },
        }?;
        Self::from_device(com, device)
    }

    fn from_device(com: ComApartment, device: IMMDevice) -> Result<Self> {
        let id = unsafe { device_id(&device)? };
        let name = unsafe { device_name(&device).unwrap_or_else(|_| "Audio output".to_string()) };
        let meter: IAudioMeterInformation = unsafe {
            device
                .Activate(CLSCTX_ALL, None)
                .context("failed to activate the endpoint meter")?
        };
        let channels = unsafe {
            meter
                .GetMeteringChannelCount()
                .context("failed to read the metering channel count")?
                .max(1) as usize
        };
        Ok(Self {
            _device: device,
            meter,
            id,
            name,
            channels,
            _com: com,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn read(&self) -> Result<SystemPeak> {
        let peak = unsafe {
            self.meter
                .GetPeakValue()
                .context("failed to read the endpoint peak")?
        };
        let mut values = vec![0.0f32; self.channels];
        if self.channels > 0 {
            unsafe {
                self.meter
                    .GetChannelsPeakValues(&mut values)
                    .context("failed to read the endpoint channel peaks")?;
            }
        }
        let left = values.first().copied().unwrap_or(peak);
        let right = values.get(1).copied().unwrap_or(left);
        Ok(SystemPeak {
            peak: clamp(peak),
            peak_l: clamp(left),
            peak_r: clamp(right),
        })
    }

    pub fn snapshot(&self) -> SystemSnapshot {
        match self.read() {
            Ok(peak) => SystemSnapshot {
                listening: true,
                endpoint: Some(self.name.clone()),
                peak: peak.peak,
                peak_l: peak.peak_l,
                peak_r: peak.peak_r,
                error: None,
            },
            Err(error) => SystemSnapshot {
                listening: false,
                endpoint: Some(self.name.clone()),
                peak: 0.0,
                peak_l: 0.0,
                peak_r: 0.0,
                error: Some(format!("{error:#}")),
            },
        }
    }
}

pub fn list_endpoints() -> Result<Vec<SystemEndpoint>> {
    let _com = ComApartment::init()?;
    let enumerator = create_enumerator()?;
    let default_id = unsafe {
        enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()
            .and_then(|device| device_id(&device).ok())
    };
    let collection = unsafe {
        enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .context("failed to enumerate render endpoints")?
    };
    let count = unsafe {
        collection
            .GetCount()
            .context("failed to count render endpoints")?
    };
    let mut endpoints = Vec::with_capacity(count as usize);
    for index in 0..count {
        let device = unsafe {
            collection
                .Item(index)
                .with_context(|| format!("failed to read render endpoint {index}"))?
        };
        let id = unsafe { device_id(&device)? };
        let name = unsafe { device_name(&device).unwrap_or_else(|_| "Audio output".to_string()) };
        endpoints.push(SystemEndpoint {
            is_default: default_id.as_deref() == Some(id.as_str()),
            id,
            name,
        });
    }
    Ok(endpoints)
}

pub struct ComApartment {
    uninit: bool,
}

impl ComApartment {
    pub fn init() -> Result<Self> {
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if result == RPC_E_CHANGED_MODE {
            return Ok(Self { uninit: false });
        }
        if result.is_err() {
            return Err(anyhow!("CoInitializeEx failed: {result:?}"));
        }
        Ok(Self { uninit: true })
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn create_enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe {
        CoCreateInstance(&MMDeviceEnumerator, None::<&IUnknown>, CLSCTX_ALL)
            .context("failed to create the Windows audio endpoint enumerator")
    }
}

unsafe fn device_id(device: &IMMDevice) -> Result<String> {
    let id = unsafe { device.GetId().context("failed to read endpoint id")? };
    let text = unsafe { id.to_string() };
    unsafe { CoTaskMemFree(Some(id.0 as _)) };
    text.context("failed to decode endpoint id")
}

unsafe fn device_name(device: &IMMDevice) -> Result<String> {
    let store = unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .context("failed to open endpoint properties")?
    };
    let mut value: PROPVARIANT = unsafe {
        store
            .GetValue(&PKEY_Device_FriendlyName)
            .context("failed to read endpoint friendly name")?
    };
    let name = unsafe {
        if value.Anonymous.Anonymous.vt == VT_LPWSTR {
            value
                .Anonymous
                .Anonymous
                .Anonymous
                .pwszVal
                .to_string()
                .unwrap_or_default()
        } else {
            String::new()
        }
    };
    unsafe {
        let _ = PropVariantClear(&mut value);
    }
    Ok(if name.trim().is_empty() {
        "Audio output".to_string()
    } else {
        name
    })
}

fn clamp(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_non_finite_values() {
        assert_eq!(clamp(f32::NAN), 0.0);
        assert_eq!(clamp(2.0), 1.0);
        assert_eq!(clamp(-1.0), 0.0);
    }
}
