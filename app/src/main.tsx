import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { Popover } from "./tray/Popover";

// The same page runs the main window and the tray popover (?window=tray).
const isTray = new URLSearchParams(window.location.search).get("window") === "tray";

// No right-click menu: the browser's own (Back, Reload, Inspect) means nothing
// in an app.
window.addEventListener("contextmenu", (e) => e.preventDefault());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{isTray ? <Popover /> : <App />}</React.StrictMode>,
);
