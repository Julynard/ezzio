import { Fragment, useEffect, useMemo, useState } from "react";
import { api, type ConfigDirInfo, type SessionRow } from "../api";
import { useAccounts } from "../accounts/context";
import { dateTime } from "../hub/model";
import { useTerm } from "../term/context";
import { Dropdown } from "../ui/Dropdown";
import { act, notify } from "../ui/notify";
import { SIZE_LABEL, TABS, rowsFor, shortPath, sourceLabel, stateLabel, type Skill, type SkillList, type SkillTab } from "./model";
import { SwitchDialog, type Ask } from "./SwitchDialog";

// The first rows of a long list; "Show all" brings the rest.
const FIRST = 12;

export type SkillFocus = { name: string; org: string | null; at: number };

// The Skills tab (mockup Skills.dc.html): an account's skills, how much each
// is used, and turning them on or off.
export function Skills({ query, focus }: { query: string; focus: SkillFocus | null }) {
  const { accounts } = useAccounts();
  const [folders, setFolders] = useState<ConfigDirInfo[]>([]);
  const [picked, setPicked] = useState<string | null>(null);
  const [list, setList] = useState<SkillList | null>(null);
  const [error, setError] = useState("");
  const [tab, setTab] = useState<SkillTab>("recent");
  const [plugin, setPlugin] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [all, setAll] = useState(false);
  const [ask, setAsk] = useState<Ask | null>(null);
  useEffect(() => { api.configDirs().then(setFolders, () => {}); }, []);

  // One choice per signed-in folder: the account's own, then its others.
  const choices = useMemo(() => accounts.filter((a) => a.login_dir).flatMap((a) => [
    { value: a.login_dir!, label: a.name, color: a.color, org: a.org },
    ...a.extra_dirs.map((d) => ({ value: d, label: `${a.name} · ${folders.find((f) => f.path === d)?.label ?? d}`, color: a.color, org: a.org })),
  ]), [accounts, folders]);
  const preferred = accounts.find((a) => a.is_default && a.login_dir)?.login_dir ?? choices[0]?.value ?? null;
  const dir = picked ?? preferred;
  const account = choices.find((c) => c.value === dir)?.label ?? "this account";

  const load = () => { if (dir) api.listSkills(dir).then((l) => { setList(l); setError(""); }, (e) => setError(String(e))); };
  useEffect(() => {
    setList(null);
    setError("");
    setPlugin(null);
    if (!dir) return;
    let live = true;
    api.listSkills(dir).then((l) => live && setList(l), (e) => live && setError(String(e)));
    return () => { live = false; };
  }, [dir]);

  // Opened from a session's "Skills used": show that skill, in the session's
  // account when it is there, else in whichever folder has it.
  useEffect(() => {
    if (!focus || !choices.length) return;
    let live = true;
    setTab("all");
    setAll(true);
    setSelected(focus.name);
    (async () => {
      const order = [...choices].sort((a, b) => Number(b.org === focus.org) - Number(a.org === focus.org));
      for (const c of order) {
        const l = await api.listSkills(c.value).catch(() => null);
        if (!live) return;
        if (l?.skills.some((x) => x.name === focus.name || x.aliases.includes(focus.name))) { setPicked(c.value); return; }
      }
      notify(`${focus.name} isn't installed any more`, "error");
    })();
    return () => { live = false; };
  }, [focus?.at, choices.length > 0]);

  const rows = useMemo(() => rowsFor(list?.skills ?? [], tab, plugin, query), [list, tab, plugin, query]);
  const shown = all || query.trim() ? rows : rows.slice(0, FIRST);
  const current = (list?.skills ?? []).find((s) => s.name === selected || s.aliases.includes(selected ?? "")) ?? rows[0] ?? null;
  useEffect(() => {
    if (focus && list) document.querySelector(".skilltable tr.sel")?.scrollIntoView({ block: "center" });
  }, [list, focus?.at]);

  const toggle = (s: Skill) => {
    const on = s.state === "off";
    if (s.source.kind === "own") setAsk({ what: { kind: "skill", key: s.name }, on, label: s.name });
    if (s.source.kind === "plugin") askPlugin(s.source.key);
  };
  const askPlugin = (key: string) => {
    const p = list?.plugins.find((x) => x.key === key);
    if (p) setAsk({ what: { kind: "plugin", key }, on: !p.on, label: `the ${p.name} plugin`, plugin: p });
  };
  const chosen = list?.plugins.find((p) => p.key === plugin) ?? null;

  if (!dir) return <div className="screen"><p className="meta">No account is signed in yet.</p></div>;
  return (
    <div className="panes">
      <aside className="sidebar">
        <section className="side-section" aria-label="Plugins">
          <div className="cap">From plugins</div>
          {list?.plugins.length === 0 && <span className="meta">No plugins with skills.</span>}
          {list?.plugins.map((p) => (
            <button key={p.key} className={plugin === p.key ? "side-item on" : "side-item"} aria-pressed={plugin === p.key}
              onClick={() => { setPlugin(plugin === p.key ? null : p.key); setTab("all"); setAll(false); }}>
              <span className={p.on ? undefined : "meta"}>{p.name}{p.on ? "" : " · off"}</span><span className="count">{p.skills}</span>
            </button>
          ))}
        </section>
        <p className="meta para">Every skill that is on adds its short description to each new session. Turning unused ones off keeps sessions lighter.</p>
      </aside>

      <main className="listpane">
        <div className="listhead">
          <h1>{chosen ? chosen.name : "Skills"}</h1>
          <span className="row-line">
            {chosen && <button className="btn" onClick={() => askPlugin(chosen.key)}>{chosen.on ? "Turn off plugin" : "Turn on plugin"}</button>}
            <Dropdown field label="Account" value={dir} options={choices} onChange={setPicked} />
          </span>
        </div>
        <div className="skilltabs" role="tablist" aria-label="Skill lists">
          {TABS.map((t) => (
            <button key={t.id} role="tab" aria-selected={tab === t.id} className={tab === t.id ? "on" : undefined} onClick={() => { setTab(t.id); setAll(false); }}>
              {t.label} <span className="meta">{list ? rowsFor(list.skills, t.id, plugin, query).length : ""}</span>
            </button>
          ))}
        </div>
        <div className="skillrows">
          <span className="meta">{TABS.find((t) => t.id === tab)!.note}</span>
          {error && <p className="notice" role="alert">{error}</p>}
          {!list && !error && <p className="meta">Reading skills…</p>}
          {list && rows.length === 0 && <p className="empty">{query.trim() ? `No skill matches “${query.trim()}” here.` : "No skills in this list."}</p>}
          {shown.length > 0 && (
            <div className="skillbox">
              <table className="skilltable">
                <thead><tr><th scope="col">Skill</th><th scope="col">Source</th><th scope="col">Used</th><th scope="col">Last used</th><th scope="col">On</th></tr></thead>
                <tbody>
                  {shown.map((s) => (
                    <tr key={s.file} className={s === current ? "sel" : undefined} onClick={() => setSelected(s.name)}>
                      <td><button className="skillname" aria-pressed={s === current}><span className="mono">{s.name.split(":").map((part, i) => <Fragment key={i}>{i > 0 && <>:<wbr /></>}{part}</Fragment>)}</span><span className="meta clip">{s.description}</span></button></td>
                      <td>{sourceLabel(s)}</td>
                      <td>{s.uses || "–"}</td>
                      <td>{s.last_used ? dateTime(s.last_used).split(",")[0] : "Never"}</td>
                      <td>
                        {s.source.kind === "synced"
                          ? <span className="meta" title="Turned on and off in claude.ai">–</span>
                          : <button role="switch" className="onoff" aria-checked={s.state !== "off"} aria-label={`${s.name} on or off`}
                              onClick={(e) => { e.stopPropagation(); toggle(s); }}><i /></button>}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          {shown.length < rows.length && <button className="btn center" onClick={() => setAll(true)}>Show all {rows.length}</button>}
        </div>
      </main>

      {current ? <SkillDetail key={dir + current.file} skill={current} dir={dir} account={account} /> : <section className="detail" />}
      {ask && <SwitchDialog ask={ask} dir={dir} account={account} onClose={() => setAsk(null)} onDone={load} />}
    </div>
  );
}

function SkillDetail({ skill, dir, account }: { skill: Skill; dir: string; account: string }) {
  const term = useTerm();
  const [used, setUsed] = useState<{ row: SessionRow; at: string | null }[] | null>(null);
  useEffect(() => {
    let live = true;
    Promise.all([api.skillSessions(dir, skill.aliases), api.listSessions()]).then(([ids, rows]) => {
      const byId = new Map(rows.map((r) => [r.id, r]));
      if (live) setUsed(ids.map(([id, at]) => ({ row: byId.get(id)!, at })).filter((u) => u.row && !u.row.hidden));
    }, () => live && setUsed([]));
    return () => { live = false; };
  }, []);
  const times = skill.uses === 0 ? "Not used yet" : `${skill.uses} ${skill.uses === 1 ? "time" : "times"} · last ${dateTime(skill.last_used)}`;
  return (
    <section className="detail" aria-label="Skill detail">
      <span className="cap">{sourceLabel(skill)}</span>
      <h2 className="skilltitle">{skill.name}</h2>
      <p className="para">{skill.description || "No description."}</p>
      <dl className="skillfacts">
        <dt>Used</dt><dd>{times}</dd>
        <dt>Status</dt><dd>{stateLabel(skill, account)}</dd>
        <dt>Size in each session</dt><dd>{SIZE_LABEL[skill.size]}</dd>
        <dt>File</dt><dd className="mono">{shortPath(skill.file)}</dd>
      </dl>
      {used && used.length > 0 && (
        <div className="card">
          <span className="cap">Recent sessions that used it</span>
          {used.slice(0, 3).map((u) => (
            <button key={u.row.id} className="skillsession" onClick={() => term.showSession(u.row.id)}>
              <span className="clip">{u.row.title}</span><span className="meta nowrap">{dateTime(u.at).split(",")[0]}</span>
            </button>
          ))}
        </div>
      )}
      <div className="actions">
        <button className="btn" onClick={() => act(() => api.openSkillFile(skill.file, false), "Opening the file")}>Open {skill.file.split(/[\\/]/).pop()}</button>
        <button className="btn" onClick={() => act(() => api.openSkillFile(skill.file, true), "Opening the folder")}>Show in folder</button>
        {used && used.length > 0 && <button className="btn" onClick={() => term.showSessionsOf(skill.name, used.map((u) => u.row.id))}>All {used.length} sessions using it</button>}
      </div>
      <span className="meta para">
        {skill.source.kind === "own" && "Turning a skill off changes skillOverrides in this account's settings.json. Ezzio shows the change and keeps a backup first."}
        {skill.source.kind === "plugin" && "It comes with a plugin, and Claude Code turns a plugin's skills on and off together."}
        {skill.source.kind === "synced" && "Claude Code syncs it from claude.ai, so it's turned on and off there."}
      </span>
    </section>
  );
}
