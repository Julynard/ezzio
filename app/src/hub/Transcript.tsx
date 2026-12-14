import type { Item, Turn } from "../api";

function plural(n: number, one: string, many = `${one}s`) {
  return `${n} ${n === 1 ? one : many}`;
}

function contextSummary(i: Extract<Item, { kind: "context" }>) {
  const parts = [];
  if (i.reminders) parts.push(plural(i.reminders, "system reminder"));
  if (i.hooks) parts.push(plural(i.hooks, "hook output"));
  if (i.other) parts.push(plural(i.other, "other note"));
  return parts.join(", ");
}

function Card({ item, onSubagents }: { item: Item; onSubagents?: () => void }) {
  switch (item.kind) {
    case "prompt":
      return (
        <div className="card">
          <div className="cap">You</div>
          <div className="prompt-text">{item.text}</div>
          {item.images > 0 && <span className="meta">{plural(item.images, "image")} pasted</span>}
        </div>
      );
    case "queued":
      return (
        <div className="card">
          <div className="row-line"><span className="pill">Sent while Claude was working</span></div>
          <div className="prompt-text">{item.text}</div>
        </div>
      );
    case "context":
      return (
        <details className="card">
          <summary>Added context · {contextSummary(item)} (hidden)</summary>
          {item.labels.length > 0 && <div className="mono">{item.labels.join(" · ")}</div>}
        </details>
      );
    case "command":
      return (
        <div className="card">
          <div className="row-line">
            <span>Ran command</span>
            <span className={item.failed ? "pill bad" : "pill good"}>
              {item.exit !== null ? `exit ${item.exit}` : item.failed ? "failed" : "no result yet"}
            </span>
          </div>
          <div className="mono clip">{item.command}</div>
        </div>
      );
    case "edit":
      return (
        <div className="card">
          <div className="row-line">
            <span>Edited file</span>
            <span className="mono"><span className="add">+{item.added}</span> <span className="del">−{item.removed}</span></span>
          </div>
          <div className="mono clip">{item.path}</div>
        </div>
      );
    case "tools":
      return <div className="meta tools">Used {item.counts.map(([n, c]) => (c > 1 ? `${n} ×${c}` : n)).join(", ")}</div>;
    case "subagents":
      return (
        <button className="card as-button" onClick={onSubagents} disabled={!onSubagents}>
          <span className="row-line">
            <span>{plural(item.types.length, "sub-agent run")} · {[...new Set(item.types)].join(", ")}</span>
            {onSubagents && <span className="link">Open panel</span>}
          </span>
        </button>
      );
    case "reply":
      return (
        <div className="card">
          <div className="cap">Claude</div>
          <div className="prompt-text reply">{item.text}</div>
        </div>
      );
  }
}

export function TurnView({ turn, onSubagents }: { turn: Turn; onSubagents?: () => void }) {
  return (
    <>
      {turn.prompt && <Card item={turn.prompt} />}
      {turn.items.map((it, i) => <Card key={i} item={it} onSubagents={onSubagents} />)}
    </>
  );
}
