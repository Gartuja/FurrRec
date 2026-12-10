import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { X, Move } from "lucide-react";
import { SharedOverlayState } from "../types";
import { resolveCssFilter } from "../filters";

export function WebcamWindow() {
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const [state, setState] = useState<SharedOverlayState | null>(null);
  const [camError, setCamError] = useState<string | null>(null);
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
    let cancelled = false;

    const stopStream = () => {
      if (streamRef.current) {
        streamRef.current.getTracks().forEach((t) => t.stop());
        streamRef.current = null;
      }
      if (videoRef.current) {
        videoRef.current.srcObject = null;
      }
    };

    if (!state?.webcam_enabled) {
      stopStream();
      return;
    }

    const startCamera = async () => {
      try {
        setCamError(null);
        stopStream();
        const constraints: MediaStreamConstraints = {
          audio: false,
          video: state.webcam_device_id
            ? {
                deviceId: { exact: state.webcam_device_id },
                width: { ideal: 1280 },
                height: { ideal: 720 },
                frameRate: { ideal: 30 },
              }
            : {
                width: { ideal: 1280 },
                height: { ideal: 720 },
                frameRate: { ideal: 30 },
              },
        };
        const stream = await navigator.mediaDevices.getUserMedia(constraints);
        if (cancelled) {
          stream.getTracks().forEach((t) => t.stop());
          return;
        }
        streamRef.current = stream;
        if (videoRef.current) {
          videoRef.current.srcObject = stream;
        }
      } catch (err) {
        if (!cancelled) {
          setCamError("Câmera indisponível");
          console.error(err);
        }
      }
    };

    startCamera();
    return () => {
      cancelled = true;
      stopStream();
    };
  }, [state?.webcam_enabled, state?.webcam_device_id]);

  if (!state) return null;

  const updateState = (patch: Partial<SharedOverlayState>) => {
    const next = { ...state, ...patch };
    setState(next);
    invoke("update_shared_state", { next }).catch(console.error);
  };

  const cssFilter = resolveCssFilter(
    state.filter_enabled,
    state.filter_id,
    state.filter_intensity
  );

  const shapeClass =
    state.webcam_shape === "circle"
      ? "shape-circle"
      : state.webcam_shape === "square"
      ? "shape-square"
      : "shape-rounded";

  const hideWebcam = () => {
    updateState({ webcam_enabled: false });
    invoke("set_window_visibility", { label: "webcam", visible: false }).catch(console.error);
  };

  const borderColor = state.webcam_border_color || "#10e8aa";
  const borderStyle = state.webcam_border
    ? {
        border: `2px solid ${borderColor}`,
        boxShadow: `0 10px 28px rgba(0, 0, 0, 0.6), 0 0 18px ${borderColor}55`,
      }
    : undefined;

  const cycleShape = () => {
    const order: SharedOverlayState["webcam_shape"][] = ["rounded", "circle", "square"];
    const nextShape = order[(order.indexOf(state.webcam_shape) + 1) % order.length];
    updateState({ webcam_shape: nextShape });
  };

  const cycleSize = () => {
    const order: SharedOverlayState["webcam_size"][] = ["sm", "md", "lg"];
    const nextSize = order[(order.indexOf(state.webcam_size) + 1) % order.length];
    updateState({ webcam_size: nextSize });
    invoke("set_webcam_size", { size: nextSize }).catch(console.error);
  };

  return (
    <div
      className="webcam-float-root"
      onContextMenu={(e) => {
        e.preventDefault();
        const x = Math.min(e.clientX, Math.max(8, window.innerWidth - 204));
        const y = Math.min(e.clientY, Math.max(8, window.innerHeight - 190));
        setMenuPos({ x, y });
      }}
    >
      <div
        className={`webcam-frame ${shapeClass}`}
        style={borderStyle}
        data-tauri-drag-region
      >
        {camError ? (
          <div
            data-tauri-drag-region
            style={{
              width: "100%",
              height: "100%",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              fontSize: 12,
              color: "#94a3b8",
            }}
          >
            {camError}
          </div>
        ) : (
          <video
            ref={videoRef}
            autoPlay
            playsInline
            muted
            data-tauri-drag-region
            className="webcam-video"
            style={{
              filter: cssFilter,
              transform: state.webcam_mirror ? "scaleX(-1)" : "none",
            }}
          />
        )}

        {!state.webcam_click_through && (
          <div className="webcam-hover-bar">
            <span className="micro-btn" data-tauri-drag-region title="Arrastar câmera">
              <Move size={12} />
            </span>
            <button
              type="button"
              className="micro-btn"
              onClick={hideWebcam}
              title="Fechar webcam (Alt+F11)"
            >
              <X size={12} />
            </button>
          </div>
        )}
      </div>

      {menuPos && (
        <div
          className="ctx-menu"
          style={{ left: menuPos.x, top: menuPos.y }}
          onClick={(e) => e.stopPropagation()}
        >
          <button type="button" className="ctx-item" onClick={cycleShape}>
            <span>Formato</span>
            <span style={{ color: "#10e8aa" }}>
              {state.webcam_shape === "circle"
                ? "Circular"
                : state.webcam_shape === "square"
                ? "Retangular"
                : "Arredondada"}
            </span>
          </button>
          <button type="button" className="ctx-item" onClick={cycleSize}>
            <span>Tamanho</span>
            <span>
              {state.webcam_size === "sm" ? "Pequena" : state.webcam_size === "lg" ? "Grande" : "Média"}
            </span>
          </button>
          <button
            type="button"
            className="ctx-item"
            onClick={() => updateState({ webcam_mirror: !state.webcam_mirror })}
          >
            <span>Espelhar Câmera</span>
            <span>{state.webcam_mirror ? "Sim" : "Não"}</span>
          </button>
          <button
            type="button"
            className="ctx-item"
            onClick={() => updateState({ webcam_border: !state.webcam_border })}
          >
            <span>Borda Luminosa</span>
            <span>{state.webcam_border ? "Sim" : "Não"}</span>
          </button>
          <div className="ctx-sep" />
          <button
            type="button"
            className="ctx-item"
            onClick={() => {
              invoke("open_main_tab", { tab: "webcam" }).catch(console.error);
              setMenuPos(null);
            }}
          >
            <span>Trocar Cor / Câmera...</span>
          </button>
          <button
            type="button"
            className="ctx-item danger"
            onClick={() => {
              hideWebcam();
              setMenuPos(null);
            }}
          >
            <span>Fechar Webcam</span>
            <span style={{ fontSize: 10, opacity: 0.7 }}>Alt+F11</span>
          </button>
        </div>
      )}
    </div>
  );
}
