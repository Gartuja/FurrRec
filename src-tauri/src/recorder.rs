use crate::audio::AudioCaptureSession;
use crate::monitors::MonitorInfo;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static PIPE_COUNTER: AtomicU64 = AtomicU64::new(1);
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize)]
pub struct EncoderInfo {
    pub id: String,
    pub label: String,
    pub is_hardware: bool,
    pub ffmpeg_found: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CodecOption {
    pub id: String,
    pub name: String,
    pub tag: String,
    pub impact: String,
    pub description: String,
    pub is_hardware: bool,
    pub recommended: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RecordConfig {
    pub monitor: MonitorInfo,
    pub fps: u32,
    pub quality: String, // "fast" | "high" | "ultra"
    pub codec: Option<String>,
    pub bitrate_mbps: Option<u32>,
    pub mic_name: Option<String>,
    pub capture_mic: bool,
    pub capture_system_audio: bool,
    pub mic_volume: f32,
    pub system_volume: f32,
    pub filter_id: String,
    pub apply_filter_to_recording: bool,
    pub output_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecordingStatus {
    pub is_recording: bool,
    pub elapsed_secs: u64,
    pub output_path: Option<String>,
    pub encoder_label: String,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CaptureResult {
    pub path: String,
    pub size_mb: f64,
    pub duration_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenshotResult {
    pub path: String,
    pub width: i32,
    pub height: i32,
}

pub fn default_videos_dir() -> PathBuf {
    let base = dirs::video_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("FurrRec");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn default_pictures_dir() -> PathBuf {
    let base = dirs::picture_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("FurrRec");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn detect_available_codecs() -> (Vec<CodecOption>, bool) {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let Ok(output) = out else {
        return (Vec::new(), false);
    };

    let text = String::from_utf8_lossy(&output.stdout);
    let mut list = Vec::new();

    // Hardware H.264
    if text.contains("h264_nvenc") && test_encoder_usable("h264_nvenc") {
        list.push(CodecOption {
            id: "h264_nvenc".into(),
            name: "H.264 (NVENC GPU)".into(),
            tag: "Equilibrado".into(),
            impact: "Leve (GPU)".into(),
            description: "Equilibrado e super leve. Usa chip dedicado da placa NVIDIA com perda mínima de FPS e compatibilidade total (Discord, editores, celular).".into(),
            is_hardware: true,
            recommended: true,
        });
    } else if text.contains("h264_amf") && test_encoder_usable("h264_amf") {
        list.push(CodecOption {
            id: "h264_amf".into(),
            name: "H.264 (AMD AMF GPU)".into(),
            tag: "Equilibrado".into(),
            impact: "Leve (GPU)".into(),
            description: "Equilibrado e leve. Usa acelerador da GPU AMD com impacto mínimo na gameplay e compatibilidade universal em MP4.".into(),
            is_hardware: true,
            recommended: true,
        });
    } else if text.contains("h264_qsv") && test_encoder_usable("h264_qsv") {
        list.push(CodecOption {
            id: "h264_qsv".into(),
            name: "H.264 (Intel QSV GPU)".into(),
            tag: "Equilibrado".into(),
            impact: "Leve (GPU)".into(),
            description: "Equilibrado e leve via Intel QuickSync. Baixo uso de CPU e compatibilidade total.".into(),
            is_hardware: true,
            recommended: true,
        });
    }

    // Hardware HEVC / H.265
    if text.contains("hevc_nvenc") && test_encoder_usable("hevc_nvenc") {
        list.push(CodecOption {
            id: "hevc_nvenc".into(),
            name: "H.265 / HEVC (NVENC GPU)".into(),
            tag: "Menor Arquivo".into(),
            impact: "Leve/Médio (GPU)".into(),
            description: "Alta eficiência: mantém ótima nitidez gerando arquivos ~35% menores que H.264. Ideal para vídeos longos, mas alguns apps antigos não abrem HEVC.".into(),
            is_hardware: true,
            recommended: false,
        });
    } else if text.contains("hevc_amf") && test_encoder_usable("hevc_amf") {
        list.push(CodecOption {
            id: "hevc_amf".into(),
            name: "H.265 / HEVC (AMD AMF)".into(),
            tag: "Menor Arquivo".into(),
            impact: "Leve/Médio (GPU)".into(),
            description: "Alta compressão via GPU AMD (~35% menor que H.264 mantendo qualidade).".into(),
            is_hardware: true,
            recommended: false,
        });
    } else if text.contains("hevc_qsv") && test_encoder_usable("hevc_qsv") {
        list.push(CodecOption {
            id: "hevc_qsv".into(),
            name: "H.265 / HEVC (Intel QSV)".into(),
            tag: "Menor Arquivo".into(),
            impact: "Leve/Médio (GPU)".into(),
            description: "Alta compressão via Intel QuickSync com arquivos menores.".into(),
            is_hardware: true,
            recommended: false,
        });
    }

    // Hardware AV1
    if text.contains("av1_nvenc") && test_encoder_usable("av1_nvenc") {
        list.push(CodecOption {
            id: "av1_nvenc".into(),
            name: "AV1 (NVENC GPU)".into(),
            tag: "Melhor Qualidade".into(),
            impact: "Leve (GPU Nova Ger.)".into(),
            description: "Melhor qualidade por MB e tecnologia mais recente: até ~45% mais nítido/compacto que H.264 usando o encoder dedicado RTX 40/50.".into(),
            is_hardware: true,
            recommended: false,
        });
    } else if text.contains("av1_amf") && test_encoder_usable("av1_amf") {
        list.push(CodecOption {
            id: "av1_amf".into(),
            name: "AV1 (AMD AMF)".into(),
            tag: "Melhor Qualidade".into(),
            impact: "Leve (GPU)".into(),
            description: "Codec moderno com máxima nitidez e arquivos compactos via GPU AMD.".into(),
            is_hardware: true,
            recommended: false,
        });
    } else if text.contains("av1_qsv") && test_encoder_usable("av1_qsv") {
        list.push(CodecOption {
            id: "av1_qsv".into(),
            name: "AV1 (Intel QSV)".into(),
            tag: "Melhor Qualidade".into(),
            impact: "Leve (GPU)".into(),
            description: "Codec moderno com máxima nitidez e arquivos compactos via Intel Arc/QSV.".into(),
            is_hardware: true,
            recommended: false,
        });
    }

    // Software CPU Codecs
    if text.contains("libx264") {
        let no_hw = list.is_empty();
        list.push(CodecOption {
            id: "libx264".into(),
            name: "x264 H.264 (CPU)".into(),
            tag: "Pesado na CPU".into(),
            impact: "Moderado/Pesado (CPU)".into(),
            description: "Codificação pelo processador (sem usar a GPU). Boa qualidade e compatibilidade total, porém consome CPU e pode reduzir FPS em jogos pesados.".into(),
            is_hardware: false,
            recommended: no_hw,
        });
    }

    if text.contains("libx265") {
        list.push(CodecOption {
            id: "libx265".into(),
            name: "x265 / HEVC (CPU)".into(),
            tag: "Mais Pesado".into(),
            impact: "Muito Pesado (CPU)".into(),
            description: "Mais pesado para o processador: entrega compressão extrema via CPU, porém exige bastante processamento. Use apenas se tiver CPU sobrando.".into(),
            is_hardware: false,
            recommended: false,
        });
    }

    (list, true)
}

fn test_encoder_usable(encoder: &str) -> bool {
    let res = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=black:s=256x256:d=0.1",
            "-frames:v",
            "1",
            "-c:v",
            encoder,
            "-f",
            "null",
            "-",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    res.map(|s| s.success()).unwrap_or(false)
}

fn ffmpeg_filter_expr(filter_id: &str) -> Option<&'static str> {
    match filter_id {
        "vivid" => Some("eq=saturation=1.28:contrast=1.06:brightness=0.01,unsharp=5:5:0.75:5:5:0.0"),
        "cinema" => Some("eq=contrast=1.14:saturation=0.92:gamma=0.95,colorbalance=rs=-0.02:gs=0.0:bs=0.04"),
        "warm" => Some("colorbalance=rs=0.08:gs=0.02:bs=-0.07,eq=saturation=1.08"),
        "cool" => Some("colorbalance=rs=-0.06:gs=0.01:bs=0.09,eq=saturation=1.05"),
        "bw" => Some("hue=s=0,eq=contrast=1.15"),
        "sepia" => Some("colorchannelmixer=.393:.769:.189:0:.349:.686:.168:0:.272:.534:.131"),
        "night" => Some("eq=brightness=-0.04:contrast=1.05:gamma=0.92:saturation=0.9"),
        _ => None,
    }
}

pub struct RecorderManager {
    pub encoder: EncoderInfo,
    pub codecs: Vec<CodecOption>,
    child: Option<Child>,
    audio_session: Option<AudioCaptureSession>,
    started_at: Option<Instant>,
    current_output: Option<PathBuf>,
    last_error: Option<String>,
}

impl RecorderManager {
    pub fn new() -> Self {
        let (codecs, ffmpeg_found) = detect_available_codecs();
        let encoder = if !ffmpeg_found {
            EncoderInfo {
                id: "none".to_string(),
                label: "FFmpeg não encontrado".to_string(),
                is_hardware: false,
                ffmpeg_found: false,
            }
        } else if let Some(first) = codecs.first() {
            EncoderInfo {
                id: first.id.clone(),
                label: first.name.clone(),
                is_hardware: first.is_hardware,
                ffmpeg_found: true,
            }
        } else {
            EncoderInfo {
                id: "libx264".to_string(),
                label: "x264 Software (CPU)".to_string(),
                is_hardware: false,
                ffmpeg_found: true,
            }
        };

        Self {
            encoder,
            codecs,
            child: None,
            audio_session: None,
            started_at: None,
            current_output: None,
            last_error: None,
        }
    }

    pub fn status(&mut self) -> RecordingStatus {
        let mut active = false;
        if let Some(ref mut child) = self.child {
            match child.try_wait() {
                Ok(None) => active = true,
                Ok(Some(exit)) => {
                    if !exit.success() {
                        let mut msg = String::new();
                        if let Some(mut se) = child.stderr.take() {
                            let _ = se.read_to_string(&mut msg);
                        }
                        self.last_error = Some(if msg.trim().is_empty() {
                            format!("Gravação interrompida (código {})", exit)
                        } else {
                            format!("Erro no FFmpeg: {}", msg.trim())
                        });
                    }
                    self.child = None;
                    if let Some(mut a) = self.audio_session.take() {
                        a.stop();
                    }
                    self.started_at = None;
                }
                Err(e) => {
                    self.last_error = Some(format!("Erro ao checar gravação: {e}"));
                    self.child = None;
                    if let Some(mut a) = self.audio_session.take() {
                        a.stop();
                    }
                    self.started_at = None;
                }
            }
        }
        RecordingStatus {
            is_recording: active,
            elapsed_secs: if active {
                self.started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0)
            } else {
                0
            },
            output_path: self
                .current_output
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            encoder_label: self.encoder.label.clone(),
            last_error: self.last_error.clone(),
        }
    }

    pub fn update_audio_volumes(&self, mic_volume: f32, system_volume: f32) {
        if let Some(ref a) = self.audio_session {
            a.set_volumes(mic_volume, system_volume);
        }
    }

    pub fn start(&mut self, cfg: RecordConfig) -> Result<RecordingStatus, String> {
        if self.status().is_recording {
            return Err("Já existe uma gravação em andamento.".to_string());
        }
        if !self.encoder.ffmpeg_found {
            return Err("FFmpeg não encontrado no PATH do sistema.".to_string());
        }

        let out_dir = cfg
            .output_dir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_videos_dir);
        fs::create_dir_all(&out_dir).map_err(|e| format!("Erro ao criar pasta: {e}"))?;

        let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
        let output_path = out_dir.join(format!("Gravacao_{timestamp}.mp4"));

        let effective_fps = if cfg.fps == 0 {
            cfg.monitor.refresh_hz.clamp(30, 360)
        } else {
            cfg.fps.clamp(24, 240)
        };
        let bitrate = cfg.bitrate_mbps.unwrap_or_else(|| match cfg.quality.as_str() {
            "fast" => 15,
            "ultra" => 50,
            _ => 28,
        });

        let has_audio = cfg.capture_system_audio
            || (cfg.capture_mic && cfg.mic_name.as_deref().map(|s| !s.is_empty()).unwrap_or(false));

        self.last_error = None;

        let start_audio = || -> Result<Option<AudioCaptureSession>, String> {
            if !has_audio {
                return Ok(None);
            }
            let seq = PIPE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let pipe_id = format!("{}_{}", std::process::id(), seq);
            let mic = if cfg.capture_mic {
                cfg.mic_name.clone()
            } else {
                None
            };
            let session = AudioCaptureSession::start(
                &pipe_id,
                mic,
                cfg.capture_system_audio,
                if cfg.capture_mic { cfg.mic_volume } else { 0.0 },
                if cfg.capture_system_audio {
                    cfg.system_volume
                } else {
                    0.0
                },
            )?;
            Ok(Some(session))
        };

        let mut audio_session = start_audio()?;

        // Try Desktop Duplication (ddagrab) first for adapter 0; fallback to gdigrab if needed
        let use_ddagrab = cfg.monitor.adapter_idx == 0;
        let mut child = self.spawn_ffmpeg(
            &cfg,
            &output_path,
            effective_fps,
            bitrate,
            audio_session.as_ref().map(|a| a.pipe_name.as_str()),
            use_ddagrab,
        )?;

        // Check quickly if ddagrab failed immediately (e.g. protected/remote desktop)
        std::thread::sleep(Duration::from_millis(450));
        if let Ok(Some(exit)) = child.try_wait() {
            if !exit.success() && use_ddagrab {
                let mut stderr_msg = String::new();
                if let Some(mut se) = child.stderr.take() {
                    let _ = se.read_to_string(&mut stderr_msg);
                }
                eprintln!("ddagrab fallback to gdigrab: {stderr_msg}");
                if let Some(mut old_audio) = audio_session.take() {
                    old_audio.stop();
                }
                audio_session = start_audio()?;
                child = self.spawn_ffmpeg(
                    &cfg,
                    &output_path,
                    effective_fps,
                    bitrate,
                    audio_session.as_ref().map(|a| a.pipe_name.as_str()),
                    false,
                )?;
                std::thread::sleep(Duration::from_millis(450));
                if let Ok(Some(exit2)) = child.try_wait() {
                    if !exit2.success() {
                        if let Some(mut a) = audio_session.take() {
                            a.stop();
                        }
                        let mut stderr_msg2 = String::new();
                        if let Some(mut se) = child.stderr.take() {
                            let _ = se.read_to_string(&mut stderr_msg2);
                        }
                        return Err(format!("Falha ao gravar (FFmpeg): {}", stderr_msg2.trim()));
                    }
                }
            } else if !exit.success() {
                if let Some(mut a) = audio_session.take() {
                    a.stop();
                }
                let mut stderr_msg = String::new();
                if let Some(mut se) = child.stderr.take() {
                    let _ = se.read_to_string(&mut stderr_msg);
                }
                return Err(format!("FFmpeg encerrou inesperadamente: {}", stderr_msg.trim()));
            }
        }

        self.child = Some(child);
        self.audio_session = audio_session;
        self.started_at = Some(Instant::now());
        self.current_output = Some(output_path);

        Ok(self.status())
    }

    fn spawn_ffmpeg(
        &self,
        cfg: &RecordConfig,
        output_path: &PathBuf,
        fps: u32,
        bitrate: u32,
        audio_pipe: Option<&str>,
        use_ddagrab: bool,
    ) -> Result<Child, String> {
        let mut args: Vec<String> = vec![
            "-hide_banner".into(),
            "-loglevel".into(),
            "warning".into(),
            "-y".into(),
        ];

        let is_unlimited = cfg.fps == 0;

        if use_ddagrab {
            // In unlimited/native mode (fps == 0), disable dup_frames so only real presented frames are encoded
            let dup_flag = if is_unlimited { 0 } else { 1 };
            args.extend([
                "-f".into(),
                "lavfi".into(),
                "-i".into(),
                format!(
                    "ddagrab=output_idx={}:framerate={}:dup_frames={}:draw_mouse=1",
                    cfg.monitor.output_idx, fps, dup_flag
                ),
            ]);
        } else {
            let even_w = (cfg.monitor.width / 2) * 2;
            let even_h = (cfg.monitor.height / 2) * 2;
            args.extend([
                "-f".into(),
                "gdigrab".into(),
                "-framerate".into(),
                fps.to_string(),
                "-offset_x".into(),
                cfg.monitor.x.to_string(),
                "-offset_y".into(),
                cfg.monitor.y.to_string(),
                "-video_size".into(),
                format!("{}x{}", even_w, even_h),
                "-draw_mouse".into(),
                "1".into(),
                "-i".into(),
                "desktop".into(),
            ]);
        }

        if let Some(pipe_name) = audio_pipe {
            args.extend([
                "-f".into(),
                "s16le".into(),
                "-ar".into(),
                "48000".into(),
                "-ac".into(),
                "2".into(),
                "-i".into(),
                pipe_name.into(),
            ]);
        }

        // Video filter chain:
        // For NVIDIA NVENC without CPU visual filters, keep 100% zero-copy D3D11 frames on GPU!
        let chosen_codec = cfg
            .codec
            .as_deref()
            .filter(|id| self.codecs.iter().any(|c| c.id == *id))
            .unwrap_or(&self.encoder.id);
        let is_software_cpu = chosen_codec == "libx264" || chosen_codec == "libx265";
        let is_nvenc = chosen_codec.ends_with("_nvenc");

        let active_filter = if cfg.apply_filter_to_recording {
            ffmpeg_filter_expr(&cfg.filter_id)
        } else {
            None
        };

        if use_ddagrab {
            if let Some(vf_expr) = active_filter {
                let target_fmt = if is_software_cpu { "yuv420p" } else { "nv12" };
                args.extend([
                    "-vf".into(),
                    format!("hwdownload,format=bgra,{vf_expr},format={target_fmt}"),
                ]);
            } else if is_nvenc {
                // Zero-copy GPU path: ddagrab D3D11 -> NVENC directly (no hwdownload, ~0% CPU)
            } else {
                let target_fmt = if is_software_cpu { "yuv420p" } else { "nv12" };
                args.extend([
                    "-vf".into(),
                    format!("hwdownload,format=bgra,format={target_fmt}"),
                ]);
            }
        } else {
            let mut chain = Vec::new();
            if let Some(vf_expr) = active_filter {
                chain.push(vf_expr.to_string());
            }
            chain.push("format=yuv420p".to_string());
            args.extend(["-vf".into(), chain.join(",")]);
        }

        // Encoder settings tuned for minimal game performance impact + crisp MP4 output
        let maxrate = (bitrate * 3) / 2;
        let bufsize = bitrate * 2;
        let high_fps = fps >= 100 || is_unlimited;
        let nvenc_preset = match (cfg.quality.as_str(), high_fps) {
            ("fast", _) => "p1",
            ("ultra", true) => "p4",
            ("ultra", false) => "p5",
            (_, true) => "p2",
            (_, false) => "p4",
        };
        match chosen_codec {
            "h264_nvenc" => {
                let cq = match cfg.quality.as_str() {
                    "fast" => "24",
                    "ultra" => "17",
                    _ => "20",
                };
                args.extend([
                    "-c:v".into(),
                    "h264_nvenc".into(),
                    "-preset".into(),
                    nvenc_preset.into(),
                    "-tune".into(),
                    "hq".into(),
                    "-rc".into(),
                    "vbr".into(),
                    "-cq".into(),
                    cq.into(),
                    "-b:v".into(),
                    format!("{bitrate}M"),
                    "-maxrate".into(),
                    format!("{maxrate}M"),
                    "-bufsize".into(),
                    format!("{bufsize}M"),
                    "-profile:v".into(),
                    "high".into(),
                ]);
            }
            "hevc_nvenc" => {
                let cq = match cfg.quality.as_str() {
                    "fast" => "25",
                    "ultra" => "18",
                    _ => "21",
                };
                args.extend([
                    "-c:v".into(),
                    "hevc_nvenc".into(),
                    "-preset".into(),
                    nvenc_preset.into(),
                    "-tune".into(),
                    "hq".into(),
                    "-rc".into(),
                    "vbr".into(),
                    "-cq".into(),
                    cq.into(),
                    "-b:v".into(),
                    format!("{bitrate}M"),
                    "-maxrate".into(),
                    format!("{maxrate}M"),
                    "-bufsize".into(),
                    format!("{bufsize}M"),
                    "-tag:v".into(),
                    "hvc1".into(),
                ]);
            }
            "av1_nvenc" => {
                let cq = match cfg.quality.as_str() {
                    "fast" => "27",
                    "ultra" => "18",
                    _ => "22",
                };
                args.extend([
                    "-c:v".into(),
                    "av1_nvenc".into(),
                    "-preset".into(),
                    nvenc_preset.into(),
                    "-tune".into(),
                    "hq".into(),
                    "-rc".into(),
                    "vbr".into(),
                    "-cq".into(),
                    cq.into(),
                    "-b:v".into(),
                    format!("{bitrate}M"),
                    "-maxrate".into(),
                    format!("{maxrate}M"),
                    "-bufsize".into(),
                    format!("{bufsize}M"),
                ]);
            }
            "h264_amf" | "hevc_amf" | "av1_amf" => {
                let quality_arg = match cfg.quality.as_str() {
                    "fast" => "speed",
                    "ultra" => "quality",
                    _ => "balanced",
                };
                args.extend([
                    "-c:v".into(),
                    chosen_codec.into(),
                    "-quality".into(),
                    quality_arg.into(),
                    "-b:v".into(),
                    format!("{bitrate}M"),
                    "-maxrate".into(),
                    format!("{maxrate}M"),
                    "-bufsize".into(),
                    format!("{bufsize}M"),
                ]);
                if chosen_codec == "hevc_amf" {
                    args.extend(["-tag:v".into(), "hvc1".into()]);
                }
            }
            "h264_qsv" | "hevc_qsv" | "av1_qsv" => {
                args.extend([
                    "-c:v".into(),
                    chosen_codec.into(),
                    "-preset".into(),
                    "veryfast".into(),
                    "-b:v".into(),
                    format!("{bitrate}M"),
                ]);
                if chosen_codec == "hevc_qsv" {
                    args.extend(["-tag:v".into(), "hvc1".into()]);
                }
            }
            "libx265" => {
                let crf = match cfg.quality.as_str() {
                    "fast" => "26",
                    "ultra" => "18",
                    _ => "22",
                };
                let preset = match cfg.quality.as_str() {
                    "fast" => "ultrafast",
                    "ultra" => "fast",
                    _ => "veryfast",
                };
                args.extend([
                    "-c:v".into(),
                    "libx265".into(),
                    "-preset".into(),
                    preset.into(),
                    "-crf".into(),
                    crf.into(),
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                    "-tag:v".into(),
                    "hvc1".into(),
                ]);
            }
            _ => {
                let crf = match cfg.quality.as_str() {
                    "fast" => "24",
                    "ultra" => "17",
                    _ => "20",
                };
                let preset = match cfg.quality.as_str() {
                    "fast" => "ultrafast",
                    "ultra" => "fast",
                    _ => "veryfast",
                };
                args.extend([
                    "-c:v".into(),
                    "libx264".into(),
                    "-preset".into(),
                    preset.into(),
                    "-crf".into(),
                    crf.into(),
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                ]);
            }
        }

        if audio_pipe.is_some() {
            args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
        }

        if is_unlimited {
            args.extend(["-fps_mode".into(), "vfr".into()]);
        }

        args.extend([
            "-g".into(),
            (fps * 2).to_string(),
            output_path.to_string_lossy().to_string(),
        ]);

        Command::new("ffmpeg")
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Falha ao iniciar FFmpeg: {e}"))
    }

    pub fn stop(&mut self) -> Result<CaptureResult, String> {
        let mut child = self
            .child
            .take()
            .ok_or_else(|| "Nenhuma gravação ativa.".to_string())?;

        // Tell FFmpeg to finalize MP4 cleanly via 'q'
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"q\n");
            let _ = stdin.flush();
        }

        // Stop audio pipe so FFmpeg hits EOF cleanly on audio stream as well
        if let Some(mut audio) = self.audio_session.take() {
            audio.stop();
        }

        let wait_start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if wait_start.elapsed() < Duration::from_secs(12) => {
                    std::thread::sleep(Duration::from_millis(80));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }

        let duration_secs = self
            .started_at
            .take()
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0);

        let path = self
            .current_output
            .take()
            .ok_or_else(|| "Caminho do arquivo não encontrado.".to_string())?;

        let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let size_mb = (size_bytes as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0;

        Ok(CaptureResult {
            path: path.to_string_lossy().to_string(),
            size_mb,
            duration_secs,
        })
    }
}

pub fn take_screenshot(
    monitor: &MonitorInfo,
    filter_id: &str,
    apply_filter: bool,
    output_dir: Option<&str>,
) -> Result<ScreenshotResult, String> {
    let dir = output_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_pictures_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Erro ao criar pasta de prints: {e}"))?;

    let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
    let path = dir.join(format!("Print_{timestamp}.png"));

    // Try fast ddagrab single-frame capture first (captures DX11/DX12 fullscreen & honors WDA_EXCLUDEFROMCAPTURE)
    if monitor.adapter_idx == 0 {
        let mut vf = "hwdownload,format=bgra".to_string();
        if apply_filter {
            if let Some(expr) = ffmpeg_filter_expr(filter_id) {
                vf.push(',');
                vf.push_str(expr);
            }
        }
        let status = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                &format!("ddagrab=output_idx={}:framerate=1:draw_mouse=0", monitor.output_idx),
                "-frames:v",
                "1",
                "-vf",
                &vf,
                &path.to_string_lossy(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status();

        if status.map(|s| s.success()).unwrap_or(false) && path.exists() {
            return Ok(ScreenshotResult {
                path: path.to_string_lossy().to_string(),
                width: monitor.width,
                height: monitor.height,
            });
        }
    }

    // Ultra-fast native Win32 BitBlt fallback (<15ms)
    capture_bitblt_png(monitor, &path)?;

    Ok(ScreenshotResult {
        path: path.to_string_lossy().to_string(),
        width: monitor.width,
        height: monitor.height,
    })
}

fn capture_bitblt_png(monitor: &MonitorInfo, path: &PathBuf) -> Result<(), String> {
    let w = monitor.width;
    let h = monitor.height;
    if w <= 0 || h <= 0 {
        return Err("Dimensões de monitor inválidas.".to_string());
    }

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err("Não foi possível acessar o DC da tela.".to_string());
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        let old = SelectObject(mem_dc, bmp);

        let blit_ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, monitor.x, monitor.y, SRCCOPY);

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
        if blit_ok.is_ok() {
            GetDIBits(
                mem_dc,
                bmp,
                0,
                h as u32,
                Some(bgra.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            );
        }

        SelectObject(mem_dc, old);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);

        if blit_ok.is_err() {
            return Err("Falha ao capturar tela via BitBlt.".to_string());
        }

        // Convert BGRA -> RGBA
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }

        let file = fs::File::create(path).map_err(|e| format!("Erro ao salvar PNG: {e}"))?;
        let ref mut writer = std::io::BufWriter::new(file);
        let mut encoder = png::Encoder::new(writer, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut png_writer = encoder
            .write_header()
            .map_err(|e| format!("Erro ao codificar PNG: {e}"))?;
        png_writer
            .write_image_data(&bgra)
            .map_err(|e| format!("Erro ao escrever PNG: {e}"))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_expressions_match_presets() {
        assert!(ffmpeg_filter_expr("none").is_none());
        assert!(ffmpeg_filter_expr("vivid").unwrap().contains("saturation="));
        assert!(ffmpeg_filter_expr("cinema").unwrap().contains("contrast="));
        assert!(ffmpeg_filter_expr("bw").unwrap().contains("hue=s=0"));
        assert!(ffmpeg_filter_expr("sepia").unwrap().contains("colorchannelmixer"));
    }

    #[test]
    fn encoder_detection_finds_ffmpeg() {
        let (codecs, found) = detect_available_codecs();
        assert!(found, "FFmpeg deve ser detectado no PATH");
        assert!(!codecs.is_empty());
        assert!(codecs.iter().all(|c| !c.id.is_empty() && !c.description.is_empty() && !c.impact.is_empty()));
    }
}
