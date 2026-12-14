import { FILTERS, type Filter } from "./model";

type Props = {
  filter: Filter;
  counts: Record<Filter, number>;
  onFilter: (f: Filter) => void;
  projects: { project: string; count: number }[];
  project: string | null;
  onProject: (p: string | null) => void;
};

export function Sidebar({ filter, counts, onFilter, projects, project, onProject }: Props) {
  // Hidden appears only when something is hidden, so it never shows as an empty filter.
  const shown = FILTERS.filter((f) => f.id !== "hidden" || counts.hidden > 0);
  return (
    <aside className="sidebar">
      <nav className="filters" aria-label="Filters">
        {shown.map((f) => (
          <button key={f.id} className={filter === f.id ? "filter on" : "filter"} onClick={() => onFilter(f.id)}>
            <span>{f.label}</span>
            <span className={f.id === "unread" && counts.unread ? "count hot" : "count"}>{counts[f.id]}</span>
          </button>
        ))}
      </nav>
      {projects.length > 0 && (
        <section className="side-section" aria-label="Projects">
          <div className="cap">Projects</div>
          {projects.map((p) => (
            <button
              key={p.project}
              className={project === p.project ? "side-item on" : "side-item"}
              onClick={() => onProject(project === p.project ? null : p.project)}
            >
              <span>{p.project}</span>
              <span className="count">{p.count}</span>
            </button>
          ))}
        </section>
      )}
    </aside>
  );
}
