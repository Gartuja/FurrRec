use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::Nvml;
use serde::Serialize;
use std::time::{Duration, Instant};
use sysinfo::{Components, CpuRefreshKind, MemoryRefreshKind, Networks, RefreshKind, System};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Debug, Clone, Serialize)]
pub struct SystemStats {
    pub cpu_name: String,
    pub cpu_usage: f32,
    pub cpu_freq_ghz: f32,
    pub cpu_temp_c: Option<f32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_percent: f32,
    pub gpu_name: String,
    pub gpu_usage: Option<u32>,
    pub gpu_temp_c: Option<u32>,
    pub gpu_vram_used_gb: Option<f32>,
    pub gpu_vram_total_gb: Option<f32>,
    pub gpu_clock_mhz: Option<u32>,
    pub gpu_power_w: Option<f32>,
    pub gpu_fan_percent: Option<u32>,
    pub net_down_kbps: f64,
    pub net_up_kbps: f64,
}

pub struct TelemetryCollector {
    sys: System,
    components: Components,
    networks: Networks,
    nvml: Option<Nvml>,
    fallback_gpu_name: String,
    fallback_vram_total_gb: Option<f32>,
    last_net_sample: Instant,
    prev_cpu_times: Option<(u64, u64, u64)>,
    last_cpu_sample: Instant,
    cached_cpu_usage: f32,
}

#[inline]
fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_system_times() -> Option<(u64, u64, u64)> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe {
        if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
            Some((
                filetime_to_u64(idle),
                filetime_to_u64(kernel),
                filetime_to_u64(user),
            ))
        } else {
            None
        }
    }
}

fn compute_cpu_percent(prev: (u64, u64, u64), curr: (u64, u64, u64)) -> Option<f32> {
    let d_idle = curr.0.saturating_sub(prev.0);
    let d_kernel = curr.1.saturating_sub(prev.1);
    let d_user = curr.2.saturating_sub(prev.2);
    let d_total = d_kernel.saturating_add(d_user);
    if d_total == 0 {
        return None;
    }
    let busy = d_total.saturating_sub(d_idle);
    let pct = (busy as f64 / d_total as f64) * 100.0;
    Some((pct as f32).clamp(0.0, 100.0))
}

impl TelemetryCollector {
    pub fn new() -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing().with_frequency())
                .with_memory(MemoryRefreshKind::everything()),
        );
        sys.refresh_cpu_frequency();
        sys.refresh_memory();

        let components = Components::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();
        let nvml = Nvml::init().ok();

        let (fallback_gpu_name, fallback_vram_total_gb) = query_dxgi_primary_gpu();
        let prev_cpu_times = read_system_times();

        Self {
            sys,
            components,
            networks,
            nvml,
            fallback_gpu_name,
            fallback_vram_total_gb,
            last_net_sample: Instant::now(),
            prev_cpu_times,
            last_cpu_sample: Instant::now(),
            cached_cpu_usage: 0.0,
        }
    }

    pub fn sample(&mut self) -> SystemStats {
        self.sys.refresh_cpu_frequency();
        self.sys.refresh_memory();
        self.components.refresh(false);
        self.networks.refresh(false);

        if self.last_cpu_sample.elapsed() >= Duration::from_millis(250) {
            if let Some(curr) = read_system_times() {
                if let Some(prev) = self.prev_cpu_times {
                    if let Some(pct) = compute_cpu_percent(prev, curr) {
                        self.cached_cpu_usage = pct;
                    }
                }
                self.prev_cpu_times = Some(curr);
                self.last_cpu_sample = Instant::now();
            }
        }

        let cpus = self.sys.cpus();
        let cpu_name = cpus
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Processador".to_string());

        let cpu_usage = self.cached_cpu_usage;
        let avg_freq_mhz = if cpus.is_empty() {
            0.0
        } else {
            cpus.iter().map(|c| c.frequency() as f32).sum::<f32>() / cpus.len() as f32
        };
        let cpu_freq_ghz = (avg_freq_mhz / 1000.0 * 100.0).round() / 100.0;

        let cpu_temp_c = self.read_cpu_temp();

        let bytes_to_gb = 1024.0_f64 * 1024.0 * 1024.0;
        let ram_total_gb = (self.sys.total_memory() as f64 / bytes_to_gb) as f32;
        let ram_used_gb = (self.sys.used_memory() as f64 / bytes_to_gb) as f32;
        let ram_percent = if ram_total_gb > 0.0 {
            (ram_used_gb / ram_total_gb) * 100.0
        } else {
            0.0
        };

        let elapsed = self.last_net_sample.elapsed().as_secs_f64().max(0.1);
        self.last_net_sample = Instant::now();
        let mut rx_bytes: u64 = 0;
        let mut tx_bytes: u64 = 0;
        for (_iface, data) in &self.networks {
            rx_bytes += data.received();
            tx_bytes += data.transmitted();
        }
        let net_down_kbps = (rx_bytes as f64 / 1024.0) / elapsed;
        let net_up_kbps = (tx_bytes as f64 / 1024.0) / elapsed;

        let mut gpu_name = self.fallback_gpu_name.clone();
        let mut gpu_usage = None;
        let mut gpu_temp_c = None;
        let mut gpu_vram_used_gb = None;
        let mut gpu_vram_total_gb = self.fallback_vram_total_gb;
        let mut gpu_clock_mhz = None;
        let mut gpu_power_w = None;
        let mut gpu_fan_percent = None;

        if let Some(ref nvml) = self.nvml {
            if let Ok(device) = nvml.device_by_index(0) {
                if let Ok(name) = device.name() {
                    gpu_name = name;
                }
                if let Ok(util) = device.utilization_rates() {
                    gpu_usage = Some(util.gpu);
                }
                if let Ok(temp) = device.temperature(TemperatureSensor::Gpu) {
                    gpu_temp_c = Some(temp);
                }
                if let Ok(mem) = device.memory_info() {
                    gpu_vram_used_gb = Some((mem.used as f64 / bytes_to_gb) as f32);
                    gpu_vram_total_gb = Some((mem.total as f64 / bytes_to_gb) as f32);
                }
                if let Ok(clock) = device.clock_info(Clock::Graphics) {
                    gpu_clock_mhz = Some(clock);
                }
                if let Ok(power_mw) = device.power_usage() {
                    gpu_power_w = Some(power_mw as f32 / 1000.0);
                }
                if let Ok(fan) = device.fan_speed(0) {
                    gpu_fan_percent = Some(fan);
                }
            }
        }

        SystemStats {
            cpu_name,
            cpu_usage,
            cpu_freq_ghz,
            cpu_temp_c,
            ram_used_gb,
            ram_total_gb,
            ram_percent,
            gpu_name,
            gpu_usage,
            gpu_temp_c,
            gpu_vram_used_gb,
            gpu_vram_total_gb,
            gpu_clock_mhz,
            gpu_power_w,
            gpu_fan_percent,
            net_down_kbps,
            net_up_kbps,
        }
    }

    fn read_cpu_temp(&self) -> Option<f32> {
        let mut best: Option<f32> = None;
        for comp in &self.components {
            let label = comp.label().to_lowercase();
            if label.contains("cpu")
                || label.contains("package")
                || label.contains("tctl")
                || label.contains("tdie")
                || label.contains("core")
            {
                if let Some(t) = comp.temperature() {
                    if t > 0.0 && t < 130.0 {
                        best = Some(best.map_or(t, |b| b.max(t)));
                    }
                }
            }
        }
        if best.is_some() {
            return best;
        }
        // Fallback: any valid ACPI thermal zone
        for comp in &self.components {
            if let Some(t) = comp.temperature() {
                if t > 10.0 && t < 120.0 {
                    return Some(t);
                }
            }
        }
        None
    }
}

fn query_dxgi_primary_gpu() -> (String, Option<f32>) {
    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            if let Ok(adapter) = factory.EnumAdapters1(0) {
                if let Ok(desc) = adapter.GetDesc1() {
                    let end = desc
                        .Description
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(desc.Description.len());
                    let name = String::from_utf16_lossy(&desc.Description[..end])
                        .trim()
                        .to_string();
                    let vram_gb = (desc.DedicatedVideoMemory as f64
                        / (1024.0 * 1024.0 * 1024.0)) as f32;
                    return (
                        if name.is_empty() {
                            "GPU Principal".to_string()
                        } else {
                            name
                        },
                        if vram_gb > 0.0 { Some(vram_gb) } else { None },
                    );
                }
            }
        }
    }
    ("GPU".to_string(), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_percent_computes_accurate_delta() {
        let prev = (900_000, 950_000, 50_000);
        let curr = (1_800_000, 1_900_000, 100_000);
        // d_idle = 900k, d_kernel = 950k, d_user = 50k -> total = 1000k, busy = 100k => 10%
        let pct = compute_cpu_percent(prev, curr).unwrap();
        assert!((pct - 10.0).abs() < 0.01);
    }

    #[test]
    fn system_times_reads_valid_cpu_usage() {
        let mut tel = TelemetryCollector::new();
        std::thread::sleep(Duration::from_millis(300));
        let stats = tel.sample();
        assert!(stats.cpu_usage >= 0.0 && stats.cpu_usage <= 100.0);
        assert!(stats.ram_total_gb > 0.0);
    }
}
