// Made-up demo data for README screenshots: one Claude account, invented
// projects and sessions. Injected before the app loads; replaces the backend.
(() => {
  const now = Date.now();
  const ago = (min) => new Date(now - min * 60e3).toISOString();
  const ORG = "me";
  const S = (id, title, project, minAgo, extra = {}) => ({ id, title, project, cwd: "/home/sam/code/" + project, last_activity: ago(minAgo), started_at: ago(minAgo + 40), org_ids: [ORG], prompts: 6, running: false, from_archive: false, gone: false, ai_title: null, archived: false, pinned: false, hidden: false, group_ids: [], background: [], unread_n: null, ...extra });
  const sessions = [
    S("s1", "Add dark mode to the settings page", "shop-web", 1, { running: true, prompts: 9 }),
    S("s2", "Fix the flaky checkout test", "shop-web", 3, { running: true, unread_n: 1, prompts: 4 }),
    S("s3", "Document the orders API", "finance-app", 6, { running: true, prompts: 7 }),
    S("s4", "Speed up the product search query", "finance-app", 95, { prompts: 12, pinned: true }),
    S("s5", "Upgrade the blog to React 19", "blog", 60 * 26, { prompts: 15 }),
    S("s6", "Write onboarding email copy", "marketing-site", 60 * 30, { prompts: 5 }),
    S("s7", "Set up CI for pull requests", "shop-web", 60 * 50, { prompts: 8 }),
    S("s8", "Explain the payment retry logic", "finance-app", 60 * 75, { prompts: 3 }),
    S("s9", "Add image upload to product editor", "shop-web", 60 * 24 * 4, { prompts: 21 }),
    S("s10", "Clean up unused CSS", "blog", 60 * 24 * 6, { prompts: 6 }),
    S("s11", "Draft release notes for 2.3", "shop-web", 60 * 24 * 9, { prompts: 4 }),
    S("s12", "Migrate config to TOML", "cli-tools", 60 * 24 * 12, { prompts: 10 }),
  ];
  const detail = {
    turns: [
      { prompt: { kind: "prompt", text: "Add a dark mode toggle to the settings page. Follow the existing theme tokens.", images: 0, at: ago(40) }, items: [
        { kind: "tools", counts: [["Read", 6], ["Grep", 3]] },
        { kind: "edit", path: "src/settings/ThemeToggle.tsx", added: 48, removed: 0 },
        { kind: "edit", path: "src/styles/tokens.css", added: 22, removed: 4 },
        { kind: "command", command: "npm test -- settings", exit: 0, failed: false },
        { kind: "reply", text: "Added a **Dark mode** switch under Settings → Appearance. It uses the existing colour tokens, remembers the choice, and follows the system setting until you pick one. All 18 settings tests pass." } ] },
      { prompt: { kind: "prompt", text: "Nice. Can the toggle also show in the header?", images: 0, at: ago(8) }, items: [
        { kind: "edit", path: "src/layout/Header.tsx", added: 12, removed: 2 },
        { kind: "reply", text: "Done: a small sun/moon button now sits next to your avatar in the header." } ] },
    ],
    subagents: [], archived: false };
  const tab = (id, sid, title) => ({ id, session_id: sid, title, alive: true, exit_code: null, skip_permissions: false, config_dir: "/home/sam/.claude", cwd: "/home/sam/code", started_at: ago(30) });
  const usage = { org: ORG, five_hour: { pct: 34, resets_at: new Date(now + 140 * 60e3).toISOString() }, seven_day: { pct: 52, resets_at: new Date(now + 3 * 864e5).toISOString() }, as_of: ago(1), minutes_left: null, resets_first: true, used_today: 9 };
  const R = {
    setup_state: () => ({ setup_done: true, drives: [], extra_folders: [] }),
    list_accounts: () => [{ org: ORG, name: "Sam", color: "#E8964A", letter: "S", login_dir: "/home/sam/.claude", extra_dirs: [], is_default: true }],
    list_sessions: () => sessions, list_groups: () => [], get_session: () => detail, session_history: () => [],
    list_tabs: () => window.__demoTabs || [], list_unread: () => (window.__demoUnread || []), is_live: () => true, get_skip_permissions: () => false,
    account_usage: () => [usage], session_usage: () => ({ share: 6, range: [4, 9], skills_used: [] }),
    tab_status: () => ({ folder: "shop-web", branch: "feat/dark-mode", model: "Opus 5.5", context_pct: 23, five_hour: usage.five_hour, seven_day: usage.seven_day, minutes_left: null, resets_first: true, skill: null, background: 0, as_of: ago(1), org: ORG, share: 6 }),
    clipboard_recent: () => [{ id: 2, preview: "npm run test -- --watch", chars: 23, at: 0 }, { id: 1, preview: "https://example.com/design/settings", chars: 35, at: 0 }],
    resize_tab: () => null, write_tab: () => null, tab_backlog: () => "", config_dirs: () => [], recent_commands: () => [], list_folder_rules: () => [],
    connect_preview: () => [], can_read_photos: () => true, list_files: () => [
      [1, "s1", "edited", "src/settings/ThemeToggle.tsx", 1800, 48, 0], [2, "s1", "edited", "src/styles/tokens.css", 900, 22, 4],
      [3, "s1", "edited", "src/layout/Header.tsx", 2400, 12, 2], [4, "s2", "paste", "Pasted text (CI log, 212 lines)", 14200, 0, 0],
      [5, "s4", "paste", "Pasted text (slow query plan)", 3100, 0, 0], [6, "s6", "doc", "brand-voice.pdf", 182000, 0, 0],
    ].map(([id, session_id, kind, name, size, added, removed]) => ({ id, session_id, kind, name, origin: null, size, added, removed, message: "", at: ago(id * 30), group_ids: [], why: null, locked: false })), list_links: () => [
      ["s1", "https://github.com/acme/shop-web/pull/214", "Add dark mode toggle #214", "claude", 2],
      ["s2", "https://github.com/acme/shop-web/actions/runs/88231", "CI run: checkout tests", "you", 5],
      ["s4", "https://github.com/acme/finance-app/issues/87", "Search is slow for large catalogs", "you", 100],
      ["s3", "https://developer.mozilla.org/en-US/docs/Web/HTTP/Status/409", "409 Conflict - HTTP | MDN", "web", 7],
      ["s5", "https://react.dev/blog", "React Blog", "web", 1600],
      ["s5", "https://react.dev/reference/react/use", "use - React", "claude", 1620],
      ["s4", "https://www.postgresql.org/docs/current/indexes-types.html", "PostgreSQL: Index Types", "web", 110],
      ["s4", "https://www.postgresql.org/docs/current/sql-explain.html", "PostgreSQL: EXPLAIN", "claude", 115],
      ["s7", "https://docs.github.com/en/actions/using-workflows", "Using workflows - GitHub Docs", "web", 3000],
      ["s6", "https://example.com/brand/voice-guide", "Brand voice guide", "you", 1800],
    ].map(([session_id, url, title, source, m]) => ({ session_id, url, title, source, at: ago(m) })),
    list_projects: () => ({ projects: [], accounts: [], busy: false, notes: [] }), account_for_folder: () => null,
    vault_status: () => ({ has_pin: false, open: false, count: 0, erased: 0, working: false, unreadable: false, wait: 0 }),
    resume_command_for: () => "claude --resume s1",
  };
  window.__demoR = R;
  let n = 0;
  window.__TAURI_INTERNALS__ = { convertFileSrc: () => "data:,", metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
    transformCallback: (cb) => { const id = ++n; (window.__cbs ||= {})[id] = cb; return id; }, unregisterCallback() {},
    invoke: async (c, a) => {
      if (c === "plugin:event|listen") { (window.__evs ||= {})[a.event] = [...((window.__evs || {})[a.event] || []), a.handler]; return ++n; }
      if (c.startsWith("plugin:")) return c.includes("updater") ? null : ++n;
      const f = R[c]; if (!f) (window.__unknown ||= new Set()).add(c);
      return f ? f(a) ?? null : /^list_|recent_commands/.test(c) ? [] : null; } };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__emit = (event, payload) => ((window.__evs || {})[event] || []).forEach((h) => window.__cbs[h]({ event, id: 0, payload }));
})();
