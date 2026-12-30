import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { api } from "../api";
import { markSeen, releaseNotes, seenVersion, wasUpdated } from "../updated";
import { notify } from "./notify";

// Mounted once it is known whether Ezzio was already set up at this start.
// Stays, also after a restart, until it is dismissed or the notes are opened.
export function UpdatedBanner({ newHere }: { newHere: boolean }) {
  const [version, setVersion] = useState<string | null>(null);
  useEffect(() => {
    getVersion().then((v) => {
      if (wasUpdated(seenVersion(), v, newHere)) setVersion(v);
      else markSeen(v);
    }, () => {});
    // Finishing setup later doesn't turn a new install into an update.
  }, []);
  if (!version) return null;
  const close = () => { markSeen(version); setVersion(null); };
  return (
    <div className="banner-ok" role="status">
      Ezzio is updated to {version}.
      <button className="linkish" onClick={() => { api.openUrl(releaseNotes(version)).then(close, (e) => notify(String(e), "error")); }}>What's new</button>
      <button className="linkish" onClick={close}>Dismiss</button>
    </div>
  );
}
