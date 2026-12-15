import { useState } from "react";
import { dateTime } from "../hub/model";
import { useTerm } from "../term/context";
import { copyLink, openLink } from "./actions";
import { FROM, groupLinks, linkTitle, shortUrl, type Link, type LinkRow, type SessionInfo } from "./model";

const FIRST = 6;

export function Links({ rows, sessions }: { rows: LinkRow[]; sessions: Map<string, SessionInfo> }) {
  return (
    <div className="linkgroups">
      {groupLinks(rows).map((g) => <Site key={g.site} site={g.site} links={g.links} sessions={sessions} />)}
      <span className="meta para">Links are collected from your prompts, Claude's replies and its web lookups. Titles come from the session; Ezzio never visits a link unless you open it.</span>
    </div>
  );
}

function Site({ site, links, sessions }: { site: string; links: Link[]; sessions: Map<string, SessionInfo> }) {
  const [all, setAll] = useState(false);
  const term = useTerm();
  return (
    <section className="linksite">
      <h2><span className="badge siteletter" aria-hidden="true">{site[0]}</span>{site}<span className="meta">{links.length}</span></h2>
      {(all ? links : links.slice(0, FIRST)).map((l) => {
        const s = sessions.get(l.sessions[0]);
        return (
          <div key={l.url} className="linkrow">
            <span className="linktext">
              <span className="clip">{linkTitle(l)}</span>
              <span className="mono clip link">{shortUrl(l.url)}</span>
            </span>
            <span className="meta linkfrom">
              {FROM[l.source]} · {s ? <button className="linkish" onClick={() => term.showSession(l.sessions[0])}>{s.title}</button> : "Deleted session"}
              {l.sessions.length > 1 && ` and ${l.sessions.length - 1} more`} · {dateTime(l.at).split(",")[0]}
            </span>
            <span className="chips nowrap">
              <button className="btn slim" onClick={() => openLink(l.url)}>Open</button>
              <button className="btn slim" onClick={() => copyLink(l.url)}>Copy</button>
            </span>
          </div>
        );
      })}
      {links.length > FIRST && <button className="linkish more" onClick={() => setAll(!all)}>{all ? "Show fewer" : `Show all ${links.length}`}</button>}
    </section>
  );
}
