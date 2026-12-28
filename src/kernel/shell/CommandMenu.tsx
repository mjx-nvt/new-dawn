import { useLocation, useNavigate } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import { ALL_MODULES, useModules } from "../bridge/modules";
import { useAllViews, useRecents } from "../bridge/navigation";
import { labelInput, useCreateRecord, useObject, useObjects, useSearchRecords } from "../bridge/records";
import { openSettings } from "../bridge/settings";
import { askAssistant } from "../bridge/assistant";
import { useManualWorkflows, useRunWorkflow } from "../bridge/workflows";
import { usePmProjects } from "../bridge/pm";
import { useSearchPm } from "../bridge/pmHome";
import { useSearchPmItems } from "../bridge/pmItems";
import { useEntities, type Entity } from "../bridge/entities";
import { useSearchMeetings } from "../bridge/meetings";
import CreateItem from "../../modules/projects/items/CreateItem";
import { EntityChip } from "./EntityChip";
import styles from "./CommandMenu.module.css";
import { SHORTCUTS } from "./useShortcuts";

interface Entry {
  id: string;
  section: string;
  label: string;
  hint?: string;
  /** A meeting's entity, as a chip after the label. */
  entity?: Entity;
  run: () => void;
}

interface Props {
  open: boolean;
  /** `search` starts in the records; `all` shows everything. */
  mode: "all" | "search";
  /** Text to start from (the toolbar's search field, D-092). */
  initialQuery?: string;
  onClose: () => void;
  onToggleSidebar: () => void;
}

/** Twenty's command menu (D-064, 0.10.7), one for the whole app: recents, records that match,
 *  "Create a …" (then the name — two keystrokes to a new company), go to pages, objects and
 *  views, and the page's actions (edit the record page layout, deleted records, the sidebar,
 *  copy the link, the keyboard shortcuts). Arrows move, ↩ runs, ⌘↩ runs the first, Esc closes. */
export default function CommandMenu({ open, mode, initialQuery, onClose, onToggleSidebar }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const navigate = useNavigate();
  const location = useLocation();
  const [q, setQ] = useState("");
  const [selected, setSelected] = useState(0);
  const [creating, setCreating] = useState<string | null>(null); // an object's singular name
  const [keys, setKeys] = useState(false);
  const [trouble, setTrouble] = useState<string | null>(null);
  // Power K's "Create a work item…" (D-082): the create sheet once the menu has closed.
  const [making, setMaking] = useState<string | null>(null);
  const objects = useObjects();
  const views = useAllViews(open);
  const recents = useRecents(open && !q);
  const hits = useSearchRecords(open ? q : "");
  const modules = useModules().data ?? ALL_MODULES;
  const pmProjects = (usePmProjects().data ?? []).filter((p) => !p.archived_at);
  const pmHits = useSearchPm(q);
  const itemHits = useSearchPmItems(q.trim(), "", modules.projects && open && q.trim().length > 1);
  // Meetings by title, transcript and summary, with their entity; entities by name (D-103).
  const meetingHits = useSearchMeetings(open && q.trim().length > 1 ? q : "");
  const entities = useEntities().data ?? [];
  const createDef = useObject(creating ?? undefined);
  const create = useCreateRecord(creating ?? undefined);
  // Manual workflows (D-068): the global ones run from here; on a record's page, those that
  // take a record of its object run on it.
  const globalWorkflows = useManualWorkflows(null, open);
  const onPath = /^\/crm\/([^/]+)\/([^/]+)$/.exec(location.pathname);
  const pathObject = onPath?.[1];
  const recordObject = (objects.data ?? []).find((o) => o.name_plural === pathObject);
  const recordWorkflows = useManualWorkflows(recordObject?.name_singular, open && !!recordObject);
  const runWorkflow = useRunWorkflow();

  useEffect(() => {
    if (open) {
      dialog.current?.showModal();
      setQ(initialQuery ?? "");
      setSelected(0);
      setCreating(null);
      setKeys(false);
      setTrouble(null);
    } else dialog.current?.close();
  }, [open, initialQuery]);

  const recordObjects = (objects.data ?? []).filter((o) => !o.is_system && o.is_active);
  const path = location.pathname;
  const onRecord = /^\/crm\/[^/]+\/[^/]+$/.test(path);
  const crmTab = path === "/crm" ? (location.search as { tab?: string }).tab : undefined;
  const crmQuery = (location.search as { q?: string }).q;
  const go = (fn: () => void) => () => {
    onClose();
    fn();
  };
  // A few dozen entries, built on every render: no memo, so no stale closure over the callers.
  const entries = ((): Entry[] => {
    const needle = q.trim().toLowerCase();
    const fits = (label: string) => !needle || label.toLowerCase().includes(needle);
    const out: Entry[] = [];
    if (!needle) for (const r of recents.data ?? []) out.push({ id: `recent:${r.record_id}`, section: "Recent", label: r.label, hint: r.object_label, run: go(() => void navigate({ to: "/crm/$object/$recordId", params: { object: r.object, recordId: r.record_id } })) });
    // "Create a company…" ranks above the records when what's typed starts the object's name
    // (⌘K, "co", ↩, the name, ↩ — Twenty's two keystrokes to a new company); else after them.
    const creates: Entry[] = [];
    // A workflow run is made by its workflow, never by hand (D-068).
    const makeable = recordObjects.filter((o) => o.name_singular !== "workflowRun");
    if (modules.crm) for (const o of makeable) {
      const noun = o.label_singular.toLowerCase();
      const label = `Create ${/^[aeiou]/.test(noun) ? "an" : "a"} ${noun}…`;
      if (fits(label) || fits(o.label_singular)) creates.push({ id: `create:${o.id}`, section: "Create", label, run: () => setCreating(o.name_singular) });
    }
    const quick = !!needle && recordObjects.some((o) => o.label_singular.toLowerCase().startsWith(needle) || o.label_plural.toLowerCase().startsWith(needle));
    if (quick) out.push(...creates);
    if (needle.length > 1)
      for (const h of (meetingHits.data ?? []).slice(0, 6)) {
        const m = h.meeting;
        out.push({ id: `meeting:${m.id}`, section: "Meetings", label: m.title, entity: entities.find((e) => e.id === m.entity_id), run: go(() => void navigate({ to: "/meetings/$meetingId", params: { meetingId: m.id }, search: { tab: "transcript" } })) });
      }
    if (needle)
      for (const e of entities.filter((e) => fits(e.name)))
        out.push({ id: `entity:${e.id}`, section: "Entities", label: e.name, hint: e.is_default ? "Default" : "Entity", run: go(() => void navigate({ to: "/entities", search: { id: e.id } })) });
    if (needle) for (const h of hits.data ?? []) out.push({ id: `hit:${h.record_id}`, section: "Records", label: h.label || "Unnamed", hint: h.object_plural, run: go(() => void navigate({ to: "/crm/$object/$recordId", params: { object: h.object_plural, recordId: h.record_id } })) });
    // Plane's Power K (D-082): work items by key or title, then projects, cycles, modules and
    // pages by name.
    if (needle.length > 1 && modules.projects) {
      for (const i of (itemHits.data ?? []).slice(0, 8))
        out.push({ id: `item:${i.id}`, section: "Work items", label: `${i.key} ${i.name}`, hint: i.state_name, run: go(() => void navigate({ to: "/projects/$projectId", params: { projectId: i.project_id }, search: { tab: "items", peek: i.id } })) });
      for (const h of pmHits.data ?? []) {
        const search = h.kind === "cycle" ? { tab: "cycles", cycle: h.id } : h.kind === "module" ? { tab: "modules", module: h.id } : h.kind === "page" ? { tab: "pages", page: h.id } : {};
        const kind = h.kind.charAt(0).toUpperCase() + h.kind.slice(1);
        out.push({ id: `pm:${h.kind}:${h.id}`, section: "Projects", label: h.label, hint: h.kind === "project" ? "Project" : `${kind} · ${h.project_name}`, run: go(() => void navigate({ to: "/projects/$projectId", params: { projectId: h.project_id }, search })) });
      }
    }
    if (!quick) out.push(...creates);
    // A new work item: in the project on screen, else the first open one — the menu closed first.
    const here = /^\/projects\/([^/]+)/.exec(path)?.[1];
    const target = pmProjects.find((p) => p.id === here)?.id ?? pmProjects[0]?.id;
    if (modules.projects && target && (fits("Create a work item…") || fits("New work item"))) out.push({ id: "create:pm-item", section: "Create", label: "Create a work item…", hint: "Projects", run: () => (dialog.current?.close(), onClose(), setMaking(target)) });
    const pages: [string, () => void][] = [
      ["Today", () => void navigate({ to: "/today" })],
      ["Meetings", () => void navigate({ to: "/meetings", search: {} })],
      ["Live", () => void navigate({ to: "/live", search: {} })],
      ["Tasks", () => void navigate({ to: "/tasks" })],
      ...(modules.projects
        ? ([
            ["Projects overview", () => void navigate({ to: "/projects/home", search: {} })],
            ["Your work", () => void navigate({ to: "/projects/your-work", search: {} })],
            ["Inbox", () => void navigate({ to: "/projects/inbox", search: {} })],
            ["Drafts", () => void navigate({ to: "/projects/drafts" })],
            ["Work item views", () => void navigate({ to: "/projects/views", search: {} })],
            ["Active cycles", () => void navigate({ to: "/projects/cycles" })],
            ["Analytics", () => void navigate({ to: "/projects/analytics", search: {} })],
            ["Archives", () => void navigate({ to: "/projects/archives", search: {} })],
            ["All projects", () => void navigate({ to: "/projects" })],
          ] as [string, () => void][])
        : []),
      ...(modules.projects ? ([["Inbox: emails", () => void navigate({ to: "/projects/inbox", search: {} })]] as [string, () => void][]) : []),
      ["Settings", () => void openSettings("general")],
      ["Meeting types", () => void openSettings("types")],
      ["People: names and spellings", () => void openSettings("people")],
      ["Vocabulary", () => void openSettings("vocabulary")],
      ["Agents", () => void openSettings("agents")],
      ["Entities", () => void navigate({ to: "/entities" })],
      ["Settings: entities", () => void openSettings("entities")],
    ];
    for (const [label, fn] of pages) if (fits(label)) out.push({ id: `page:${label}`, section: "Go to", label, run: go(fn) });
    if (modules.crm) {
      for (const o of recordObjects) if (fits(o.label_plural)) out.push({ id: `object:${o.id}`, section: "Go to", label: o.label_plural, hint: "CRM", run: go(() => void navigate({ to: "/crm", search: { tab: o.name_plural } })) });
      for (const v of views.data ?? []) if (needle && (fits(v.name) || fits(v.object_label))) out.push({ id: `view:${v.id}`, section: "Views", label: v.name, hint: v.object_label, run: go(() => void navigate({ to: "/crm", search: { tab: v.object, view: v.id } })) });
    }
    // The assistant (D-070): a chat of its own, or about the record on screen.
    if (modules.crm && (fits("Ask AI") || fits("Ask the assistant"))) out.push({ id: "action:ask", section: "Actions", label: "Ask AI", hint: "the local model", run: go(() => askAssistant()) });
    // Not on a workflow, a run or a dashboard: the assistant doesn't work on those (D-070).
    const askable = recordObject && !["workflow", "workflowRun", "dashboard"].includes(recordObject.name_singular);
    if (modules.crm && askable && onPath?.[2] && fits(`Ask AI about this ${recordObject.label_singular.toLowerCase()}`)) {
      const id = onPath[2];
      out.push({ id: "action:ask-record", section: "Actions", label: `Ask AI about this ${recordObject.label_singular.toLowerCase()}`, run: go(() => askAssistant({ object: recordObject.name_singular, id, objectLabel: recordObject.label_singular.toLowerCase() })) });
    }
    // The menu stays open until a run has started, so a refusal shows here.
    const runIt = (workflowId: string) => () =>
      runWorkflow.mutate(
        { workflowId, recordIds: [] },
        {
          onSuccess: (ids) => {
            onClose();
            if (ids[0]) void navigate({ to: "/crm/$object/$recordId", params: { object: "workflowRuns", recordId: ids[0] }, search: {} });
          },
          onError: (e: Error) => setTrouble(e.message),
        },
      );
    for (const w of globalWorkflows.data ?? []) if (fits(`Run ${w.name}`) || fits("Run workflow")) out.push({ id: `run:${w.workflow_id}`, section: "Workflows", label: `Run ${w.name}`, run: runIt(w.workflow_id) });
    for (const w of recordWorkflows.data ?? []) {
      const label = `Run ${w.name} on this ${recordObject?.label_singular.toLowerCase() ?? "record"}`;
      if (fits(label) || fits("Run workflow")) out.push({ id: `run-on:${w.workflow_id}`, section: "Workflows", label, run: go(() => window.dispatchEvent(new CustomEvent("newdawn:run-workflow", { detail: w.workflow_id }))) });
    }
    if (path.startsWith("/crm/dashboards/") && fits("Duplicate dashboard")) out.push({ id: "action:duplicate-dashboard", section: "Actions", label: "Duplicate dashboard", run: go(() => window.dispatchEvent(new CustomEvent("newdawn:duplicate-dashboard"))) });
    if (onRecord && fits("Edit record page layout")) out.push({ id: "action:layout", section: "Actions", label: "Edit record page layout", run: go(() => window.dispatchEvent(new CustomEvent("newdawn:edit-layout"))) });
    if (crmTab && crmTab !== "commitments" && fits("Deleted records")) out.push({ id: "action:deleted", section: "Actions", label: "Deleted records", hint: crmTab, run: go(() => window.dispatchEvent(new CustomEvent("newdawn:show-deleted"))) });
    // Import / export (D-065): the sheet and the export are the CRM page's, reached by URL state.
    if (crmTab && crmTab !== "commitments" && fits("Export view")) out.push({ id: "action:export", section: "Actions", label: "Export view", hint: "CSV", run: go(() => void navigate({ to: "/crm", search: { tab: crmTab, ...(crmQuery ? { q: crmQuery } : {}), export: true } })) });
    if (modules.crm) for (const o of makeable) {
      const label = `Import ${o.label_plural.toLowerCase()} from a file…`;
      if (fits(label) || fits("Import records")) out.push({ id: `import:${o.id}`, section: "Actions", label, run: go(() => void navigate({ to: "/crm", search: { tab: o.name_plural, import: true } })) });
    }
    if (fits("Collapse sidebar") || fits("Expand sidebar")) out.push({ id: "action:sidebar", section: "Actions", label: "Collapse or expand the sidebar", hint: "⌃⌘S", run: go(onToggleSidebar) });
    if (fits("Copy link to page")) out.push({ id: "action:link", section: "Actions", label: "Copy link to page", run: go(() => void navigator.clipboard.writeText(window.location.href).catch(() => undefined)) });
    if (fits("Keyboard shortcuts")) out.push({ id: "action:keys", section: "Actions", label: "Keyboard shortcuts", run: () => setKeys(true) });
    return out;
  })();

  useEffect(() => setSelected(0), [q]);
  const run = (entry: Entry | undefined) => entry?.run();
  const submitCreate = () => {
    const def = createDef.data;
    const name = q.trim();
    if (!def || !name) return;
    setTrouble(null);
    create.mutate(labelInput(def, name), {
      onSuccess: (made) => {
        const id = made && typeof made === "object" && typeof (made as { id?: unknown }).id === "string" ? (made as { id: string }).id : "";
        onClose();
        if (id) void navigate({ to: "/crm/$object/$recordId", params: { object: def.meta.name_plural, recordId: id } });
      },
      onError: (e: Error) => setTrouble(e.message),
    });
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Escape") {
      e.preventDefault();
      if (creating || keys) {
        setCreating(null);
        setKeys(false);
        setQ("");
      } else onClose();
      return;
    }
    if (creating) {
      if (e.key === "Enter") {
        e.preventDefault();
        submitCreate();
      }
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setSelected((s) => Math.min(s + 1, Math.max(0, entries.length - 1)));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSelected((s) => Math.max(0, s - 1));
    } else if (e.key === "Enter") {
      e.preventDefault();
      run(e.metaKey ? entries[0] : entries[selected]);
    }
  };
  const sections = [...new Set(entries.map((e) => e.section))];
  const picked = creating ? recordObjects.find((o) => o.name_singular === creating) : undefined;

  return (
    <>
    {making && <CreateItem projectId={making} onClose={() => setMaking(null)} />}
    <dialog ref={dialog} className={`glass sheet ${styles.menu}`} aria-label="Command menu" onClose={onClose} onCancel={(e) => { e.preventDefault(); onClose(); }} onKeyDown={onKeyDown}>
      <div className={styles.inputRow}>
        {picked && <span className="chip chipPrimary">New {picked.label_singular.toLowerCase()}</span>}
        <input
          className={styles.input}
          autoFocus
          aria-label={picked ? `Name of the new ${picked.label_singular.toLowerCase()}` : "Search or type a command"}
          placeholder={picked ? `${picked.label_singular} name, then ↩` : mode === "search" ? "Search records…" : "Search, create, go to…"}
          value={q}
          onChange={(e) => setQ(e.target.value)}
        />
        {!creating && <kbd className={styles.kbd}>esc</kbd>}
      </div>
      {trouble && (
        <p className="formError" role="alert">
          {trouble}
        </p>
      )}
      {keys ? (
        <div className={styles.keys}>
          <p className={styles.section}>Keyboard shortcuts</p>
          {SHORTCUTS.map((s) => (
            <div key={s.keys} className={styles.keyRow}>
              <span className={styles.keyWhat}>{s.what}</span>
              <kbd className={styles.kbd}>{s.keys}</kbd>
            </div>
          ))}
        </div>
      ) : creating ? (
        <p className="fieldHint">Type the name and press ↩ — the record opens on its page. Esc goes back.</p>
      ) : (
        <div className={styles.list} role="listbox" aria-label="Results">
          {entries.length ? (
            sections.map((section) => (
              <div key={section}>
                <p className={styles.section}>{section}</p>
                {entries
                  .filter((e) => e.section === section)
                  .map((e) => {
                    const i = entries.indexOf(e);
                    return (
                      <button key={e.id} type="button" role="option" aria-selected={i === selected} className={i === selected ? `${styles.row} ${styles.rowSelected}` : styles.row} onMouseEnter={() => setSelected(i)} onClick={e.run}>
                        <span className={styles.rowLabel}>{e.label}</span>
                        {e.entity && <EntityChip entity={e.entity} />}
                        {e.hint && <span className={styles.rowHint}>{e.hint}</span>}
                      </button>
                    );
                  })}
              </div>
            ))
          ) : (
            <p className="ghostText">{hits.isFetching ? "Searching…" : "Nothing matches"}</p>
          )}
        </div>
      )}
    </dialog>
    </>
  );
}
