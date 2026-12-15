import { useEffect, useState } from "react";
import { api, type Group } from "../api";
import { AccountChip } from "../hub/Badges";
import { GroupPicker } from "../hub/GroupPicker";
import { dateTime } from "../hub/model";
import { useTerm } from "../term/context";
import { Menu, type MenuItem } from "../ui/Menu";
import { act } from "../ui/notify";
import { Lock } from "./Files";
import { canCopy, copyFile, openFile, photoUrl } from "./actions";
import { isText, KIND_LABEL, sizeText, type FileRow, type SessionInfo } from "./model";

type Props = { open: boolean; file: FileRow; session: SessionInfo | undefined; groups: Group[]; onChanged: () => void; onAttach: () => void; onDelete: () => void };

export function FileDetail({ open, file: f, session, groups, onChanged, onAttach, onDelete }: Props) {
  const term = useTerm();
  const [renaming, setRenaming] = useState(false);
  const [name, setName] = useState(f.name);
  const edited = f.kind === "edited";
  const save = async () => { if (await act(() => api.renameFile(f.id, name), "File renamed")) { setRenaming(false); onChanged(); } };
  const items: MenuItem[] = f.locked ? [] : [{ label: "Show in folder", run: () => openFile(f, true) }];
  if (!edited) items.push({ label: "Rename", run: () => { setName(f.name); setRenaming(true); } });
  if (!edited && !f.locked) items.push({ label: "Protect this file", run: () => act(() => api.protectFile(f.id), f.kind === "photo" ? "Photo protected" : "Protected: Ezzio is taking its text out of search") });
  if (f.locked && open) items.push({ label: "Stop protecting", run: () => act(() => api.unprotectFile(f.id), "No longer protected") });
  items.push({ label: "Attach to another session…", run: onAttach }, "line", { label: edited ? "Remove from this list…" : "Delete…", danger: true, run: onDelete });
  return (
    <section className="detail" aria-label="File detail">
      {f.locked && !open ? <div className="preview lockthumb"><Lock /> Protected. Enter your PIN under Protected to see it.</div> : <Preview file={f} />}
      <div className="row-line">
        <span className="cap">{KIND_LABEL[f.kind]}</span>
        <Menu label="More actions" items={items} />
      </div>
      {renaming ? (
        <form className="rename" onSubmit={(e) => { e.preventDefault(); save(); }} onKeyDown={(e) => { if (e.key === "Escape") setRenaming(false); }}>
          <div className="row-line">
            <input className="field grow-field" aria-label="File name" autoFocus value={name} onChange={(e) => setName(e.target.value)} />
            <button className="btn primary" disabled={!name.trim()}>Save</button>
            <button type="button" className="btn" onClick={() => setRenaming(false)}>Cancel</button>
          </div>
        </form>
      ) : <h2 className="filetitle">{f.name}</h2>}
      <dl className="skillfacts">
        <dt>From session</dt><dd>{session ? <button className="linkish inherit" onClick={() => term.showSession(f.session_id)}>{session.title}</button> : "Deleted session"}</dd>
        {session && session.orgIds.length > 0 && <><dt>Account</dt><dd className="chips">{session.orgIds.map((o) => <AccountChip key={o} org={o} />)}</dd></>}
        <dt>Added</dt><dd>{dateTime(f.at) || "Unknown"}</dd>
        {edited ? <><dt>Changes</dt><dd><span className="add">+{f.added}</span> <span className="del">−{f.removed}</span> lines</dd></> : <><dt>Size</dt><dd>{sizeText(f.size)}</dd></>}
        {f.origin && edited && <><dt>File</dt><dd className="mono">{f.origin}</dd></>}
      </dl>
      {(f.why || f.message) && (
        <div className="card">
          <span className="cap">{f.why ? "Why it matched" : f.kind === "paste" ? "Pasted with" : "Sent with"}</span>
          <span className="para">{f.why ?? f.message}</span>
        </div>
      )}
      <div className="chips">
        {f.group_ids.map((id) => groups.find((g) => g.id === id)).map((g) => g && <span key={g.id} className="tag"><i className="swatch" style={{ background: g.color }} />{g.name}</span>)}
        <GroupPicker small groups={groups} n={1} noun="file" add={(g) => api.addFilesToGroup(g, [f.id])} onDone={onChanged} />
      </div>
      <div className="actions">
        {!f.locked && <button className="btn primary big" onClick={() => openFile(f)}>Open</button>}
        {canCopy(f) && (!f.locked || open) && <button className="btn big" onClick={() => copyFile(f)}>{f.kind === "photo" ? "Copy photo" : "Copy text"}</button>}
      </div>
      <span className="meta para">{f.locked ? "Protected: encrypted, and only shown inside Ezzio with your PIN." : edited ? "Ezzio only lists this file. It stays in your project as it is." : "Rename and Delete change Ezzio's saved copy only. Files in your projects are never touched."}</span>
    </section>
  );
}

function Preview({ file }: { file: FileRow }) {
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    if (isText(file)) api.fileText(file.id).then(setText, () => setText(""));
  }, [file.id]);
  if (file.kind === "photo" && file.locked) return <div className="preview"><img src={photoUrl(file.id)} alt="" /></div>;
  if (file.kind === "photo")
    return <button className="preview" aria-label={`Open ${file.name}`} onClick={() => openFile(file)}><img src={photoUrl(file.id)} alt="" /></button>;
  if (text) return <pre className="preview textpreview">{text.slice(0, 4000)}</pre>;
  return null;
}
