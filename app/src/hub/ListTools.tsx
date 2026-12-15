import { useAccounts } from "../accounts/context";
import { Dropdown } from "../ui/Dropdown";
import { FILTERS, WHEN, type Filter, type ListFilters, type SortBy, type When } from "./model";

type Props = {
  // Set when the list shows only the sessions that used this skill.
  only: string | null;
  onClearOnly: () => void;
  status: Filter;
  counts: Record<Filter, number>;
  onStatus: (f: Filter) => void;
  filters: ListFilters;
  onFilters: (f: ListFilters) => void;
  project: string | null;
  projects: { project: string; count: number }[];
  onProject: (p: string | null) => void;
  sort: SortBy;
  onSort: (s: SortBy) => void;
  // Search covers every status and keeps its best-match order.
  searching: boolean;
};

// Filters and sort order above the session list; they all work together.
export function ListTools(p: Props) {
  const { accounts } = useAccounts();
  const { filters } = p;
  const active = p.only !== null || (p.status !== "all" && !p.searching) || filters.org !== null || filters.when !== "any" || p.project !== null;
  // Hidden is offered only when something is hidden.
  const statuses = FILTERS.filter((f) => f.id !== "hidden" || p.counts.hidden > 0 || p.status === "hidden");
  return (
    <div className="listtools" role="group" aria-label="Filter and sort sessions">
      {p.only && (
        <button className="dd on" onClick={p.onClearOnly} aria-label={`Stop showing only sessions that used ${p.only}`}>
          <span className="clip">Used {p.only}</span><span aria-hidden="true">×</span>
        </button>
      )}
      {!p.searching && (
        <Dropdown label="Status" value={p.status} active={p.status !== "all"} onChange={(v) => p.onStatus(v as Filter)}
          options={statuses.map((f) => ({ value: f.id, label: f.label, hint: String(p.counts[f.id]) }))} />
      )}
      <Dropdown label="Account" value={filters.org ?? ""} active={filters.org !== null} onChange={(v) => p.onFilters({ ...filters, org: v || null })}
        options={[{ value: "", label: "All accounts" }, ...accounts.map((a) => ({ value: a.org, label: a.name, color: a.color }))]} />
      <Dropdown label="Project" value={p.project ?? ""} active={p.project !== null} onChange={(v) => p.onProject(v || null)}
        options={[{ value: "", label: "All projects" }, ...p.projects.map((x) => ({ value: x.project, label: x.project, hint: String(x.count) }))]} />
      <Dropdown label="Date" value={filters.when} active={filters.when !== "any"} onChange={(v) => p.onFilters({ ...filters, when: v as When })}
        options={WHEN.map((w) => ({ value: w.id, label: w.label }))} />
      {active && (
        <button className="linkish" onClick={() => { p.onClearOnly(); p.onStatus("all"); p.onFilters({ org: null, when: "any" }); p.onProject(null); }}>Clear</button>
      )}
      {!p.searching && (
        <span className="sortby">
          <Dropdown label="Sort by" prefix="Sort" value={p.sort} onChange={(v) => p.onSort(v as SortBy)}
            options={[{ value: "updated", label: "Last updated" }, { value: "created", label: "Created" }]} />
        </span>
      )}
    </div>
  );
}
