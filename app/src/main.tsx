import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { Popover } from "./tray/Popover";
import { TabWindow } from "./term/TabWindow";
import { ErrorBoundary } from "./ui/ErrorBoundary";
import { startTheme } from "./theme/store";

// The same page runs the main window, the tray popover (?window=tray) and
// sessions in their own window (?window=tab&id=N).
startTheme();

const params = new URLSearchParams(window.location.search);
const kind = params.get("window");

// No right-click menu: the browser's own (Back, Reload, Inspect) means nothing
// in an app.
window.addEventListener("contextmenu", (e) => e.preventDefault());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary name="Ezzio" whole>
      {kind === "tray" ? <Popover /> : kind === "tab" ? <TabWindow id={Number(params.get("id"))} /> : <App />}
    </ErrorBoundary>
  </React.StrictMode>,
);
