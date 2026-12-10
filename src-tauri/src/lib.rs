mod audio;
mod monitors;
mod recorder;
mod telemetry;

use audio::{list_microphones, AudioDeviceInfo};
use monitors::{list_monitors, MonitorInfo};
use recorder::{
    default_pictures_dir, default_videos_dir, take_screenshot as capture_screenshot,
    CaptureResult, CodecOption, EncoderInfo, RecordConfig, RecorderManager, RecordingStatus,
    ScreenshotResult,
};
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static TOAST_SEQ: AtomicU64 = AtomicU64::new(1);
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use telemetry::{SystemStats, TelemetryCollector};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowDisplayAffinity, WINDOW_DISPLAY_AFFINITY,
};

const WDA_NONE: WINDOW_DISPLAY_AFFINITY = WINDOW_DISPLAY_AFFINITY(0x00000000);
const WDA_EXCLUDEFROMCAPTURE: WINDOW_DISPLAY_AFFINITY = WINDOW_DISPLAY_AFFINITY(0x00000011);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudMetricsFilter {
    pub cpu_usage: bool,
    pub cpu_temp: bool,
    pub cpu_freq: bool,
    pub gpu_usage: bool,
    pub gpu_temp: bool,
    pub gpu_vram: bool,
    pub gpu_clock: bool,
    pub gpu_power: bool,
    pub ram: bool,
    pub network: bool,
}

impl Default for HudMetricsFilter {
    fn default() -> Self {
        Self {
            cpu_usage: true,
            cpu_temp: true,
            cpu_freq: false,
            gpu_usage: true,
            gpu_temp: true,
            gpu_vram: true,
            gpu_clock: false,
            gpu_power: false,
            ram: true,
            network: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedOverlayState {
    pub webcam_enabled: bool,
    pub webcam_device_id: String,
    pub webcam_shape: String, // "rounded" | "circle" | "square"
    pub webcam_mirror: bool,
    pub webcam_border: bool,
    pub webcam_border_color: String,
    pub webcam_click_through: bool,
    pub webcam_size: String, // "sm" | "md" | "lg"
    pub filter_enabled: bool,
    pub filter_id: String,
    pub filter_intensity: f32,
    pub hud_enabled: bool,
    pub hud_click_through: bool,
    pub hud_opacity: f32,
    pub hud_compact: bool,
    pub hud_exclude_from_capture: bool,
    pub hud_metrics: HudMetricsFilter,
}

impl Default for SharedOverlayState {
    fn default() -> Self {
        Self {
            webcam_enabled: false,
            webcam_device_id: String::new(),
            webcam_shape: "rounded".to_string(),
            webcam_mirror: true,
            webcam_border: true,
            webcam_border_color: "#10e8aa".to_string(),
            webcam_click_through: false,
            webcam_size: "md".to_string(),
            filter_enabled: false,
            filter_id: "none".to_string(),
            filter_intensity: 100.0,
            hud_enabled: false,
            hud_click_through: false,
            hud_opacity: 0.86,
            hud_compact: false,
            hud_exclude_from_capture: false,
            hud_metrics: HudMetricsFilter::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DefaultFolders {
    pub videos: String,
    pub pictures: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToastPayload {
    pub kind: String, // "start" | "stop"
    pub seq: u64,
}

pub struct AppState {
    pub telemetry: Arc<Mutex<TelemetryCollector>>,
    pub recorder: Arc<Mutex<RecorderManager>>,
    pub shared: Mutex<SharedOverlayState>,
    pub last_record_monitor: Mutex<Option<MonitorInfo>>,
}

fn show_recording_toast(app: &AppHandle, kind: &str, monitor: Option<&MonitorInfo>) {
    let seq = TOAST_SEQ.fetch_add(1, Ordering::Relaxed);
    if let Some(win) = app.get_webview_window("toast") {
        let _ = win.set_ignore_cursor_events(true);

        let scale = win.scale_factor().unwrap_or(1.0);
        let toast_w = (356.0 * scale).round() as i32;
        let margin = (18.0 * scale).round() as i32;

        if let Some(mon) = monitor {
            let px = mon.x + mon.width - toast_w - margin;
            let py = mon.y + margin;
            let _ = win.set_position(tauri::PhysicalPosition::new(px, py));
        } else if let Ok(Some(pm)) = win.primary_monitor() {
            let pos = pm.position();
            let size = pm.size();
            let px = pos.x + size.width as i32 - toast_w - margin;
            let py = pos.y + margin;
            let _ = win.set_position(tauri::PhysicalPosition::new(px, py));
        }

        let _ = app.emit_to(
            "toast",
            "toast://show",
            ToastPayload {
                kind: kind.to_string(),
                seq,
            },
        );
        let _ = win.show();

        let app_handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(3100));
            if TOAST_SEQ.load(Ordering::Relaxed) == seq + 1 {
                if let Some(w) = app_handle.get_webview_window("toast") {
                    let _ = w.hide();
                }
            }
        });
    }
}

#[tauri::command]
async fn get_monitors() -> Result<Vec<MonitorInfo>, String> {
    tauri::async_runtime::spawn_blocking(list_monitors)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_microphones() -> Result<Vec<AudioDeviceInfo>, String> {
    tauri::async_runtime::spawn_blocking(list_microphones)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_encoder_info(state: State<AppState>) -> EncoderInfo {
    let guard = state.recorder.lock().unwrap_or_else(|e| e.into_inner());
    guard.encoder.clone()
}

#[tauri::command]
fn get_codecs(state: State<AppState>) -> Vec<CodecOption> {
    let guard = state.recorder.lock().unwrap_or_else(|e| e.into_inner());
    guard.codecs.clone()
}

#[tauri::command]
async fn get_system_stats(state: State<'_, AppState>) -> Result<SystemStats, String> {
    let tel = Arc::clone(&state.telemetry);
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = tel.lock().unwrap_or_else(|e| e.into_inner());
        guard.sample()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    config: RecordConfig,
) -> Result<RecordingStatus, String> {
    let monitor_copy = config.monitor.clone();
    let rec = Arc::clone(&state.recorder);
    let status = tauri::async_runtime::spawn_blocking(move || {
        let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
        guard.start(config)
    })
    .await
    .map_err(|e| e.to_string())??;

    {
        let mut m_guard = state
            .last_record_monitor
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *m_guard = Some(monitor_copy.clone());
    }
    show_recording_toast(&app, "start", Some(&monitor_copy));
    Ok(status)
}

#[tauri::command]
async fn stop_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CaptureResult, String> {
    let mon = state
        .last_record_monitor
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    show_recording_toast(&app, "stop", mon.as_ref());

    let rec = Arc::clone(&state.recorder);
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
        guard.stop()
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_recording_status(state: State<AppState>) -> RecordingStatus {
    let mut guard = state.recorder.lock().unwrap_or_else(|e| e.into_inner());
    guard.status()
}

#[tauri::command]
fn update_audio_volumes(state: State<AppState>, mic_volume: f32, system_volume: f32) {
    let guard = state.recorder.lock().unwrap_or_else(|e| e.into_inner());
    guard.update_audio_volumes(mic_volume, system_volume);
}

#[tauri::command]
async fn take_screenshot(
    monitor: MonitorInfo,
    filter_id: String,
    apply_filter: bool,
    output_dir: Option<String>,
) -> Result<ScreenshotResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        capture_screenshot(&monitor, &filter_id, apply_filter, output_dir.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn get_default_folders() -> DefaultFolders {
    DefaultFolders {
        videos: default_videos_dir().to_string_lossy().to_string(),
        pictures: default_pictures_dir().to_string_lossy().to_string(),
    }
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if p.is_file() {
        Command::new("explorer.exe")
            .args(["/select,", &path])
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| format!("Erro ao abrir Explorer: {e}"))?;
    } else {
        let dir = if p.exists() {
            path
        } else {
            default_videos_dir().to_string_lossy().to_string()
        };
        Command::new("explorer.exe")
            .arg(&dir)
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| format!("Erro ao abrir pasta: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn set_window_visibility(app: AppHandle, label: String, visible: bool) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(&label) {
        if visible {
            win.show().map_err(|e| e.to_string())?;
            if label == "main" {
                let _ = win.set_focus();
            }
        } else {
            win.hide().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
fn set_window_click_through(app: AppHandle, label: String, ignore: bool) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(&label) {
        win.set_ignore_cursor_events(ignore)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn set_exclude_from_capture(app: AppHandle, label: String, exclude: bool) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(&label) {
        let hwnd = win.hwnd().map_err(|e| e.to_string())?;
        let affinity = if exclude {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        unsafe {
            SetWindowDisplayAffinity(HWND(hwnd.0), affinity).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
fn set_webcam_size(app: AppHandle, size: String) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("webcam") {
        let (w, h) = match size.as_str() {
            "sm" => (240.0, 160.0),
            "lg" => (420.0, 275.0),
            _ => (320.0, 210.0),
        };
        win.set_size(tauri::Size::Logical(tauri::LogicalSize::new(w, h)))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn open_main_tab(app: AppHandle, tab: String) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        win.show().map_err(|e| e.to_string())?;
        let _ = win.set_focus();
    }
    let _ = app.emit("ui://set-tab", tab);
    Ok(())
}

#[tauri::command]
fn minimize_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        win.minimize().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn quit_app(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let rec = Arc::clone(&state.recorder);
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let mut guard = rec.lock().unwrap_or_else(|e| e.into_inner());
        if guard.status().is_recording {
            let _ = guard.stop();
        }
    })
    .await;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn get_app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("URL inválida.".to_string());
    }
    Command::new("cmd")
        .args(["/C", "start", "", &url])
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|e| format!("Erro ao abrir navegador: {e}"))?;
    Ok(())
}

#[tauri::command]
fn get_shared_state(state: State<AppState>) -> SharedOverlayState {
    state
        .shared
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[tauri::command]
fn update_shared_state(app: AppHandle, state: State<AppState>, next: SharedOverlayState) {
    {
        let mut guard = state.shared.lock().unwrap_or_else(|e| e.into_inner());
        *guard = next.clone();
    }
    let _ = app.emit("state://sync", next);
}

fn toggle_main_overlay(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let is_vis = win.is_visible().unwrap_or(false);
        let is_min = win.is_minimized().unwrap_or(false);
        if is_vis && !is_min {
            let _ = win.hide();
        } else {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Ensure Per-Monitor V2 DPI awareness before any window/WebView2 creation
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }

    // Initialize hardware telemetry & recorder on worker threads so COM MTA never touches Tauri's STA main thread
    let telemetry = std::thread::spawn(TelemetryCollector::new)
        .join()
        .expect("falha ao inicializar telemetria");
    let recorder = std::thread::spawn(RecorderManager::new)
        .join()
        .expect("falha ao inicializar gravador");

    let app_state = AppState {
        telemetry: Arc::new(Mutex::new(telemetry)),
        recorder: Arc::new(Mutex::new(recorder)),
        shared: Mutex::new(SharedOverlayState::default()),
        last_record_monitor: Mutex::new(None),
    };

    tauri::Builder::default()
        .manage(app_state)
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if shortcut.matches(Modifiers::ALT, Code::KeyG) {
                        toggle_main_overlay(app);
                    } else if shortcut.matches(Modifiers::ALT, Code::F9) {
                        let _ = app.emit("hotkey://record", ());
                    } else if shortcut.matches(Modifiers::ALT, Code::F10) {
                        let _ = app.emit("hotkey://screenshot", ());
                    } else if shortcut.matches(Modifiers::ALT, Code::F8) {
                        let _ = app.emit("hotkey://hud", ());
                    } else if shortcut.matches(Modifiers::ALT, Code::F11) {
                        let _ = app.emit("hotkey://webcam", ());
                    }
                })
                .build(),
        )
        .setup(|app| {
            // Register global hotkeys safely (Alt + key so games & NVIDIA Alt+Z don't conflict)
            let gs = app.global_shortcut();
            let shortcuts = [
                Shortcut::new(Some(Modifiers::ALT), Code::KeyG),
                Shortcut::new(Some(Modifiers::ALT), Code::F9),
                Shortcut::new(Some(Modifiers::ALT), Code::F10),
                Shortcut::new(Some(Modifiers::ALT), Code::F8),
                Shortcut::new(Some(Modifiers::ALT), Code::F11),
            ];
            for sc in shortcuts {
                if let Err(e) = gs.register(sc) {
                    eprintln!("Aviso: atalho {:?} não pôde ser registrado: {}", sc, e);
                }
            }

            // Build System Tray
            let toggle_item = MenuItem::with_id(
                app,
                "toggle_overlay",
                "Abrir / Ocultar Overlay (Alt+G)",
                true,
                None::<&str>,
            )?;
            let record_item = MenuItem::with_id(
                app,
                "toggle_record",
                "Gravar / Parar (Alt+F9)",
                true,
                None::<&str>,
            )?;
            let print_item =
                MenuItem::with_id(app, "take_print", "Tirar Print (Alt+F10)", true, None::<&str>)?;
            let webcam_item = MenuItem::with_id(
                app,
                "toggle_webcam",
                "Alternar Webcam (Alt+F11)",
                true,
                None::<&str>,
            )?;
            let hud_item = MenuItem::with_id(
                app,
                "toggle_hud",
                "Alternar Monitor HUD (Alt+F8)",
                true,
                None::<&str>,
            )?;
            let quit_item = MenuItem::with_id(app, "quit", "Sair do FurrRec", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[
                    &toggle_item,
                    &record_item,
                    &print_item,
                    &webcam_item,
                    &hud_item,
                    &quit_item,
                ],
            )?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("FurrRec — Alt+G para abrir")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "toggle_overlay" => toggle_main_overlay(app),
                    "toggle_record" => {
                        let _ = app.emit("hotkey://record", ());
                    }
                    "take_print" => {
                        let _ = app.emit("hotkey://screenshot", ());
                    }
                    "toggle_webcam" => {
                        let _ = app.emit("hotkey://webcam", ());
                    }
                    "toggle_hud" => {
                        let _ = app.emit("hotkey://hud", ());
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_main_overlay(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            tray_builder.build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_monitors,
            get_microphones,
            get_encoder_info,
            get_codecs,
            get_system_stats,
            start_recording,
            stop_recording,
            get_recording_status,
            update_audio_volumes,
            take_screenshot,
            get_default_folders,
            open_folder,
            set_window_visibility,
            set_window_click_through,
            set_exclude_from_capture,
            set_webcam_size,
            open_main_tab,
            minimize_main_window,
            quit_app,
            get_app_version,
            open_url,
            get_shared_state,
            update_shared_state,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao executar FurrRec");
}
