import { useAccounts } from "../accounts/context";
import { WHEN, type ListFilters, type SortBy, type When } from "./model";

type Props = {
  filters: ListFilters;
  onFilters: (f: ListFilters) => void;
  project: string | null;
  projects: string[];
  onProject: (p: string | null) => void;
  sort: SortBy;
  onSort: (s: SortBy) => void;
  // Search results keep their best-match order.
  searching: boolean;
};

// Filters and sort order above the session list. They work together with the
// sidebar's status filters and groups.
export function ListTools({ filters, onFilters, project, projects, onProject, sort, onSort, searching }: Props) {
  const { accounts } = useAccounts();
  const active = filters.org !== null || filters.when !== "any" || project !== null;
  const cls = (on: boolean) => (on ? "pick on" : "pick");
  return (
    <div className="listtools" role="group" aria-label="Filter and sort sessions">
      <select className={cls(filters.org !== null)} aria-label="Account" value={filters.org ?? ""}
        onChange={(e) => onFilters({ ...filters, org: e.target.value || null })}>
        <option value="">All accounts</option>
        {accounts.map((a) => <option key={a.org} value={a.org}>{a.name}</option>)}
      </select>
      <select className={cls(project !== null)} aria-label="Project" value={project ?? ""} onChange={(e) => onProject(e.target.value || null)}>
        <option value="">All projects</option>
        {projects.map((p) => <option key={p} value={p}>{p}</option>)}
      </select>
      <select className={cls(filters.when !== "any")} aria-label="Date" value={filters.when}
        onChange={(e) => onFilters({ ...filters, when: e.target.value as When })}>
        {WHEN.map((w) => <option key={w.id} value={w.id}>{w.label}</option>)}
      </select>
      {active && <button className="linkish" onClick={() => { onFilters({ org: null, when: "any" }); onProject(null); }}>Clear</button>}
      {!searching && (
        <label className="sortby">
          <span className="meta">Sort by</span>
          <select className="pick" value={sort} onChange={(e) => onSort(e.target.value as SortBy)}>
            <option value="updated">Last updated</option>
            <option value="created">Created</option>
          </select>
        </label>
      )}
    </div>
  );
}
