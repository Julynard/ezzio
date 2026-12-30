import { useState } from "react";
import { open as pickFile, save as pickTarget } from "@tauri-apps/plugin-dialog";
import { useAccounts } from "../accounts/context";
import { api } from "../api";
import { useTerm } from "../term/context";
import { count } from "../ui/notify";
import {
  changeText, exportName, importable, orgsOf, orgsPicked, pickOrg, sections, startingPicks, toggle,
  type Exported, type ImportDone, type ImportPlan, type Inventory, type LeftOut, type PlanItem,
} from "./model";

const ZIP = [{ name: "Ezzio setup", extensions: ["zip"] }];

type Shown =
  | { at: "export"; inventory: Inventory }
  | { at: "exported"; result: Exported }
  | { at: "import"; path: string; plan: ImportPlan }
  | { at: "imported"; result: ImportDone };

// Settings › Move to another computer: export the setup to one zip file, and
// import such a file after seeing what it changes.
export function TransferSettings() {
  const [shown, setShown] = useState<Shown | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");

  const run = async (what: string, f: () => Promise<void>) => {
    setBusy(what);
    setError("");
    try { await f(); } catch (e) { setError(String(e)); }
    setBusy("");
  };

  const startExport = () => run("Looking at your setup…", async () => {
    setShown(null);
    const inventory = await api.transferInventory();
    setPicked(startingPicks(inventory.items));
    setShown({ at: "export", inventory });
  });
  const saveExport = (inventory: Inventory) => run("Saving…", async () => {
    const path = await pickTarget({ title: "Save your setup", defaultPath: exportName(new Date()), filters: ZIP });
    if (!path) return;
    setShown({ at: "exported", result: await api.transferExport(path, [...picked], orgsPicked(picked, inventory.items)) });
  });
  const startImport = () => run("Reading the setup file…", async () => {
    setShown(null);
    const path = await pickFile({ multiple: false, directory: false, title: "Open a setup file", filters: ZIP });
    if (typeof path !== "string") return;
    const plan = await api.transferPlan(path);
    setPicked(new Set(plan.items.filter(importable).map((i) => i.id)));
    setShown({ at: "import", path, plan });
  });
  const saveImport = (path: string, plan: ImportPlan) => run("Importing…", async () => {
    const items = plan.items.filter((i) => picked.has(i.id)).map((i): [string, string] => [i.id, i.fingerprint]);
    setShown({ at: "imported", result: await api.transferImport(path, items) });
  });
  const flip = (id: string) => setPicked((p) => toggle(p, id));
  const close = () => { setShown(null); setError(""); };

  return (
    <section className="screen-section">
      <h2>Move to another computer</h2>
      <span className="meta">
        Export saves your Claude Code setup to one file: instructions, settings, skills, hooks, memories and your plugin list. Import it in Ezzio on the other computer.
        Sign-ins and chats are never included. Files that seem to hold a key or password are left out and listed, but look through the list yourself too.
      </span>
      <div className="row">
        <button className="btn" onClick={startExport} disabled={!!busy}>Export setup…</button>
        <button className="btn" onClick={startImport} disabled={!!busy}>Import setup…</button>
        {busy && <span className="meta" role="status">{busy}</span>}
      </div>
      {error && <p className="notice" role="alert">{error}</p>}
      {shown?.at === "export" && (
        <ExportCard inventory={shown.inventory} picked={picked} busy={!!busy} onPick={setPicked} onFlip={flip} onCancel={close} onSave={() => saveExport(shown.inventory)} />
      )}
      {shown?.at === "exported" && (
        <div className="card" role="status">
          <p>Saved {count(shown.result.files, "file")} to <span className="mono">{shown.result.path}</span>.</p>
          <p className="meta">Memories and skills can hold private details, and the file isn't encrypted. Keep it to yourself and delete it once it's imported.</p>
          <LeftOutList list={shown.result.left_out} />
          <div className="row"><button className="btn" onClick={close}>Done</button></div>
        </div>
      )}
      {shown?.at === "import" && (
        <ImportCard plan={shown.plan} picked={picked} busy={!!busy} onFlip={flip} onCancel={close} onSave={() => saveImport(shown.path, shown.plan)} />
      )}
      {shown?.at === "imported" && <DoneCard result={shown.result} onClose={close} />}
    </section>
  );
}

function ExportCard({ inventory, picked, busy, onPick, onFlip, onCancel, onSave }: {
  inventory: Inventory; picked: Set<string>; busy: boolean;
  onPick: (p: Set<string>) => void; onFlip: (id: string) => void; onCancel: () => void; onSave: () => void;
}) {
  const { byOrg } = useAccounts();
  const orgs = orgsOf(inventory.items);
  const many = orgs.length > 1;
  const name = (org: string) => byOrg(org)?.name ?? `Account ${org.slice(0, 4)}`;
  return (
    <div className="card" role="dialog" aria-label="Export setup">
      <strong>What should go in the file?</strong>
      {many && (
        <>
          <span className="meta">You have more than one account. Tick the ones to take along, for example leave work out for a personal computer.</span>
          <div className="row">
            {orgs.map((org) => {
              const own = inventory.items.filter((i) => i.org === org);
              const n = own.filter((i) => picked.has(i.id)).length;
              return (
                <label key={org} className="row">
                  <input type="checkbox" checked={n === own.length} ref={(el) => { if (el) el.indeterminate = n > 0 && n < own.length; }}
                    onChange={(e) => onPick(pickOrg(picked, inventory.items, org, e.target.checked))} />
                  {name(org)}
                </label>
              );
            })}
          </div>
          <span className="meta">Ezzio goes by the folder a thing is in. It can't tell that a skill, command or template in one account's folder is about the other's work, so look through the list.</span>
        </>
      )}
      {sections(inventory.items).map((s) => (
        <details key={s.title} open={many || undefined}>
          <summary>{s.title} ({s.items.filter((i) => picked.has(i.id)).length} of {s.items.length})</summary>
          {s.items.map((i) => (
            <label key={i.id} className="row-line">
              <span><input type="checkbox" checked={picked.has(i.id)} onChange={() => onFlip(i.id)} /> {i.label} {i.dir && <span className="meta mono">~/{i.dir}</span>}</span>
              <span className="meta">{many && i.org ? `${name(i.org)} · ` : ""}{count(i.files, i.kind === "plugins" ? "plugin" : i.kind === "accounts" || i.kind === "groups" ? "item" : "file")}</span>
            </label>
          ))}
        </details>
      ))}
      <LeftOutList list={inventory.left_out} />
      <div className="row">
        <button className="btn" onClick={onCancel} disabled={busy}>Cancel</button>
        <button className="btn primary" onClick={onSave} disabled={busy || picked.size === 0}>Save file…</button>
      </div>
    </div>
  );
}

function LeftOutList({ list }: { list: LeftOut[] }) {
  if (list.length === 0) return null;
  return (
    <details>
      <summary>{count(list.length, "thing")} left out</summary>
      {list.map((l) => <div key={l.path} className="row-line wrap"><span className="mono">{l.path}</span><span className="meta">{l.why}</span></div>)}
    </details>
  );
}

function ImportCard({ plan, picked, busy, onFlip, onCancel, onSave }: {
  plan: ImportPlan; picked: Set<string>; busy: boolean; onFlip: (id: string) => void; onCancel: () => void; onSave: () => void;
}) {
  return (
    <div className="card" role="dialog" aria-label="Import setup">
      <strong>Import this setup?</strong>
      <span className="meta">Made {new Date(plan.made_at).toLocaleString()}. Files that get replaced are copied to a backup folder first. Nothing here is deleted.</span>
      {plan.home_from !== plan.home_to && (
        <span className="meta">Paths change from <span className="mono">{plan.home_from}</span> to <span className="mono">{plan.home_to}</span>.</span>
      )}
      <p className="notice">Hooks, skills and scripts can run commands on this computer. Only import a file you made yourself.</p>
      {sections(plan.items).map((s) => (
        <details key={s.title} open>
          <summary>{s.title}</summary>
          {s.items.map((i) => <ImportRow key={i.id} item={i} on={picked.has(i.id)} onFlip={() => onFlip(i.id)} />)}
        </details>
      ))}
      <div className="row">
        <button className="btn" onClick={onCancel} disabled={busy}>Cancel</button>
        <button className="btn primary" onClick={onSave} disabled={busy || picked.size === 0}>Import {count(picked.size, "item")}</button>
      </div>
    </div>
  );
}

function ImportRow({ item, on, onFlip }: { item: PlanItem; on: boolean; onFlip: () => void }) {
  const changed = item.files.filter((f) => f.after !== null);
  return (
    <div>
      <label className="row-line">
        <span><input type="checkbox" checked={on} disabled={!importable(item)} onChange={onFlip} /> {item.label} {item.dir && <span className="meta mono">~/{item.dir}</span>}</span>
        <span className="meta">{changeText(item)}</span>
      </label>
      {changed.length > 0 && (
        <details>
          <summary>See the change</summary>
          {changed.map((f) => (
            <div key={f.path}>
              <span className="meta mono">~/{f.path}</span>
              <div className="diff">
                <div><span className="cap">Now</span><pre>{f.before ?? "(no file)"}</pre></div>
                <div><span className="cap">After</span><pre>{f.after}</pre></div>
              </div>
            </div>
          ))}
        </details>
      )}
    </div>
  );
}

function DoneCard({ result, onClose }: { result: ImportDone; onClose: () => void }) {
  const term = useTerm();
  return (
    <div className="card" role="status">
      <p>Imported {count(result.written, "file")}{result.added > 0 && ` and ${result.added} of Ezzio's own names, rules and groups`}.</p>
      {result.backup && <p className="meta">Replaced files were copied to <span className="mono">{result.backup}</span></p>}
      {result.note && <p className="notice" role="alert">{result.note}</p>}
      {result.failed.length > 0 && (
        <div className="notice" role="alert">
          {count(result.failed.length, "file")} couldn't be written:
          {result.failed.map(([path, why]) => <div key={path}><span className="mono">~/{path}</span> {why}</div>)}
        </div>
      )}
      <strong>Left to do</strong>
      <ol>
        {result.sign_in.length > 0 && <li>Sign in, in a terminal:<Commands lines={result.sign_in.map(([, command]) => command)} /></li>}
        {result.plugin_commands.length > 0 && <li>Get your plugins, in a terminal:<Commands lines={result.plugin_commands} />
          {result.can_install_plugins && <button className="btn" onClick={() => term.open({ kind: "Setup", job: { kind: "plugins" } })}>Run these in a tab</button>}</li>}
        <li>Use Connect… below for each folder that isn't connected yet.</li>
        <li>Set keys and other secrets again by hand. They weren't in the file.</li>
      </ol>
      <div className="row"><button className="btn" onClick={onClose}>Done</button></div>
    </div>
  );
}

function Commands({ lines }: { lines: string[] }) {
  return <div className="diff one"><pre>{lines.join("\n")}</pre></div>;
}
