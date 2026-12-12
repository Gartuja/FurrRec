use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, Stream, StreamConfig};
use serde::Serialize;
use std::collections::{HashSet, VecDeque};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{WriteFile, PIPE_ACCESS_OUTBOUND};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};

#[derive(Debug, Clone, Serialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

pub fn list_microphones() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.name().ok())
        .unwrap_or_default();

    let mut seen = HashSet::new();
    let mut devices = Vec::new();

    if let Ok(iter) = host.input_devices() {
        for dev in iter {
            if let Ok(name) = dev.name() {
                let clean = name.trim().to_string();
                if clean.is_empty() || !seen.insert(clean.clone()) {
                    continue;
                }
                let is_default = !default_name.is_empty() && clean == default_name;
                devices.push(AudioDeviceInfo {
                    id: clean.clone(),
                    name: clean,
                    is_default,
                });
            }
        }
    }

    // Sort default microphone first
    devices.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.name.cmp(&b.name)));
    devices
}

const TARGET_RATE: u32 = 48000;
const CHANNELS: usize = 2;
const MAX_BUFFER_SAMPLES: usize = (TARGET_RATE as usize) * CHANNELS; // 1 second cap

trait AudioSample: Copy {
    fn to_f32(self) -> f32;
}

impl AudioSample for f32 {
    #[inline]
    fn to_f32(self) -> f32 {
        self
    }
}

impl AudioSample for i16 {
    #[inline]
    fn to_f32(self) -> f32 {
        self as f32 / 32768.0
    }
}

impl AudioSample for u16 {
    #[inline]
    fn to_f32(self) -> f32 {
        (self as f32 - 32768.0) / 32768.0
    }
}

fn push_resampled_stereo<T: AudioSample>(
    buf: &Arc<Mutex<VecDeque<f32>>>,
    input: &[T],
    in_channels: usize,
    in_rate: u32,
) {
    if input.is_empty() || in_channels == 0 || in_rate == 0 {
        return;
    }
    let in_frames = input.len() / in_channels;
    if in_frames == 0 {
        return;
    }

    let out_frames = if in_rate == TARGET_RATE {
        in_frames
    } else {
        ((in_frames as u64 * TARGET_RATE as u64) / in_rate as u64).max(1) as usize
    };

    let mut guard = match buf.lock() {
        Ok(g) => g,
        Err(_) => return,
    };

    for i in 0..out_frames {
        let src_pos = if in_rate == TARGET_RATE {
            i as f64
        } else {
            (i as f64 * in_rate as f64) / TARGET_RATE as f64
        };
        let idx0 = (src_pos.floor() as usize).min(in_frames - 1);
        let idx1 = (idx0 + 1).min(in_frames - 1);
        let frac = (src_pos - idx0 as f64) as f32;

        let (l0, r0) = extract_stereo(input, idx0, in_channels);
        let (l1, r1) = extract_stereo(input, idx1, in_channels);

        let l = l0 + (l1 - l0) * frac;
        let r = r0 + (r1 - r0) * frac;

        guard.push_back(l);
        guard.push_back(r);
    }

    while guard.len() > MAX_BUFFER_SAMPLES {
        guard.pop_front();
    }
}

#[inline]
fn extract_stereo<T: AudioSample>(data: &[T], frame: usize, channels: usize) -> (f32, f32) {
    let base = frame * channels;
    if channels == 1 {
        let m = data[base].to_f32();
        (m, m)
    } else {
        (data[base].to_f32(), data[base + 1].to_f32())
    }
}

fn spawn_capture_stream(
    device: &Device,
    buf: Arc<Mutex<VecDeque<f32>>>,
    is_loopback: bool,
) -> Option<Stream> {
    let supported = if is_loopback {
        device
            .default_input_config()
            .or_else(|_| device.default_output_config())
            .ok()?
    } else {
        device.default_input_config().ok()?
    };

    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let in_channels = config.channels as usize;
    let in_rate = config.sample_rate.0;

    let err_fn = |err| {
        eprintln!("Audio stream warning: {err}");
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            &config,
            move |data: &[f32], _| {
                push_resampled_stereo(&buf, data, in_channels, in_rate);
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            &config,
            move |data: &[i16], _| {
                push_resampled_stereo(&buf, data, in_channels, in_rate);
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            &config,
            move |data: &[u16], _| {
                push_resampled_stereo(&buf, data, in_channels, in_rate);
            },
            err_fn,
            None,
        ),
        _ => return None,
    }
    .ok()?;

    stream.play().ok()?;
    Some(stream)
}

pub struct AudioCaptureSession {
    pub pipe_name: String,
    running: Arc<AtomicBool>,
    mic_gain: Arc<AtomicU32>,
    sys_gain: Arc<AtomicU32>,
    worker: Option<JoinHandle<()>>,
}

impl AudioCaptureSession {
    pub fn start(
        pipe_id: &str,
        mic_name: Option<String>,
        capture_system_audio: bool,
        mic_volume: f32,
        system_volume: f32,
    ) -> Result<Self, String> {
        let pipe_name = format!(r"\\.\pipe\pulse_overlay_audio_{}", pipe_id);
        let wide_name: Vec<u16> = OsStr::new(&pipe_name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let raw_handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(wide_name.as_ptr()),
                PIPE_ACCESS_OUTBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                65536,
                0,
                0,
                None,
            )
        };

        if raw_handle == INVALID_HANDLE_VALUE || raw_handle.is_invalid() {
            return Err("Falha ao criar pipe de áudio para gravação.".to_string());
        }

        let handle_val = raw_handle.0 as usize;
        let running = Arc::new(AtomicBool::new(true));
        let mic_gain = Arc::new(AtomicU32::new(mic_volume.clamp(0.0, 2.0).to_bits()));
        let sys_gain = Arc::new(AtomicU32::new(system_volume.clamp(0.0, 2.0).to_bits()));

        let running_clone = Arc::clone(&running);
        let mic_gain_clone = Arc::clone(&mic_gain);
        let sys_gain_clone = Arc::clone(&sys_gain);

        let worker = thread::spawn(move || {
            let handle = HANDLE(handle_val as *mut std::ffi::c_void);
            let sys_buf = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(
                TARGET_RATE as usize,
            )));
            let mic_buf = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(
                TARGET_RATE as usize,
            )));

            let host = cpal::default_host();
            let mut _streams: Vec<Stream> = Vec::new();

            if capture_system_audio {
                if let Some(out_dev) = host.default_output_device() {
                    if let Some(s) = spawn_capture_stream(&out_dev, Arc::clone(&sys_buf), true) {
                        _streams.push(s);
                    }
                }
            }

            if let Some(target_mic) = mic_name {
                if !target_mic.is_empty() && target_mic != "none" {
                    let chosen = host
                        .input_devices()
                        .ok()
                        .and_then(|mut iter| {
                            iter.find(|d| d.name().map(|n| n.trim() == target_mic).unwrap_or(false))
                        })
                        .or_else(|| host.default_input_device());
                    if let Some(mic_dev) = chosen {
                        if let Some(s) = spawn_capture_stream(&mic_dev, Arc::clone(&mic_buf), false) {
                            _streams.push(s);
                        }
                    }
                }
            }

            // Wait for FFmpeg to connect to the named pipe
            let connected = unsafe { ConnectNamedPipe(handle, None) };
            if connected.is_err() && !running_clone.load(Ordering::Relaxed) {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return;
            }

            // 20ms chunk @ 48kHz stereo = 960 frames = 1920 samples = 3840 bytes (50% fewer wakeups)
            const CHUNK_SAMPLES: usize = 960 * CHANNELS;
            let mut out_bytes = vec![0u8; CHUNK_SAMPLES * 2];
            let mut next_tick = Instant::now();

            while running_clone.load(Ordering::Relaxed) {
                next_tick += Duration::from_millis(20);
                let now = Instant::now();
                if next_tick > now {
                    thread::sleep(next_tick - now);
                } else if now.duration_since(next_tick) > Duration::from_millis(100) {
                    next_tick = now;
                }

                let m_vol = f32::from_bits(mic_gain_clone.load(Ordering::Relaxed));
                let s_vol = f32::from_bits(sys_gain_clone.load(Ordering::Relaxed));

                let mut s_guard = sys_buf.lock().unwrap_or_else(|e| e.into_inner());
                let mut m_guard = mic_buf.lock().unwrap_or_else(|e| e.into_inner());

                for i in 0..CHUNK_SAMPLES {
                    let s_val = s_guard.pop_front().unwrap_or(0.0) * s_vol;
                    let m_val = m_guard.pop_front().unwrap_or(0.0) * m_vol;
                    let mixed = (s_val + m_val).clamp(-1.0, 1.0);
                    let pcm = (mixed * 32767.0) as i16;
                    let bytes = pcm.to_le_bytes();
                    out_bytes[i * 2] = bytes[0];
                    out_bytes[i * 2 + 1] = bytes[1];
                }
                drop(s_guard);
                drop(m_guard);

                let mut written = 0u32;
                let res = unsafe {
                    WriteFile(handle, Some(&out_bytes), Some(&mut written), None)
                };
                if res.is_err() {
                    break;
                }
            }

            unsafe {
                let _ = DisconnectNamedPipe(handle);
                let _ = CloseHandle(handle);
            }
        });

        Ok(Self {
            pipe_name,
            running,
            mic_gain,
            sys_gain,
            worker: Some(worker),
        })
    }

    pub fn set_volumes(&self, mic_volume: f32, system_volume: f32) {
        self.mic_gain
            .store(mic_volume.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
        self.sys_gain
            .store(system_volume.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }

    pub fn stop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        // If pipe hasn't connected yet, open & close client end briefly to unblock ConnectNamedPipe
        if let Ok(_f) = std::fs::OpenOptions::new().read(true).open(&self.pipe_name) {}
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AudioCaptureSession {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_mono_44100_to_stereo_48000() {
        let buf = Arc::new(Mutex::new(VecDeque::new()));
        let input = vec![0.5_f32; 441];
        push_resampled_stereo(&buf, &input, 1, 44100);
        let guard = buf.lock().unwrap();
        assert_eq!(guard.len(), 480 * 2);
        assert!((guard[0] - 0.5).abs() < 1e-5);
        assert!((guard[1] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn keeps_stereo_48000_exact() {
        let buf = Arc::new(Mutex::new(VecDeque::new()));
        let input = vec![0.25_f32, -0.25_f32, 0.75_f32, -0.75_f32];
        push_resampled_stereo(&buf, &input, 2, 48000);
        let guard = buf.lock().unwrap();
        assert_eq!(guard.len(), 4);
        assert_eq!(guard[0], 0.25);
        assert_eq!(guard[1], -0.25);
    }
}
