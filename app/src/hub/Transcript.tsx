import type { Item, Turn } from "../api";
import { highlight } from "../term/find";

function Marked({ text, mark }: { text: string; mark?: string }) {
  if (!mark) return <>{text}</>;
  return <>{highlight(text, mark).map((p, i) => (p.hit ? <mark key={i}>{p.text}</mark> : <span key={i}>{p.text}</span>))}</>;
}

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

function Card({ item, onSubagents, mark }: { item: Item; onSubagents?: () => void; mark?: string }) {
  switch (item.kind) {
    case "prompt":
      return (
        <div className="card">
          <div className="cap">You</div>
          <div className="prompt-text"><Marked text={item.text} mark={mark} /></div>
          {item.images > 0 && <span className="meta">{plural(item.images, "image")} pasted</span>}
        </div>
      );
    case "queued":
      return (
        <div className="card">
          <div className="row-line"><span className="pill">Sent while Claude was working</span></div>
          <div className="prompt-text"><Marked text={item.text} mark={mark} /></div>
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
          <div className="mono clip"><Marked text={item.command} mark={mark} /></div>
        </div>
      );
    case "edit":
      return (
        <div className="card">
          <div className="row-line">
            <span>Edited file</span>
            <span className="mono"><span className="add">+{item.added}</span> <span className="del">−{item.removed}</span></span>
          </div>
          <div className="mono clip"><Marked text={item.path} mark={mark} /></div>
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
          <div className="prompt-text reply"><Marked text={item.text} mark={mark} /></div>
        </div>
      );
  }
}

export function TurnView({ turn, onSubagents, mark }: { turn: Turn; onSubagents?: () => void; mark?: string }) {
  return (
    <>
      {turn.prompt && <Card item={turn.prompt} mark={mark} />}
      {turn.items.map((it, i) => <Card key={i} item={it} onSubagents={onSubagents} mark={mark} />)}
    </>
  );
}
