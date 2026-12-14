import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { Popover } from "./tray/Popover";

// The same page runs the main window and the tray popover (?window=tray).
const isTray = new URLSearchParams(window.location.search).get("window") === "tray";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{isTray ? <Popover /> : <App />}</React.StrictMode>,
);
