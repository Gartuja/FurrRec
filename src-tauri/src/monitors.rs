use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use windows::core::PCWSTR;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ERROR_NOT_FOUND};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub id: String,
    pub output_idx: u32,
    pub adapter_idx: u32,
    pub name: String,
    pub device_name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub refresh_hz: u32,
    pub is_primary: bool,
}

fn wide_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end]).trim().to_string()
}

fn get_display_details() -> HashMap<String, (String, u32, bool)> {
    let mut map = HashMap::new();
    unsafe {
        let mut dev_idx = 0u32;
        loop {
            let mut adapter_dev = DISPLAY_DEVICEW::default();
            adapter_dev.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            if !EnumDisplayDevicesW(PCWSTR::null(), dev_idx, &mut adapter_dev, 0).as_bool() {
                break;
            }
            dev_idx += 1;

            let device_name = wide_to_string(&adapter_dev.DeviceName);
            let is_primary = (adapter_dev.StateFlags & 0x00000004) != 0; // DISPLAY_DEVICE_PRIMARY_DEVICE

            let mut monitor_dev = DISPLAY_DEVICEW::default();
            monitor_dev.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            let friendly = if EnumDisplayDevicesW(
                PCWSTR(adapter_dev.DeviceName.as_ptr()),
                0,
                &mut monitor_dev,
                0,
            )
            .as_bool()
            {
                let s = wide_to_string(&monitor_dev.DeviceString);
                if s.is_empty() {
                    wide_to_string(&adapter_dev.DeviceString)
                } else {
                    s
                }
            } else {
                wide_to_string(&adapter_dev.DeviceString)
            };

            let mut dev_mode = DEVMODEW::default();
            dev_mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            let hz = if EnumDisplaySettingsW(
                PCWSTR(adapter_dev.DeviceName.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut dev_mode,
            )
            .as_bool()
            {
                dev_mode.dmDisplayFrequency
            } else {
                60
            };

            map.insert(device_name, (friendly, hz, is_primary));
        }
    }
    map
}

pub fn list_monitors() -> Vec<MonitorInfo> {
    let mut monitors = Vec::new();
    let details = get_display_details();

    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let mut adapter_idx = 0u32;
            loop {
                let adapter = match factory.EnumAdapters1(adapter_idx) {
                    Ok(a) => a,
                    Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                    Err(_) => break,
                };

                let mut output_idx = 0u32;
                loop {
                    let output = match adapter.EnumOutputs(output_idx) {
                        Ok(o) => o,
                        Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                        Err(_) => break,
                    };

                    if let Ok(desc) = output.GetDesc() {
                        if desc.AttachedToDesktop.as_bool() {
                            let rect = desc.DesktopCoordinates;
                            let width = rect.right - rect.left;
                            let height = rect.bottom - rect.top;
                            let device_name = wide_to_string(&desc.DeviceName);

                            let (friendly, refresh_hz, is_primary) = details
                                .get(&device_name)
                                .cloned()
                                .unwrap_or_else(|| {
                                    (
                                        format!("Monitor {}", monitors.len() + 1),
                                        60,
                                        rect.left == 0 && rect.top == 0,
                                    )
                                });

                            let display_num = monitors.len() + 1;
                            monitors.push(MonitorInfo {
                                id: format!("monitor_{}_{}", adapter_idx, output_idx),
                                output_idx,
                                adapter_idx,
                                name: format!("Monitor {} — {}", display_num, friendly),
                                device_name,
                                x: rect.left,
                                y: rect.top,
                                width,
                                height,
                                refresh_hz: if refresh_hz == 0 { 60 } else { refresh_hz },
                                is_primary,
                            });
                        }
                    }
                    output_idx += 1;
                }
                adapter_idx += 1;
            }
        }
    }

    // Fallback via EnumDisplayDevicesW if DXGI didn't return anything (e.g., headless/remote session)
    if monitors.is_empty() {
        unsafe {
            let mut dev_idx = 0u32;
            let mut out_idx = 0u32;
            loop {
                let mut adapter_dev = DISPLAY_DEVICEW::default();
                adapter_dev.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
                if !EnumDisplayDevicesW(PCWSTR::null(), dev_idx, &mut adapter_dev, 0).as_bool() {
                    break;
                }
                dev_idx += 1;
                if (adapter_dev.StateFlags & 0x00000001) == 0 {
                    // DISPLAY_DEVICE_ATTACHED_TO_DESKTOP
                    continue;
                }
                let device_name = wide_to_string(&adapter_dev.DeviceName);
                let is_primary = (adapter_dev.StateFlags & 0x00000004) != 0;
                let mut dev_mode = DEVMODEW::default();
                dev_mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
                if EnumDisplaySettingsW(
                    PCWSTR(adapter_dev.DeviceName.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut dev_mode,
                )
                .as_bool()
                {
                    let display_num = monitors.len() + 1;
                    let friendly = details
                        .get(&device_name)
                        .map(|d| d.0.clone())
                        .unwrap_or_else(|| format!("Monitor {}", display_num));
                    monitors.push(MonitorInfo {
                        id: format!("monitor_0_{}", out_idx),
                        output_idx: out_idx,
                        adapter_idx: 0,
                        name: format!("Monitor {} — {}", display_num, friendly),
                        device_name,
                        x: dev_mode.Anonymous1.Anonymous2.dmPosition.x,
                        y: dev_mode.Anonymous1.Anonymous2.dmPosition.y,
                        width: dev_mode.dmPelsWidth as i32,
                        height: dev_mode.dmPelsHeight as i32,
                        refresh_hz: dev_mode.dmDisplayFrequency.max(60),
                        is_primary,
                    });
                    out_idx += 1;
                }
            }
        }
    }

    monitors
}
