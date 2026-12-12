import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  Camera,
  Circle,
  Cpu,
  Download,
  Eye,
  EyeOff,
  FolderOpen,
  HardDrive,
  Mic,
  MicOff,
  Minus,
  Monitor,
  RefreshCw,
  Sliders,
  Sparkles,
  Square,
  Thermometer,
  Video,
  Volume2,
  X,
  Zap,
} from "lucide-react";
import {
  AudioDeviceInfo,
  CaptureResult,
  CodecOption,
  DefaultFolders,
  EncoderInfo,
  HudMetricsFilter,
  MonitorInfo,
  RecordingStatus,
  ScreenshotResult,
  SharedOverlayState,
  SystemStats,
} from "../types";
import { VIDEO_FILTERS, resolveCssFilter } from "../filters";
import furrrecIcon from "../assets/furrrec-icon.png";

type TabId = "capture" | "webcam" | "filters" | "stats";

interface ToastMsg {
  kind: "ok" | "error";
  text: string;
  filePath?: string;
  url?: string;
}

function compareSemver(remote: string, local: string): number {
  const clean = (v: string) => v.replace(/^v/i, "").split(".").map((n) => parseInt(n, 10) || 0);
  const a = clean(remote);
  const b = clean(local);
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const diff = (a[i] || 0) - (b[i] || 0);
    if (diff !== 0) return diff;
  }
  return 0;
}

const BORDER_COLORS = [
  "#10e8aa",
  "#38bdf8",
  "#a855f7",
  "#ef4444",
  "#f97316",
  "#eab308",
  "#ec4899",
  "#ffffff",
];

const DEFAULT_SHARED: SharedOverlayState = {
  webcam_enabled: false,
  webcam_device_id: "",
  webcam_shape: "rounded",
  webcam_mirror: true,
  webcam_border: true,
  webcam_border_color: "#10e8aa",
  webcam_click_through: false,
  webcam_size: "md",
  filter_enabled: false,
  filter_id: "none",
  filter_intensity: 100,
  hud_enabled: false,
  hud_click_through: false,
  hud_opacity: 0.86,
  hud_compact: false,
  hud_exclude_from_capture: false,
  hud_metrics: {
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
  },
};

function formatTime(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function Switch({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (val: boolean) => void;
}) {
  return (
    <button
      type="button"
      className={`switch ${checked ? "on" : ""}`}
      onClick={() => onChange(!checked)}
      aria-pressed={checked}
    >
      <span className="switch-knob" />
    </button>
  );
}

export function OverlayApp() {
  const [tab, setTab] = useState<TabId>("capture");
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [selectedMonitorId, setSelectedMonitorId] = useState<string>("");
  const [microphones, setMicrophones] = useState<AudioDeviceInfo[]>([]);
  const [selectedMic, setSelectedMic] = useState<string>("");
  const [captureMic, setCaptureMic] = useState<boolean>(true);
  const [captureSystemAudio, setCaptureSystemAudio] = useState<boolean>(true);
  const [micVolume, setMicVolume] = useState<number>(1.0);
  const [systemVolume, setSystemVolume] = useState<number>(0.85);

  const [fps, setFps] = useState<number>(0); // 0 = Sem limite (taxa real da tela)
  const [quality, setQuality] = useState<"fast" | "high" | "ultra">("high");
  const [applyFilterToCapture, setApplyFilterToCapture] = useState<boolean>(false);
  const [excludePanelFromCapture, setExcludePanelFromCapture] = useState<boolean>(false);

  const [encoder, setEncoder] = useState<EncoderInfo | null>(null);
  const [codecs, setCodecs] = useState<CodecOption[]>([]);
  const [selectedCodec, setSelectedCodec] = useState<string>("");
  const [folders, setFolders] = useState<DefaultFolders | null>(null);
  const [recStatus, setRecStatus] = useState<RecordingStatus>({
    is_recording: false,
    elapsed_secs: 0,
    output_path: null,
    encoder_label: "Detectando...",
  });
  const [busyRecord, setBusyRecord] = useState<boolean>(false);
  const [busyPrint, setBusyPrint] = useState<boolean>(false);
  const [checkingUpdate, setCheckingUpdate] = useState<boolean>(false);
  const [appVersion, setAppVersion] = useState<string>("1.1.0");
  const [confirmClose, setConfirmClose] = useState<boolean>(false);
  const [toast, setToast] = useState<ToastMsg | null>(null);

  const [shared, setShared] = useState<SharedOverlayState>(DEFAULT_SHARED);
  const [webcams, setWebcams] = useState<MediaDeviceInfo[]>([]);
  const previewVideoRef = useRef<HTMLVideoElement | null>(null);
  const previewStreamRef = useRef<MediaStream | null>(null);
  const [stats, setStats] = useState<SystemStats | null>(null);

  const syncShared = useCallback((updater: (prev: SharedOverlayState) => SharedOverlayState) => {
    setShared((prev) => {
      const next = updater(prev);
      invoke("update_shared_state", { next }).catch(console.error);
      return next;
    });
  }, []);

  const refreshHardware = useCallback(async () => {
    try {
      const [mons, mics, enc, codecList, flds, sh, ver] = await Promise.all([
        invoke<MonitorInfo[]>("get_monitors"),
        invoke<AudioDeviceInfo[]>("get_microphones"),
        invoke<EncoderInfo>("get_encoder_info"),
        invoke<CodecOption[]>("get_codecs"),
        invoke<DefaultFolders>("get_default_folders"),
        invoke<SharedOverlayState>("get_shared_state"),
        invoke<string>("get_app_version"),
      ]);
      setMonitors(mons);
      if (mons.length > 0) {
        setSelectedMonitorId((cur) => {
          if (cur && mons.some((m) => m.id === cur)) return cur;
          return (mons.find((m) => m.is_primary) || mons[0]).id;
        });
      }
      setMicrophones(mics);
      if (mics.length > 0) {
        setSelectedMic((cur) => {
          if (cur && mics.some((m) => m.name === cur)) return cur;
          return (mics.find((m) => m.is_default) || mics[0]).name;
        });
      }
      setEncoder(enc);
      setCodecs(codecList);
      if (codecList.length > 0) {
        setSelectedCodec((cur) => {
          if (cur && codecList.some((c) => c.id === cur)) return cur;
          return (codecList.find((c) => c.recommended) || codecList[0]).id;
        });
      }
      setFolders(flds);
      setShared(sh);
      setAppVersion(ver);
    } catch (e) {
      console.error(e);
    }
  }, []);

  const refreshWebcams = useCallback(async (requestPermission = false) => {
    try {
      let devs = await navigator.mediaDevices.enumerateDevices();
      let cams = devs.filter((d) => d.kind === "videoinput");
      if (requestPermission && cams.length > 0 && cams.every((c) => !c.label)) {
        try {
          const temp = await navigator.mediaDevices.getUserMedia({ video: true, audio: false });
          temp.getTracks().forEach((t) => t.stop());
          devs = await navigator.mediaDevices.enumerateDevices();
          cams = devs.filter((d) => d.kind === "videoinput");
        } catch {
          // Permission declined or camera busy
        }
      }
      setWebcams(cams);
      if (cams.length > 0) {
        syncShared((prev) =>
          prev.webcam_device_id && cams.some((c) => c.deviceId === prev.webcam_device_id)
            ? prev
            : { ...prev, webcam_device_id: cams[0].deviceId }
        );
      }
    } catch (e) {
      console.error(e);
    }
  }, [syncShared]);

  useEffect(() => {
    refreshHardware();
    refreshWebcams(false);
  }, [refreshHardware, refreshWebcams]);

  // Poll recording timer ONLY when recording AND main window is visible
  useEffect(() => {
    if (!recStatus.is_recording) return;
    const poll = () => {
      if (document.visibilityState !== "visible") return;
      invoke<RecordingStatus>("get_recording_status")
        .then((st) => {
          setRecStatus(st);
          if (!st.is_recording && st.last_error) {
            setToast({ kind: "error", text: st.last_error });
          }
        })
        .catch(console.error);
    };
    const id = setInterval(poll, 1000);
    document.addEventListener("visibilitychange", poll);
    return () => {
      clearInterval(id);
      document.removeEventListener("visibilitychange", poll);
    };
  }, [recStatus.is_recording]);

  // Live audio volume adjustment while recording
  useEffect(() => {
    if (!recStatus.is_recording) return;
    invoke("update_audio_volumes", {
      micVolume: captureMic ? micVolume : 0,
      systemVolume: captureSystemAudio ? systemVolume : 0,
    }).catch(console.error);
  }, [recStatus.is_recording, captureMic, captureSystemAudio, micVolume, systemVolume]);

  // Poll system stats ONLY while on Desempenho tab and visible (0% idle CPU during gameplay)
  useEffect(() => {
    if (tab !== "stats") return;
    let active = true;
    const poll = () => {
      if (document.visibilityState !== "visible") return;
      invoke<SystemStats>("get_system_stats")
        .then((s) => {
          if (active) setStats(s);
        })
        .catch(console.error);
    };
    poll();
    const timer = setInterval(poll, 1000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [tab]);

  // Webcam preview inside the Webcam/Filters tabs
  useEffect(() => {
    let cancelled = false;
    const stopPreview = () => {
      if (previewStreamRef.current) {
        previewStreamRef.current.getTracks().forEach((t) => t.stop());
        previewStreamRef.current = null;
      }
      if (previewVideoRef.current) {
        previewVideoRef.current.srcObject = null;
      }
    };

    if (tab !== "webcam" && tab !== "filters") {
      stopPreview();
      return;
    }

    const startPreview = async () => {
      try {
        stopPreview();
        const stream = await navigator.mediaDevices.getUserMedia({
          audio: false,
          video: shared.webcam_device_id
            ? { deviceId: { exact: shared.webcam_device_id }, width: { ideal: 640 }, height: { ideal: 360 } }
            : { width: { ideal: 640 }, height: { ideal: 360 } },
        });
        if (cancelled) {
          stream.getTracks().forEach((t) => t.stop());
          return;
        }
        previewStreamRef.current = stream;
        if (previewVideoRef.current) {
          previewVideoRef.current.srcObject = stream;
        }
      } catch {
        // Camera might already be open or unavailable
      }
    };

    startPreview();
    return () => {
      cancelled = true;
      stopPreview();
    };
  }, [tab, shared.webcam_device_id]);

  const currentMonitor =
    monitors.find((m) => m.id === selectedMonitorId) || monitors[0] || null;

  const handleToggleRecord = useCallback(async () => {
    if (busyRecord) return;
    setBusyRecord(true);
    try {
      if (recStatus.is_recording) {
        const res = await invoke<CaptureResult>("stop_recording");
        setRecStatus((prev) => ({ ...prev, is_recording: false, elapsed_secs: 0 }));
        setToast({
          kind: "ok",
          text: `Vídeo MP4 salvo (${res.duration_secs}s • ${res.size_mb} MB)`,
          filePath: res.path,
        });
      } else {
        if (!currentMonitor) {
          setToast({ kind: "error", text: "Nenhum monitor detectado para gravar." });
          return;
        }
        const status = await invoke<RecordingStatus>("start_recording", {
          config: {
            monitor: currentMonitor,
            fps,
            quality,
            codec: selectedCodec || null,
            bitrate_mbps: null,
            mic_name: selectedMic || null,
            capture_mic: captureMic,
            capture_system_audio: captureSystemAudio,
            mic_volume: micVolume,
            system_volume: systemVolume,
            filter_id: shared.filter_enabled ? shared.filter_id : "none",
            apply_filter_to_recording: applyFilterToCapture && shared.filter_enabled,
            output_dir: folders?.videos ?? null,
          },
        });
        setRecStatus(status);
        setToast(null);
      }
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    } finally {
      setBusyRecord(false);
    }
  }, [
    busyRecord,
    recStatus.is_recording,
    currentMonitor,
    fps,
    quality,
    selectedCodec,
    selectedMic,
    captureMic,
    captureSystemAudio,
    micVolume,
    systemVolume,
    shared.filter_enabled,
    shared.filter_id,
    applyFilterToCapture,
    folders?.videos,
  ]);

  const handleScreenshot = useCallback(async () => {
    if (busyPrint || !currentMonitor) return;
    setBusyPrint(true);
    try {
      const res = await invoke<ScreenshotResult>("take_screenshot", {
        monitor: currentMonitor,
        filterId: shared.filter_enabled ? shared.filter_id : "none",
        applyFilter: applyFilterToCapture && shared.filter_enabled,
        outputDir: folders?.pictures ?? null,
      });
      setToast({
        kind: "ok",
        text: `Print capturado (${res.width}x${res.height})`,
        filePath: res.path,
      });
    } catch (err) {
      setToast({ kind: "error", text: String(err) });
    } finally {
      setBusyPrint(false);
    }
  }, [
    busyPrint,
    currentMonitor,
    shared.filter_enabled,
    shared.filter_id,
    applyFilterToCapture,
    folders?.pictures,
  ]);

  const toggleWebcamWindow = useCallback(
    async (enable?: boolean) => {
      const target = enable ?? !shared.webcam_enabled;
      syncShared((prev) => ({ ...prev, webcam_enabled: target }));
      await invoke("set_window_visibility", { label: "webcam", visible: target }).catch(
        console.error
      );
    },
    [shared.webcam_enabled, syncShared]
  );

  const toggleHudWindow = useCallback(
    async (enable?: boolean) => {
      const target = enable ?? !shared.hud_enabled;
      syncShared((prev) => ({ ...prev, hud_enabled: target }));
      await invoke("set_window_visibility", { label: "hud", visible: target }).catch(
        console.error
      );
    },
    [shared.hud_enabled, syncShared]
  );

  // Global hotkey bindings via refs so F8/F9/F10/F11 always use latest state
  const actionsRef = useRef({
    handleToggleRecord,
    handleScreenshot,
    toggleWebcamWindow,
    toggleHudWindow,
  });
  actionsRef.current = {
    handleToggleRecord,
    handleScreenshot,
    toggleWebcamWindow,
    toggleHudWindow,
  };

  useEffect(() => {
    const u1 = listen("hotkey://record", () => actionsRef.current.handleToggleRecord());
    const u2 = listen("hotkey://screenshot", () => actionsRef.current.handleScreenshot());
    const u3 = listen("hotkey://webcam", () => actionsRef.current.toggleWebcamWindow());
    const u4 = listen("hotkey://hud", () => actionsRef.current.toggleHudWindow());
    const u5 = listen<SharedOverlayState>("state://sync", (ev) => {
      setShared(ev.payload);
    });
    const u6 = listen<TabId>("ui://set-tab", (ev) => {
      setTab(ev.payload);
    });
    return () => {
      u1.then((f) => f());
      u2.then((f) => f());
      u3.then((f) => f());
      u4.then((f) => f());
      u5.then((f) => f());
      u6.then((f) => f());
    };
  }, []);

  const handleCheckUpdates = async () => {
    if (checkingUpdate) return;
    setCheckingUpdate(true);
    try {
      const res = await fetch("https://api.github.com/repos/Gartuja/FurrRec/releases/latest", {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (res.status === 404) {
        setToast({
          kind: "ok",
          text: `Você está na versão v${appVersion}. Nenhuma release publicada ainda.`,
          url: "https://github.com/Gartuja/FurrRec/releases",
        });
        return;
      }
      if (!res.ok) {
        throw new Error(`HTTP ${res.status}`);
      }
      const data = (await res.json()) as { tag_name?: string; html_url?: string };
      const latest = data.tag_name || `v${appVersion}`;
      if (compareSemver(latest, appVersion) > 0) {
        setToast({
          kind: "ok",
          text: `Nova atualização disponível: ${latest} (atual: v${appVersion})`,
          url: data.html_url || "https://github.com/Gartuja/FurrRec/releases/latest",
        });
      } else {
        setToast({
          kind: "ok",
          text: `FurrRec v${appVersion} já está na versão mais recente.`,
        });
      }
    } catch {
      setToast({
        kind: "error",
        text: "Não foi possível buscar atualizações no GitHub.",
        url: "https://github.com/Gartuja/FurrRec/releases",
      });
    } finally {
      setCheckingUpdate(false);
    }
  };

  const toggleMetric = (key: keyof HudMetricsFilter) => {
    syncShared((prev) => ({
      ...prev,
      hud_metrics: { ...prev.hud_metrics, [key]: !prev.hud_metrics[key] },
    }));
  };

  const previewCssFilter = resolveCssFilter(
    shared.filter_enabled,
    shared.filter_id,
    shared.filter_intensity
  );

  const webcamBorderColor = shared.webcam_border_color || "#10e8aa";
  const webcamBorderStyle = shared.webcam_border
    ? {
        border: `2px solid ${webcamBorderColor}`,
        boxShadow: `0 10px 28px rgba(0, 0, 0, 0.6), 0 0 18px ${webcamBorderColor}55`,
      }
    : undefined;

  const activeCodecObj = codecs.find((c) => c.id === selectedCodec) || codecs[0] || null;

  return (
    <div className="overlay-shell" onContextMenu={(e) => e.preventDefault()}>
      {/* TOP BAR (Draggable) */}
      <header className="topbar" data-tauri-drag-region>
        <div className="brand" data-tauri-drag-region>
          <img
            src={furrrecIcon}
            alt="FurrRec"
            className="brand-icon"
            data-tauri-drag-region
          />
          <span className="brand-title" data-tauri-drag-region>
            FurrRec
          </span>
          <span className="badge badge-accent">
            {activeCodecObj ? activeCodecObj.name.split(" (")[0] : encoder?.label ?? "MP4"}
          </span>
          <span className="badge">Alt+G</span>
          {recStatus.is_recording && (
            <span className="badge badge-rec">
              ● REC {formatTime(recStatus.elapsed_secs)}
            </span>
          )}
        </div>

        <div className="quick-actions">
          <button
            type="button"
            className={`btn ${recStatus.is_recording ? "btn-recording" : "btn-record"}`}
            onClick={handleToggleRecord}
            disabled={busyRecord}
          >
            {recStatus.is_recording ? <Square size={14} /> : <Circle size={14} />}
            {recStatus.is_recording ? "Parar" : "Gravar"}
            <span className="kbd">Alt+F9</span>
          </button>

          <button
            type="button"
            className="btn"
            onClick={handleScreenshot}
            disabled={busyPrint}
          >
            <Camera size={14} />
            Print
            <span className="kbd">Alt+F10</span>
          </button>

          <button
            type="button"
            className={`btn ${shared.webcam_enabled ? "btn-active" : ""}`}
            onClick={() => toggleWebcamWindow()}
            title="Janela flutuante da webcam sobre o game"
          >
            <Video size={14} />
            Webcam
            <span className="kbd">Alt+F11</span>
          </button>

          <button
            type="button"
            className={`btn ${shared.hud_enabled ? "btn-active" : ""}`}
            onClick={() => toggleHudWindow()}
            title="Monitor de desempenho flutuante"
          >
            <Activity size={14} />
            HUD
            <span className="kbd">Alt+F8</span>
          </button>

          <button
            type="button"
            className="btn btn-icon"
            onClick={() => invoke("minimize_main_window").catch(console.error)}
            title="Minimizar para a barra de tarefas"
          >
            <Minus size={15} />
          </button>

          <button
            type="button"
            className="btn btn-icon"
            onClick={() => setConfirmClose(true)}
            title="Fechar aplicativo"
          >
            <X size={15} />
          </button>
        </div>
      </header>

      <div className="body-layout">
        {/* SIDEBAR */}
        <aside className="sidebar">
          <button
            type="button"
            className={`nav-item ${tab === "capture" ? "active" : ""}`}
            onClick={() => setTab("capture")}
          >
            <Monitor size={16} />
            Captura & Áudio
          </button>
          <button
            type="button"
            className={`nav-item ${tab === "webcam" ? "active" : ""}`}
            onClick={() => {
              setTab("webcam");
              refreshWebcams(true);
            }}
          >
            <Video size={16} />
            Webcam no Game
          </button>
          <button
            type="button"
            className={`nav-item ${tab === "filters" ? "active" : ""}`}
            onClick={() => setTab("filters")}
          >
            <Sparkles size={16} />
            Filtros
          </button>
          <button
            type="button"
            className={`nav-item ${tab === "stats" ? "active" : ""}`}
            onClick={() => setTab("stats")}
          >
            <Activity size={16} />
            Desempenho
          </button>

          <div className="sidebar-footer">
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", color: "#cbd5e1" }}>
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <Zap size={13} color="#10e8aa" />
                <span>Padrão: .MP4</span>
              </span>
              <span className="badge">v{appVersion}</span>
            </div>
            <span>{activeCodecObj?.name ?? encoder?.label ?? "Verificando encoder..."}</span>
            <button
              type="button"
              className="btn"
              style={{ width: "100%", justifyContent: "center", padding: "6px 8px", fontSize: 11.5, marginTop: 2 }}
              onClick={handleCheckUpdates}
              disabled={checkingUpdate}
            >
              <Download size={12} />
              {checkingUpdate ? "Verificando..." : "Buscar atualizações"}
            </button>
            <div style={{ display: "flex", gap: 6, marginTop: 2 }}>
              <button
                type="button"
                className="btn"
                style={{ flex: 1, padding: "6px 8px", fontSize: 11 }}
                onClick={() => folders && invoke("open_folder", { path: folders.videos })}
              >
                <FolderOpen size={12} /> Vídeos
              </button>
              <button
                type="button"
                className="btn"
                style={{ flex: 1, padding: "6px 8px", fontSize: 11 }}
                onClick={() => folders && invoke("open_folder", { path: folders.pictures })}
              >
                <FolderOpen size={12} /> Prints
              </button>
            </div>
          </div>
        </aside>

        {/* MAIN CONTENT */}
        <main className="content">
          {toast && (
            <div className={`toast ${toast.kind === "error" ? "error" : ""}`}>
              <span>{toast.text}</span>
              <div style={{ display: "flex", gap: 8 }}>
                {toast.filePath && (
                  <button
                    type="button"
                    className="btn"
                    style={{ padding: "5px 10px", fontSize: 11.5 }}
                    onClick={() => invoke("open_folder", { path: toast.filePath })}
                  >
                    <FolderOpen size={12} /> Abrir arquivo
                  </button>
                )}
                {toast.url && (
                  <button
                    type="button"
                    className="btn btn-primary"
                    style={{ padding: "5px 10px", fontSize: 11.5 }}
                    onClick={() => invoke("open_url", { url: toast.url })}
                  >
                    <Download size={12} /> Abrir no GitHub
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-icon"
                  style={{ padding: 4 }}
                  onClick={() => setToast(null)}
                >
                  <X size={13} />
                </button>
              </div>
            </div>
          )}

          {/* TAB 1: CAPTURE & AUDIO */}
          {tab === "capture" && (
            <>
              <div className="section-header">
                <div>
                  <h2 className="section-title">Gravação de Tela & Print</h2>
                  <p className="section-sub">
                    Captura direta via Desktop Duplication (GPU) em MP4 de alta qualidade sem queda de FPS.
                  </p>
                </div>
                <button type="button" className="btn" onClick={refreshHardware}>
                  <RefreshCw size={13} /> Atualizar dispositivos
                </button>
              </div>

              {/* Monitor Selector (Shows strictly 1 option if only 1 monitor exists) */}
              <div className="card">
                <div className="card-title">
                  <span>Monitor para Gravar / Printar</span>
                  <span style={{ fontSize: 11, color: "#94a3b8", textTransform: "none" }}>
                    {monitors.length === 1
                      ? "1 monitor detectado"
                      : `${monitors.length} monitores detectados`}
                  </span>
                </div>
                <div className={monitors.length === 1 ? "" : "grid-2"}>
                  {monitors.map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      className={`select-card ${m.id === currentMonitor?.id ? "selected" : ""}`}
                      onClick={() => setSelectedMonitorId(m.id)}
                    >
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", width: "100%" }}>
                        <strong style={{ fontSize: 13 }}>{m.name}</strong>
                        {m.is_primary && <span className="badge badge-accent">Principal</span>}
                      </div>
                      <span style={{ fontSize: 12, color: "#94a3b8" }}>
                        {m.width} × {m.height} • {m.refresh_hz} Hz
                      </span>
                    </button>
                  ))}
                </div>
              </div>

              {/* Codec Selector with brief explanation of each codec */}
              {codecs.length > 0 && (
                <div className="card">
                  <div className="card-title">
                    <span>Codec de Vídeo (.MP4)</span>
                    <span style={{ fontSize: 11, color: "#94a3b8", textTransform: "none" }}>
                      GPU = mínimo impacto no jogo • CPU = consome processador
                    </span>
                  </div>
                  <div className="grid-2">
                    {codecs.map((c) => {
                      const selected = c.id === activeCodecObj?.id;
                      return (
                        <button
                          key={c.id}
                          type="button"
                          className={`select-card ${selected ? "selected" : ""}`}
                          onClick={() => setSelectedCodec(c.id)}
                        >
                          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, width: "100%" }}>
                            <strong style={{ fontSize: 13 }}>{c.name}</strong>
                            <div style={{ display: "flex", gap: 5, flexShrink: 0 }}>
                              <span className={`badge ${c.is_hardware ? "badge-accent" : ""}`}>
                                {c.impact}
                              </span>
                              <span className="badge">{c.tag}</span>
                            </div>
                          </div>
                          <span style={{ fontSize: 11.5, color: "#94a3b8", lineHeight: 1.38, marginTop: 2 }}>
                            {c.description}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* Quality & FPS */}
              <div className="grid-2">
                <div className="card">
                  <div className="card-title">Qualidade MP4 & FPS</div>
                  <div className="control-row">
                    <div>
                      <div style={{ fontSize: 13 }}>Taxa de quadros</div>
                      <div style={{ fontSize: 11, color: "#94a3b8" }}>
                        {fps === 0
                          ? `Sem limite: grava no FPS real da tela (até ${currentMonitor?.refresh_hz ?? 165} Hz, VFR)`
                          : `Fixo em ${fps} FPS`}
                      </div>
                    </div>
                    <div className="pill-group">
                      {[
                        { val: 30, label: "30" },
                        { val: 60, label: "60" },
                        { val: 120, label: "120" },
                        { val: 0, label: "Sem limite" },
                      ].map((opt) => (
                        <button
                          key={opt.val}
                          type="button"
                          className={`pill-btn ${fps === opt.val ? "active" : ""}`}
                          onClick={() => setFps(opt.val)}
                        >
                          {opt.label}
                        </button>
                      ))}
                    </div>
                  </div>
                  <div className="control-row">
                    <span style={{ fontSize: 13 }}>Perfil</span>
                    <div className="pill-group">
                      <button
                        type="button"
                        className={`pill-btn ${quality === "fast" ? "active" : ""}`}
                        onClick={() => setQuality("fast")}
                      >
                        Leve (15M)
                      </button>
                      <button
                        type="button"
                        className={`pill-btn ${quality === "high" ? "active" : ""}`}
                        onClick={() => setQuality("high")}
                      >
                        Alta (28M)
                      </button>
                      <button
                        type="button"
                        className={`pill-btn ${quality === "ultra" ? "active" : ""}`}
                        onClick={() => setQuality("ultra")}
                      >
                        Ultra (50M)
                      </button>
                    </div>
                  </div>
                  <div className="control-row" style={{ paddingTop: 4 }}>
                    <div>
                      <div style={{ fontSize: 13, fontWeight: 600 }}>Ocultar este painel no vídeo/print</div>
                      <div style={{ fontSize: 11, color: "#94a3b8" }}>
                        Mantém sua webcam flutuante visível na gravação
                      </div>
                    </div>
                    <Switch
                      checked={excludePanelFromCapture}
                      onChange={(val) => {
                        setExcludePanelFromCapture(val);
                        invoke("set_exclude_from_capture", { label: "main", exclude: val }).catch(
                          console.error
                        );
                      }}
                    />
                  </div>
                </div>

                {/* Audio & Microphone */}
                <div className="card">
                  <div className="card-title">Microfone & Áudio do Jogo</div>
                  <div className="control-row">
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      {captureMic ? <Mic size={15} color="#10e8aa" /> : <MicOff size={15} color="#94a3b8" />}
                      <span style={{ fontSize: 13 }}>Capturar Microfone</span>
                    </div>
                    <Switch checked={captureMic} onChange={setCaptureMic} />
                  </div>
                  <select
                    className="select-input"
                    value={selectedMic}
                    onChange={(e) => setSelectedMic(e.target.value)}
                    disabled={!captureMic || microphones.length === 0}
                  >
                    {microphones.length === 0 ? (
                      <option value="">Nenhum microfone detectado</option>
                    ) : (
                      microphones.map((mic) => (
                        <option key={mic.id} value={mic.name}>
                          {mic.name} {mic.is_default ? "(Padrão)" : ""}
                        </option>
                      ))
                    )}
                  </select>
                  <div className="control-row">
                    <span style={{ fontSize: 12, color: "#94a3b8", minWidth: 85 }}>
                      Vol. Mic ({Math.round(micVolume * 100)}%)
                    </span>
                    <input
                      type="range"
                      min={0}
                      max={1.5}
                      step={0.05}
                      value={micVolume}
                      onChange={(e) => setMicVolume(parseFloat(e.target.value))}
                      className="range-input"
                      disabled={!captureMic}
                    />
                  </div>

                  <div className="control-row" style={{ marginTop: 4 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <Volume2 size={15} color={captureSystemAudio ? "#38bdf8" : "#94a3b8"} />
                      <span style={{ fontSize: 13 }}>Áudio do Sistema / Game</span>
                    </div>
                    <Switch checked={captureSystemAudio} onChange={setCaptureSystemAudio} />
                  </div>
                  <div className="control-row">
                    <span style={{ fontSize: 12, color: "#94a3b8", minWidth: 85 }}>
                      Vol. Jogo ({Math.round(systemVolume * 100)}%)
                    </span>
                    <input
                      type="range"
                      min={0}
                      max={1.5}
                      step={0.05}
                      value={systemVolume}
                      onChange={(e) => setSystemVolume(parseFloat(e.target.value))}
                      className="range-input"
                      disabled={!captureSystemAudio}
                    />
                  </div>
                </div>
              </div>
            </>
          )}

          {/* TAB 2: FLOATING WEBCAM OVERLAY */}
          {tab === "webcam" && (
            <>
              <div className="section-header">
                <div>
                  <h2 className="section-title">Webcam Flutuante sobre o Game</h2>
                  <p className="section-sub">
                    Sua câmera fica sobreposta ao jogo e já sai gravada direto no MP4 — sem precisar editar depois.
                  </p>
                </div>
                <button
                  type="button"
                  className={`btn ${shared.webcam_enabled ? "btn-primary" : ""}`}
                  onClick={() => toggleWebcamWindow()}
                >
                  {shared.webcam_enabled ? <Eye size={14} /> : <EyeOff size={14} />}
                  {shared.webcam_enabled ? "Webcam Ligada" : "Ligar Webcam (Alt+F11)"}
                </button>
              </div>

              <div className="grid-2">
                <div className="card">
                  <div className="card-title">
                    <span>Dispositivo & Aparência</span>
                    <button
                      type="button"
                      className="btn"
                      style={{ padding: "4px 8px", fontSize: 11 }}
                      onClick={() => refreshWebcams(true)}
                    >
                      <RefreshCw size={11} /> Atualizar
                    </button>
                  </div>

                  <div>
                    <div style={{ fontSize: 12, color: "#94a3b8", marginBottom: 6 }}>
                      Selecionar Webcam
                    </div>
                    <select
                      className="select-input"
                      value={shared.webcam_device_id}
                      onChange={(e) =>
                        syncShared((p) => ({ ...p, webcam_device_id: e.target.value }))
                      }
                    >
                      {webcams.length === 0 ? (
                        <option value="">Nenhuma câmera detectada</option>
                      ) : (
                        webcams.map((cam, i) => (
                          <option key={cam.deviceId || i} value={cam.deviceId}>
                            {cam.label || `Câmera ${i + 1}`}
                          </option>
                        ))
                      )}
                    </select>
                  </div>

                  <div className="control-row">
                    <span style={{ fontSize: 13 }}>Formato da janela</span>
                    <div className="pill-group">
                      {[
                        { id: "rounded", label: "Arredondada" },
                        { id: "circle", label: "Circular" },
                        { id: "square", label: "Retangular" },
                      ].map((s) => (
                        <button
                          key={s.id}
                          type="button"
                          className={`pill-btn ${shared.webcam_shape === s.id ? "active" : ""}`}
                          onClick={() =>
                            syncShared((p) => ({
                              ...p,
                              webcam_shape: s.id as SharedOverlayState["webcam_shape"],
                            }))
                          }
                        >
                          {s.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="control-row">
                    <span style={{ fontSize: 13 }}>Tamanho</span>
                    <div className="pill-group">
                      {[
                        { id: "sm", label: "Pequena" },
                        { id: "md", label: "Média" },
                        { id: "lg", label: "Grande" },
                      ].map((sz) => (
                        <button
                          key={sz.id}
                          type="button"
                          className={`pill-btn ${shared.webcam_size === sz.id ? "active" : ""}`}
                          onClick={() => {
                            syncShared((p) => ({
                              ...p,
                              webcam_size: sz.id as SharedOverlayState["webcam_size"],
                            }));
                            invoke("set_webcam_size", { size: sz.id }).catch(console.error);
                          }}
                        >
                          {sz.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="control-row">
                    <span style={{ fontSize: 13 }}>Espelhar câmera</span>
                    <Switch
                      checked={shared.webcam_mirror}
                      onChange={(val) => syncShared((p) => ({ ...p, webcam_mirror: val }))}
                    />
                  </div>

                  <div className="control-row">
                    <span style={{ fontSize: 13 }}>Borda luminosa</span>
                    <Switch
                      checked={shared.webcam_border}
                      onChange={(val) => syncShared((p) => ({ ...p, webcam_border: val }))}
                    />
                  </div>

                  {shared.webcam_border && (
                    <div className="control-row">
                      <span style={{ fontSize: 12.5, color: "#94a3b8" }}>Cor da borda</span>
                      <div className="color-row">
                        {BORDER_COLORS.map((hex) => (
                          <button
                            key={hex}
                            type="button"
                            className={`color-swatch ${
                              webcamBorderColor.toLowerCase() === hex.toLowerCase() ? "active" : ""
                            }`}
                            style={{ backgroundColor: hex }}
                            onClick={() =>
                              syncShared((p) => ({ ...p, webcam_border_color: hex }))
                            }
                            title={hex}
                          />
                        ))}
                        <input
                          type="color"
                          value={webcamBorderColor}
                          onChange={(e) =>
                            syncShared((p) => ({ ...p, webcam_border_color: e.target.value }))
                          }
                          className="color-picker-input"
                          title="Escolher qualquer cor personalizada"
                        />
                      </div>
                    </div>
                  )}

                  <div className="control-row">
                    <div>
                      <div style={{ fontSize: 13 }}>Modo Jogo (ignorar cliques)</div>
                      <div style={{ fontSize: 11, color: "#94a3b8" }}>
                        Permite clicar através da câmera durante partidas
                      </div>
                    </div>
                    <Switch
                      checked={shared.webcam_click_through}
                      onChange={(val) => {
                        syncShared((p) => ({ ...p, webcam_click_through: val }));
                        invoke("set_window_click_through", {
                          label: "webcam",
                          ignore: val,
                        }).catch(console.error);
                      }}
                    />
                  </div>
                </div>

                {/* Live Preview */}
                <div className="card">
                  <div className="card-title">Pré-visualização em Tempo Real</div>
                  <div
                    style={{
                      flex: 1,
                      minHeight: 220,
                      borderRadius: 12,
                      background: "radial-gradient(circle at top, #172033, #090d14)",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "center",
                      padding: 16,
                    }}
                  >
                    <div
                      className={`webcam-frame ${
                        shared.webcam_shape === "circle"
                          ? "shape-circle"
                          : shared.webcam_shape === "square"
                          ? "shape-square"
                          : "shape-rounded"
                      }`}
                      style={{
                        width: shared.webcam_shape === "circle" ? 185 : "100%",
                        height: 185,
                        ...webcamBorderStyle,
                      }}
                    >
                      <video
                        ref={previewVideoRef}
                        autoPlay
                        playsInline
                        muted
                        className="webcam-video"
                        style={{
                          filter: previewCssFilter,
                          transform: shared.webcam_mirror ? "scaleX(-1)" : "none",
                        }}
                      />
                    </div>
                  </div>
                  <span style={{ fontSize: 11.5, color: "#94a3b8" }}>
                    Dica: arraste a janela da webcam para qualquer canto do monitor enquanto estiver fora do Modo Jogo.
                  </span>
                </div>
              </div>
            </>
          )}

          {/* TAB 3: FILTERS */}
          {tab === "filters" && (
            <>
              <div className="section-header">
                <div>
                  <h2 className="section-title">Filtros Visuais</h2>
                  <p className="section-sub">
                    Escolha e ative filtros em tempo real para a webcam e, se desejar, direto no vídeo MP4 / Print.
                  </p>
                </div>
                <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                  <span style={{ fontSize: 13, fontWeight: 600 }}>
                    {shared.filter_enabled ? "Filtro Ligado" : "Filtro Desligado"}
                  </span>
                  <Switch
                    checked={shared.filter_enabled}
                    onChange={(val) => syncShared((p) => ({ ...p, filter_enabled: val }))}
                  />
                </div>
              </div>

              <div className="card">
                <div className="control-row">
                  <div>
                    <div style={{ fontSize: 13, fontWeight: 600 }}>
                      Intensidade do Filtro ({Math.round(shared.filter_intensity)}%)
                    </div>
                    <div style={{ fontSize: 11.5, color: "#94a3b8" }}>
                      Ajusta força na webcam em tempo real
                    </div>
                  </div>
                  <div style={{ width: 240 }}>
                    <input
                      type="range"
                      min={15}
                      max={100}
                      step={5}
                      value={shared.filter_intensity}
                      onChange={(e) =>
                        syncShared((p) => ({
                          ...p,
                          filter_intensity: parseFloat(e.target.value),
                        }))
                      }
                      className="range-input"
                      disabled={!shared.filter_enabled}
                    />
                  </div>
                </div>

                <div className="control-row" style={{ paddingTop: 4 }}>
                  <div>
                    <div style={{ fontSize: 13, fontWeight: 600 }}>
                      Aplicar filtro também na gravação da tela (MP4) e Print
                    </div>
                    <div style={{ fontSize: 11.5, color: "#94a3b8" }}>
                      Desligado = captura Zero-Copy 100% na GPU (máximo FPS). Ligado = aplica cor/nitidez na tela gravada.
                    </div>
                  </div>
                  <Switch
                    checked={applyFilterToCapture}
                    onChange={setApplyFilterToCapture}
                  />
                </div>
              </div>

              <div className="grid-4">
                {VIDEO_FILTERS.map((f) => {
                  const selected = shared.filter_id === f.id;
                  return (
                    <button
                      key={f.id}
                      type="button"
                      className={`select-card ${selected ? "selected" : ""}`}
                      onClick={() =>
                        syncShared((p) => ({
                          ...p,
                          filter_id: f.id,
                          filter_enabled: f.id === "none" ? false : true,
                        }))
                      }
                    >
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", width: "100%" }}>
                        <strong style={{ fontSize: 13 }}>{f.name}</strong>
                        <span className={`badge ${selected ? "badge-accent" : ""}`}>{f.badge}</span>
                      </div>
                      <span style={{ fontSize: 11.5, color: "#94a3b8", lineHeight: 1.35 }}>
                        {f.description}
                      </span>
                    </button>
                  );
                })}
              </div>

              {/* Live webcam preview with filter */}
              <div className="card">
                <div className="card-title">Preview do Filtro na Câmera</div>
                <div style={{ display: "flex", alignItems: "center", gap: 16 }}>
                  <div
                    className="webcam-frame shape-rounded"
                    style={{ width: 220, height: 124, flexShrink: 0, ...webcamBorderStyle }}
                  >
                    <video
                      ref={previewVideoRef}
                      autoPlay
                      playsInline
                      muted
                      className="webcam-video"
                      style={{
                        filter: previewCssFilter,
                        transform: shared.webcam_mirror ? "scaleX(-1)" : "none",
                      }}
                    />
                  </div>
                  <div style={{ fontSize: 12.5, color: "#cbd5e1", lineHeight: 1.5 }}>
                    <div>
                      <strong>Estado:</strong>{" "}
                      {shared.filter_enabled
                        ? `${VIDEO_FILTERS.find((x) => x.id === shared.filter_id)?.name ?? "Ativo"} (${Math.round(shared.filter_intensity)}%)`
                        : "Original (sem filtro)"}
                    </div>
                    <div style={{ color: "#94a3b8", marginTop: 4 }}>
                      A janela flutuante da webcam aplica este filtro instantaneamente via aceleração gráfica do WebView2.
                    </div>
                  </div>
                </div>
              </div>
            </>
          )}

          {/* TAB 4: PERFORMANCE MONITOR & METRICS FILTER */}
          {tab === "stats" && (
            <>
              <div className="section-header">
                <div>
                  <h2 className="section-title">Monitor de Desempenho</h2>
                  <p className="section-sub">
                    Estatísticas em tempo real do PC e filtro personalizado do HUD flutuante.
                  </p>
                </div>
                <button
                  type="button"
                  className={`btn ${shared.hud_enabled ? "btn-primary" : ""}`}
                  onClick={() => toggleHudWindow()}
                >
                  <Activity size={14} />
                  {shared.hud_enabled ? "HUD Ligado" : "Ligar HUD Flutuante (Alt+F8)"}
                </button>
              </div>

              {/* Dynamic Telemetry Cards matching every active filter switch */}
              <div className="grid-4">
                {shared.hud_metrics.cpu_usage && (
                  <div className="stat-card">
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, color: "#94a3b8" }}>
                      <span>USO DA CPU</span>
                      <Cpu size={14} color="#10e8aa" />
                    </div>
                    <div className="stat-value">
                      {stats ? `${Math.round(stats.cpu_usage)}%` : "--"}
                    </div>
                    <div className="progress-track">
                      <div
                        className="progress-fill"
                        style={{ width: `${Math.min(100, stats?.cpu_usage ?? 0)}%` }}
                      />
                    </div>
                    <span style={{ fontSize: 11, color: "#94a3b8", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                      {stats?.cpu_name ?? "Processador"}
                    </span>
                  </div>
                )}

                {shared.hud_metrics.cpu_temp && (
                  <div className="stat-card">
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, color: "#94a3b8" }}>
                      <span>TEMP. CPU</span>
                      <Thermometer size={14} color="#ffb020" />
                    </div>
                    <div className="stat-value">
                      {stats?.cpu_temp_c !== null && stats?.cpu_temp_c !== undefined
                        ? `${Math.round(stats.cpu_temp_c)}°C`
                        : "N/D"}
                    </div>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>
                      {stats?.cpu_temp_c !== null && stats?.cpu_temp_c !== undefined
                        ? "Sensor térmico ativo"
                        : "Sensor ACPI indisponível"}
                    </span>
                  </div>
                )}

                {shared.hud_metrics.cpu_freq && (
                  <div className="stat-card">
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, color: "#94a3b8" }}>
                      <span>CLOCK CPU</span>
                      <Cpu size={14} color="#38bdf8" />
                    </div>
                    <div className="stat-value">
                      {stats ? `${stats.cpu_freq_ghz.toFixed(2)} GHz` : "--"}
                    </div>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>Frequência média</span>
                  </div>
                )}

                {shared.hud_metrics.gpu_usage && (
                  <div className="stat-card">
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, color: "#94a3b8" }}>
                      <span>USO DA GPU</span>
                      <Zap size={14} color="#38bdf8" />
                    </div>
                    <div className="stat-value">
                      {stats?.gpu_usage !== null && stats?.gpu_usage !== undefined
                        ? `${stats.gpu_usage}%`
                        : "N/D"}
                    </div>
                    <div className="progress-track">
                      <div
                        className="progress-fill"
                        style={{ width: `${Math.min(100, stats?.gpu_usage ?? 0)}%` }}
                      />
                    </div>
                    <span style={{ fontSize: 11, color: "#94a3b8", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                      {stats?.gpu_name ?? "GPU"}
                    </span>
                  </div>
                )}

                {shared.hud_metrics.gpu_temp && (
                  <div className="stat-card">
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, color: "#94a3b8" }}>
                      <span>TEMP. GPU</span>
                      <Thermometer size={14} color="#ffb020" />
                    </div>
                    <div className="stat-value">
                      {stats?.gpu_temp_c !== null && stats?.gpu_temp_c !== undefined
                        ? `${stats.gpu_temp_c}°C`
                        : "N/D"}
                    </div>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>
                      {stats?.gpu_fan_percent !== null && stats?.gpu_fan_percent !== undefined
                        ? `Ventoinha: ${stats.gpu_fan_percent}%`
                        : "Sensor térmico GPU"}
                    </span>
                  </div>
                )}

                {shared.hud_metrics.gpu_vram && (
                  <div className="stat-card">
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, color: "#94a3b8" }}>
                      <span>VRAM</span>
                      <HardDrive size={14} color="#38bdf8" />
                    </div>
                    <div className="stat-value">
                      {stats?.gpu_vram_used_gb !== null && stats?.gpu_vram_used_gb !== undefined
                        ? `${stats.gpu_vram_used_gb.toFixed(1)} GB`
                        : "N/D"}
                    </div>
                    <div className="progress-track">
                      <div
                        className="progress-fill"
                        style={{
                          width: `${
                            stats?.gpu_vram_used_gb && stats?.gpu_vram_total_gb
                              ? Math.min(100, (stats.gpu_vram_used_gb / stats.gpu_vram_total_gb) * 100)
                              : 0
                          }%`,
                        }}
                      />
                    </div>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>
                      {stats?.gpu_vram_total_gb
                        ? `de ${stats.gpu_vram_total_gb.toFixed(0)} GB dedicados`
                        : "Memória de vídeo"}
                    </span>
                  </div>
                )}

                {shared.hud_metrics.gpu_clock && (
                  <div className="stat-card">
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, color: "#94a3b8" }}>
                      <span>CLOCK GPU</span>
                      <Zap size={14} color="#10e8aa" />
                    </div>
                    <div className="stat-value">
                      {stats?.gpu_clock_mhz !== null && stats?.gpu_clock_mhz !== undefined
                        ? `${stats.gpu_clock_mhz} MHz`
                        : "N/D"}
                    </div>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>Clock gráfico atual</span>
                  </div>
                )}

                {shared.hud_metrics.gpu_power && (
                  <div className="stat-card">
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, color: "#94a3b8" }}>
                      <span>CONSUMO GPU</span>
                      <Zap size={14} color="#ffb020" />
                    </div>
                    <div className="stat-value">
                      {stats?.gpu_power_w !== null && stats?.gpu_power_w !== undefined
                        ? `${Math.round(stats.gpu_power_w)} W`
                        : "N/D"}
                    </div>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>Potência instantânea</span>
                  </div>
                )}

                {shared.hud_metrics.ram && (
                  <div className="stat-card">
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, color: "#94a3b8" }}>
                      <span>MEMÓRIA RAM</span>
                      <HardDrive size={14} color="#a78bfa" />
                    </div>
                    <div className="stat-value">
                      {stats ? `${stats.ram_used_gb.toFixed(1)} GB` : "--"}
                    </div>
                    <div className="progress-track">
                      <div
                        className="progress-fill"
                        style={{ width: `${Math.min(100, stats?.ram_percent ?? 0)}%` }}
                      />
                    </div>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>
                      {stats ? `${Math.round(stats.ram_percent)}% de ${stats.ram_total_gb.toFixed(0)} GB` : "--"}
                    </span>
                  </div>
                )}

                {shared.hud_metrics.network && (
                  <div className="stat-card">
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12, color: "#94a3b8" }}>
                      <span>REDE</span>
                      <Activity size={14} color="#10e8aa" />
                    </div>
                    <div className="stat-value" style={{ fontSize: 16 }}>
                      {stats ? `↓${Math.round(stats.net_down_kbps)} KB/s` : "--"}
                    </div>
                    <span style={{ fontSize: 11, color: "#94a3b8" }}>
                      {stats ? `Upload: ↑${Math.round(stats.net_up_kbps)} KB/s` : "--"}
                    </span>
                  </div>
                )}
              </div>

              {/* Metrics Filter ("escolher qual quer deixar ligado") */}
              <div className="card">
                <div className="card-title">
                  <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                    <Sliders size={13} /> Filtro de Estatísticas do HUD (Escolha quais deixar ligadas)
                  </span>
                </div>
                <div className="grid-3">
                  {(
                    [
                      ["cpu_usage", "Uso da CPU (%)"],
                      ["cpu_temp", "Temperatura CPU (°C)"],
                      ["cpu_freq", "Clock da CPU (GHz)"],
                      ["gpu_usage", "Uso da GPU (%)"],
                      ["gpu_temp", "Temperatura GPU (°C)"],
                      ["gpu_vram", "Uso de VRAM (GB)"],
                      ["gpu_clock", "Clock da GPU (MHz)"],
                      ["gpu_power", "Consumo GPU (W)"],
                      ["ram", "Memória RAM (GB)"],
                      ["network", "Rede (↓ / ↑ KB/s)"],
                    ] as [keyof HudMetricsFilter, string][]
                  ).map(([key, label]) => (
                    <div
                      key={key}
                      className="control-row"
                      style={{
                        padding: "8px 10px",
                        borderRadius: 10,
                        background: "rgba(12, 16, 24, 0.7)",
                        border: "1px solid var(--border-subtle)",
                      }}
                    >
                      <span style={{ fontSize: 12.5 }}>{label}</span>
                      <Switch
                        checked={shared.hud_metrics[key]}
                        onChange={() => toggleMetric(key)}
                      />
                    </div>
                  ))}
                </div>
              </div>

              {/* HUD Appearance Options */}
              <div className="card">
                <div className="card-title">Estilo do HUD Flutuante</div>
                <div className="grid-2">
                  <div className="control-row">
                    <span style={{ fontSize: 13 }}>Layout em barra compacta</span>
                    <Switch
                      checked={shared.hud_compact}
                      onChange={(val) => syncShared((p) => ({ ...p, hud_compact: val }))}
                    />
                  </div>
                  <div className="control-row">
                    <span style={{ fontSize: 13 }}>Ignorar cliques no HUD</span>
                    <Switch
                      checked={shared.hud_click_through}
                      onChange={(val) => {
                        syncShared((p) => ({ ...p, hud_click_through: val }));
                        invoke("set_window_click_through", { label: "hud", ignore: val }).catch(
                          console.error
                        );
                      }}
                    />
                  </div>
                  <div className="control-row">
                    <span style={{ fontSize: 13 }}>Ocultar HUD da gravação</span>
                    <Switch
                      checked={shared.hud_exclude_from_capture}
                      onChange={(val) => {
                        syncShared((p) => ({ ...p, hud_exclude_from_capture: val }));
                        invoke("set_exclude_from_capture", { label: "hud", exclude: val }).catch(
                          console.error
                        );
                      }}
                    />
                  </div>
                  <div className="control-row">
                    <span style={{ fontSize: 12.5, minWidth: 110 }}>
                      Opacidade ({Math.round(shared.hud_opacity * 100)}%)
                    </span>
                    <input
                      type="range"
                      min={0.35}
                      max={0.98}
                      step={0.05}
                      value={shared.hud_opacity}
                      onChange={(e) =>
                        syncShared((p) => ({ ...p, hud_opacity: parseFloat(e.target.value) }))
                      }
                      className="range-input"
                    />
                  </div>
                </div>
              </div>
            </>
          )}
        </main>
      </div>

      {confirmClose && (
        <div className="modal-backdrop" onClick={() => setConfirmClose(false)}>
          <div className="modal-box" onClick={(e) => e.stopPropagation()}>
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <img src={furrrecIcon} alt="FurrRec" className="brand-icon" />
              <div style={{ fontSize: 16, fontWeight: 700, color: "#f8fafc" }}>
                Você tem certeza que quer fechar o aplicativo?
              </div>
            </div>
            <div style={{ fontSize: 12.5, color: "#94a3b8", lineHeight: 1.45 }}>
              {recStatus.is_recording
                ? "Há uma gravação ativa no momento — ela será salva em MP4 antes de encerrar."
                : "Isso encerrará o overlay, a webcam flutuante e os atalhos globais (Alt+G). Para apenas minimizar, use o botão Minimizar."}
            </div>
            <div className="modal-actions">
              <button
                type="button"
                className="btn"
                onClick={() => setConfirmClose(false)}
              >
                Cancelar
              </button>
              <button
                type="button"
                className="btn btn-record"
                onClick={() => invoke("quit_app").catch(console.error)}
              >
                Sim, fechar
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
