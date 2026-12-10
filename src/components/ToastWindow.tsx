import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import furrrecIcon from "../assets/furrrec-icon.png";

interface ToastPayload {
  kind: "start" | "stop";
  seq: number;
}

export function ToastWindow() {
  const [payload, setPayload] = useState<ToastPayload | null>(null);
  const [exiting, setExiting] = useState(false);

  useEffect(() => {
    let exitTimer: number | undefined;
    const unlistenPromise = listen<ToastPayload>("toast://show", (ev) => {
      if (exitTimer) window.clearTimeout(exitTimer);
      setExiting(false);
      setPayload(ev.payload);
      exitTimer = window.setTimeout(() => {
        setExiting(true);
      }, 2550);
    });

    return () => {
      if (exitTimer) window.clearTimeout(exitTimer);
      unlistenPromise.then((u) => u());
    };
  }, []);

  if (!payload) return null;

  const isStart = payload.kind === "start";

  return (
    <div className="rec-toast-root">
      <div
        key={payload.seq}
        className={`rec-toast-card ${isStart ? "start" : "stop"} ${exiting ? "exiting" : ""}`}
      >
        <div className="rec-toast-body">
          <div className="rec-toast-icon-wrap">
            <img src={furrrecIcon} alt="FurrRec" className="rec-toast-logo" />
            <span className={`rec-toast-dot ${isStart ? "rec" : "done"}`} />
          </div>
          <div className="rec-toast-text">
            <div className="rec-toast-title">
              {isStart ? "Começando a gravação da tela" : "Encerrando gravação da tela"}
            </div>
            <div className="rec-toast-sub">
              {isStart ? "FurrRec • Captura MP4 iniciada" : "FurrRec • Salvando arquivo MP4..."}
            </div>
          </div>
        </div>
        <div className={`rec-toast-bar ${isStart ? "start" : "stop"}`} />
      </div>
    </div>
  );
}
