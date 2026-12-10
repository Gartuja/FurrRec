import React from "react";
import ReactDOM from "react-dom/client";
import "./styles.css";
import { OverlayApp } from "./components/OverlayApp";
import { WebcamWindow } from "./components/WebcamWindow";
import { HudWindow } from "./components/HudWindow";
import { ToastWindow } from "./components/ToastWindow";

const view = new URLSearchParams(window.location.search).get("view");

function RootView() {
  if (view === "webcam") return <WebcamWindow />;
  if (view === "hud") return <HudWindow />;
  if (view === "toast") return <ToastWindow />;
  return <OverlayApp />;
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <RootView />
  </React.StrictMode>
);
