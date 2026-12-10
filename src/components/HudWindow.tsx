import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { SharedOverlayState, SystemStats } from "../types";

function tempColor(t: number | null): string {
  if (t === null) return "#94a3b8";
  if (t >= 85) return "#ff4757";
  if (t >= 72) return "#ffb020";
  return "#10e8aa";
}

function usageColor(u: number | null): string {
  if (u === null) return "#94a3b8";
  if (u >= 90) return "#ff4757";
  if (u >= 70) return "#38bdf8";
  return "#10e8aa";
}

export function HudWindow() {
  const [state, setState] = useState<SharedOverlayState | null>(null);
  const [stats, setStats] = useState<SystemStats | null>(null);
  const [menuPos, setMenuPos] = useState<{ x: number; y: number } | null>(null);

  useEffect(() => {
    invoke<SharedOverlayState>("get_shared_state").then(setState).catch(console.error);
    const unlistenPromise = listen<SharedOverlayState>("state://sync", (ev) => {
      setState(ev.payload);
    });
    const closeMenu = () => setMenuPos(null);
    window.addEventListener("click", closeMenu);
    window.addEventListener("blur", closeMenu);
    return () => {
      unlistenPromise.then((u) => u());
      window.removeEventListener("click", closeMenu);
      window.removeEventListener("blur", closeMenu);
    };
  }, []);

  useEffect(() => {
    if (!state?.hud_enabled) return;
    let active = true;

    const poll = async () => {
      try {
        const s = await invoke<SystemStats>("get_system_stats");
        if (active) setStats(s);
      } catch (e) {
        console.error(e);
      }
    };

    poll();
    const timer = setInterval(poll, 1000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [state?.hud_enabled]);

  if (!state || !stats) return null;

  const updateState = (patch: Partial<SharedOverlayState>) => {
    const next = { ...state, ...patch };
    setState(next);
    invoke("update_shared_state", { next }).catch(console.error);
  };

  const m = state.hud_metrics;
  const items: { key: string; label: string; value: string; color?: string }[] = [];

  if (m.cpu_usage) {
    items.push({
      key: "cpu_usage",
      label: "CPU",
      value: `${Math.round(stats.cpu_usage)}%`,
      color: usageColor(stats.cpu_usage),
    });
  }
  if (m.cpu_temp) {
    items.push({
      key: "cpu_temp",
      label: "CPU TEMP",
      value: stats.cpu_temp_c !== null ? `${Math.round(stats.cpu_temp_c)}°C` : "N/D",
      color: tempColor(stats.cpu_temp_c),
    });
  }
  if (m.cpu_freq) {
    items.push({
      key: "cpu_freq",
      label: "CPU CLK",
      value: `${stats.cpu_freq_ghz.toFixed(2)} GHz`,
    });
  }
  if (m.gpu_usage) {
    items.push({
      key: "gpu_usage",
      label: "GPU",
      value: stats.gpu_usage !== null ? `${stats.gpu_usage}%` : "N/D",
      color: usageColor(stats.gpu_usage),
    });
  }
  if (m.gpu_temp) {
    items.push({
      key: "gpu_temp",
      label: "GPU TEMP",
      value: stats.gpu_temp_c !== null ? `${stats.gpu_temp_c}°C` : "N/D",
      color: tempColor(stats.gpu_temp_c),
    });
  }
  if (m.gpu_vram) {
    const used = stats.gpu_vram_used_gb !== null ? stats.gpu_vram_used_gb.toFixed(1) : "--";
    const total = stats.gpu_vram_total_gb !== null ? stats.gpu_vram_total_gb.toFixed(0) : "--";
    items.push({
      key: "gpu_vram",
      label: "VRAM",
      value: `${used}/${total} GB`,
    });
  }
  if (m.gpu_clock) {
    items.push({
      key: "gpu_clock",
      label: "GPU CLK",
      value: stats.gpu_clock_mhz !== null ? `${stats.gpu_clock_mhz} MHz` : "N/D",
    });
  }
  if (m.gpu_power) {
    items.push({
      key: "gpu_power",
      label: "GPU PWR",
      value: stats.gpu_power_w !== null ? `${Math.round(stats.gpu_power_w)} W` : "N/D",
    });
  }
  if (m.ram) {
    items.push({
      key: "ram",
      label: "RAM",
      value: `${stats.ram_used_gb.toFixed(1)}/${stats.ram_total_gb.toFixed(0)} GB`,
      color: usageColor(stats.ram_percent),
    });
  }
  if (m.network) {
    items.push({
      key: "network",
      label: "REDE",
      value: `↓${Math.round(stats.net_down_kbps)} ↑${Math.round(stats.net_up_kbps)} KB/s`,
    });
  }

  return (
    <div
      className="hud-root"
      onContextMenu={(e) => {
        e.preventDefault();
        const x = Math.min(e.clientX, Math.max(8, window.innerWidth - 204));
        const y = Math.min(e.clientY, Math.max(8, window.innerHeight - 175));
        setMenuPos({ x, y });
      }}
    >
      <div
        className="hud-panel"
        data-tauri-drag-region
        style={{ background: `rgba(10, 14, 21, ${state.hud_opacity})` }}
      >
        {items.length === 0 ? (
          <div style={{ fontSize: 11, color: "#94a3b8" }} data-tauri-drag-region>
            Nenhuma métrica ativada no filtro.
          </div>
        ) : state.hud_compact ? (
          <div className="hud-bar" data-tauri-drag-region>
            {items.map((it) => (
              <div key={it.key} style={{ display: "flex", alignItems: "center", gap: 5 }} data-tauri-drag-region>
                <span className="hud-label" data-tauri-drag-region>
                  {it.label}
                </span>
                <span className="hud-val" style={{ color: it.color }} data-tauri-drag-region>
                  {it.value}
                </span>
              </div>
            ))}
          </div>
        ) : (
          <div className="hud-grid" data-tauri-drag-region>
            {items.map((it) => (
              <div key={it.key} className="hud-item" data-tauri-drag-region>
                <span className="hud-label" data-tauri-drag-region>
                  {it.label}
                </span>
                <span className="hud-val" style={{ color: it.color }} data-tauri-drag-region>
                  {it.value}
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      {menuPos && (
        <div
          className="ctx-menu"
          style={{ left: menuPos.x, top: menuPos.y }}
          onClick={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              updateState({ hud_compact: !state.hud_compact });
              setMenuPos(null);
            }}
          >
            <span>Layout</span>
            <span style={{ color: "#10e8aa" }}>{state.hud_compact ? "Barra" : "Grade"}</span>
          </button>
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              const next = !state.hud_exclude_from_capture;
              updateState({ hud_exclude_from_capture: next });
              invoke("set_exclude_from_capture", { label: "hud", exclude: next }).catch(console.error);
              setMenuPos(null);
            }}
          >
            <span>Ocultar da Gravação</span>
            <span>{state.hud_exclude_from_capture ? "Sim" : "Não"}</span>
          </button>
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              const next = !state.hud_click_through;
              updateState({ hud_click_through: next });
              invoke("set_window_click_through", { label: "hud", ignore: next }).catch(console.error);
              setMenuPos(null);
            }}
          >
            <span>Ignorar Cliques (Jogo)</span>
            <span>{state.hud_click_through ? "Sim" : "Não"}</span>
          </button>
          <div className="ctx-sep" />
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              invoke("open_main_tab", { tab: "stats" }).catch(console.error);
              setMenuPos(null);
            }}
          >
            <span>Configurar Métricas...</span>
          </button>
          <button
            type="button"
            className="ctx-item danger"
            onClick={() => {
              updateState({ hud_enabled: false });
              invoke("set_window_visibility", { label: "hud", visible: false }).catch(console.error);
              setMenuPos(null);
            }}
          >
            <span>Fechar HUD</span>
            <span style={{ fontSize: 10, opacity: 0.7 }}>Alt+F8</span>
          </button>
        </div>
      )}
    </div>
  );
}
