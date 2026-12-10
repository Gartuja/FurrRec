export interface MonitorInfo {
  id: string;
  output_idx: number;
  adapter_idx: number;
  name: string;
  device_name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  refresh_hz: number;
  is_primary: boolean;
}

export interface AudioDeviceInfo {
  id: string;
  name: string;
  is_default: boolean;
}

export interface EncoderInfo {
  id: string;
  label: string;
  is_hardware: boolean;
  ffmpeg_found: boolean;
}

export interface CodecOption {
  id: string;
  name: string;
  tag: string;
  impact: string;
  description: string;
  is_hardware: boolean;
  recommended: boolean;
}

export interface SystemStats {
  cpu_name: string;
  cpu_usage: number;
  cpu_freq_ghz: number;
  cpu_temp_c: number | null;
  ram_used_gb: number;
  ram_total_gb: number;
  ram_percent: number;
  gpu_name: string;
  gpu_usage: number | null;
  gpu_temp_c: number | null;
  gpu_vram_used_gb: number | null;
  gpu_vram_total_gb: number | null;
  gpu_clock_mhz: number | null;
  gpu_power_w: number | null;
  gpu_fan_percent: number | null;
  net_down_kbps: number;
  net_up_kbps: number;
}

export interface RecordingStatus {
  is_recording: boolean;
  elapsed_secs: number;
  output_path: string | null;
  encoder_label: string;
  last_error?: string | null;
}

export interface CaptureResult {
  path: string;
  size_mb: number;
  duration_secs: number;
}

export interface ScreenshotResult {
  path: string;
  width: number;
  height: number;
}

export interface HudMetricsFilter {
  cpu_usage: boolean;
  cpu_temp: boolean;
  cpu_freq: boolean;
  gpu_usage: boolean;
  gpu_temp: boolean;
  gpu_vram: boolean;
  gpu_clock: boolean;
  gpu_power: boolean;
  ram: boolean;
  network: boolean;
}

export interface SharedOverlayState {
  webcam_enabled: boolean;
  webcam_device_id: string;
  webcam_shape: "rounded" | "circle" | "square";
  webcam_mirror: boolean;
  webcam_border: boolean;
  webcam_border_color: string;
  webcam_click_through: boolean;
  webcam_size: "sm" | "md" | "lg";
  filter_enabled: boolean;
  filter_id: string;
  filter_intensity: number;
  hud_enabled: boolean;
  hud_click_through: boolean;
  hud_opacity: number;
  hud_compact: boolean;
  hud_exclude_from_capture: boolean;
  hud_metrics: HudMetricsFilter;
}

export interface DefaultFolders {
  videos: string;
  pictures: string;
}
