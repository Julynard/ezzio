import { useEffect, useState } from "react";
import { open as pickFiles } from "@tauri-apps/plugin-dialog";
import { api, onFilesChanged } from "../api";
import { useTerm } from "../term/context";
import { act, count, notify } from "../ui/notify";
import { openFile, openLink, photoUrl } from "./actions";
import { KIND_LABEL, linkTitle, shortUrl, type FileRow, type LinkRow } from "./model";

// A session's files and links, under its transcript (mockup Main.dc.html).
export function SessionFiles({ id }: { id: string }) {
  const term = useTerm();
  const [files, setFiles] = useState<FileRow[]>([]);
  const [links, setLinks] = useState<LinkRow[]>([]);
  useEffect(() => {
    let live = true;
    const load = () => {
      api.listFiles("", id).then((f) => live && setFiles(f), () => {});
      api.listLinks("", id).then((l) => live && setLinks(l), () => {});
    };
    load();
    const sub = onFilesChanged(load);
    return () => { live = false; sub.then((off) => off()); };
  }, [id]);
  const attach = async () => {
    const picked = await pickFiles({ multiple: true, title: "Attach files to this session" }).catch((e) => { notify(String(e), "error"); return null; });
    if (picked?.length) act(() => api.attachFiles(id, picked), `Attached ${count(picked.length, "file")}`);
  };
  const kept = files.filter((f) => f.kind !== "edited");
  const edited = files.length - kept.length;
  return (
    <div className="sessionfiles">
      <div className="row-line">
        <span className="cap">Files · {files.length}</span>
        <button className="chip-add" onClick={attach}>+ Attach file</button>
      </div>
      {kept.length > 0 && (
        <div className="thumbs">
          {kept.slice(0, 6).map((f) => (
            <button key={f.id} className={`thumb k-${f.kind}`} title={f.name} onClick={() => openFile(f)}>
              {f.kind === "photo" ? <img src={photoUrl(f.id)} alt={f.name} loading="lazy" /> : <span><b className="clip">{f.name}</b>{KIND_LABEL[f.kind]}</span>}
            </button>
          ))}
        </div>
      )}
      {links.length > 0 && (
        <div className="card">
          <span className="cap">Links · {links.length}</span>
          {links.slice(0, 3).map((l) => <button key={l.url} className="linkish inherit clip" title={shortUrl(l.url)} onClick={() => openLink(l.url)}>{linkTitle(l)}</button>)}
        </div>
      )}
      {(kept.length > 6 || links.length > 3 || edited > 0) && (
        <span className="meta">
          {edited > 0 && `Claude edited ${count(edited, "file")}. `}
          <button className="linkish" onClick={() => term.showFiles(id)}>See everything from this session</button>
        </span>
      )}
    </div>
  );
}
