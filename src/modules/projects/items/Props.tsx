import { useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { usePmEstimates, usePmLabels, usePmProjects, usePmStates, type PmLabel, type StateGroup } from "../../../kernel/bridge/pm";
import { usePmCycles } from "../../../kernel/bridge/pmCycles";
import { usePmModules } from "../../../kernel/bridge/pmModules";
import { useCreatePmItem, usePmItems, type PmItem, type Priority } from "../../../kernel/bridge/pmItems";
import { usePeople } from "../../../kernel/bridge/people";
import { useEntities, type Entity } from "../../../kernel/bridge/entities";
import { EntityChip } from "../../../kernel/shell/EntityChip";
import { colorOf } from "../../../kernel/charts/Charts";
import { whoName } from "../pm";
import { formatDateTime, formatDay } from "../../../kernel/format/format";
import { GROUP_LABEL, PRIORITIES, type Group, type Property } from "./items";
import styles from "./Items.module.css";

/** The pickers a work item's properties use — in the create form and the item's sidebar
 *  (D-074). Native selects (the app's capsules); chips with ✕ for the lists. */

export function Dot({ color }: { color: string }) {
  return <span className={styles.dot} style={{ background: colorOf(0, color) }} aria-hidden />;
}

export function StatePick({ projectId, value, disabled, onChange }: { projectId: string; value: string | null; disabled?: boolean; onChange: (id: string) => void }) {
  const states = (usePmStates(projectId).data ?? []).filter((s) => s.group !== "triage");
  const groups = [...new Set(states.map((s) => s.group))] as StateGroup[];
  const current = states.find((s) => s.id === value);
  return (
    <span className={styles.pick}>
      {current && <Dot color={current.color} />}
      <select className="input" aria-label="State" value={value ?? ""} disabled={disabled} onChange={(e) => e.target.value && onChange(e.target.value)}>
        {!value && <option value="">The default state</option>}
        {groups.map((g) => (
          <optgroup key={g} label={GROUP_LABEL[g]}>
            {states
              .filter((s) => s.group === g)
              .map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
          </optgroup>
        ))}
      </select>
    </span>
  );
}

export function PriorityPick({ value, disabled, onChange }: { value: Priority; disabled?: boolean; onChange: (p: Priority) => void }) {
  return (
    <select className="input" aria-label="Priority" value={value} disabled={disabled} onChange={(e) => onChange(PRIORITIES.find((p) => p.key === e.target.value)?.key ?? "none")}>
      {PRIORITIES.map((p) => (
        <option key={p.key} value={p.key}>
          {p.label}
        </option>
      ))}
    </select>
  );
}

/** "Urgent", "High"… as a mark in a row (urgent in the negative status colour, none quiet). */
export function PriorityMark({ value }: { value: Priority }) {
  if (value === "none") return null;
  return <span className={`${styles.priority} ${styles[`p_${value}`]}`}>{PRIORITIES.find((p) => p.key === value)?.label}</span>;
}

/** You and the people of the CRM: chips, and an Add… list. */
export function PeoplePick({ label, value, disabled, onChange }: { label: string; value: string[]; disabled?: boolean; onChange: (who: string[]) => void }) {
  const people = usePeople().data ?? [];
  return (
    <span className={styles.chips}>
      {value.map((w) => (
        <span key={w} className="chip">
          {whoName(w, people)}
          <button type="button" className={styles.chipX} aria-label={`Remove ${whoName(w, people)}`} disabled={disabled} onClick={() => onChange(value.filter((x) => x !== w))}>
            ✕
          </button>
        </span>
      ))}
      <select className={`input ${styles.add}`} aria-label={`Add ${label.toLowerCase()}`} value="" disabled={disabled} onChange={(e) => e.target.value && onChange([...value, e.target.value])}>
        <option value="">{value.length ? "Add…" : `No ${label.toLowerCase()} — add…`}</option>
        {!value.includes("me") && <option value="me">You</option>}
        {people
          .filter((p) => !value.includes(p.id))
          .map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
      </select>
    </span>
  );
}

export function LabelPick({ projectId, value, disabled, onChange }: { projectId: string; value: string[]; disabled?: boolean; onChange: (labels: string[]) => void }) {
  const labels = usePmLabels(projectId).data ?? [];
  const groups = labels.filter((l) => !l.parent_id && labels.some((c) => c.parent_id === l.id));
  return (
    <span className={styles.chips}>
      {value.map((id) => {
        const l = labels.find((x) => x.id === id);
        return (
          <span key={id} className="chip">
            {l && <Dot color={l.color} />} {l?.name ?? "A label"}
            <button type="button" className={styles.chipX} aria-label={`Remove ${l?.name ?? "label"}`} disabled={disabled} onClick={() => onChange(value.filter((x) => x !== id))}>
              ✕
            </button>
          </span>
        );
      })}
      <select className={`input ${styles.add}`} aria-label="Add a label" value="" disabled={disabled || !labels.length} onChange={(e) => e.target.value && onChange([...value, e.target.value])}>
        <option value="">{labels.length ? (value.length ? "Add…" : "No labels — add…") : "No labels in this project"}</option>
        {labels
          .filter((l) => !value.includes(l.id) && !groups.some((g) => g.id === l.id))
          .map((l) => (
            <option key={l.id} value={l.id}>
              {l.parent_id ? `${labels.find((g) => g.id === l.parent_id)?.name ?? ""} › ` : ""}
              {l.name}
            </option>
          ))}
      </select>
    </span>
  );
}

export function EstimatePick({ projectId, value, disabled, onChange }: { projectId: string; value: string | null; disabled?: boolean; onChange: (id: string) => void }) {
  const active = (usePmEstimates(projectId).data ?? []).find((e) => e.active);
  if (!active) return <span className="ghostText">No estimates in this project</span>;
  return (
    <select className="input" aria-label="Estimate" value={value ?? ""} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
      <option value="">None</option>
      {active.points.map((p) => (
        <option key={p.id} value={p.id}>
          {p.value}
        </option>
      ))}
    </select>
  );
}

/** A parent among the project's items (not this one). */
export function ParentPick({ projectId, value, self, disabled, onChange }: { projectId: string; value: string | null; self?: string; disabled?: boolean; onChange: (id: string) => void }) {
  const all = usePmItems(projectId).data ?? [];
  // Not the item, nor anything under it at any depth (a loop).
  const under = (i: { parent_id: string | null }): boolean => {
    for (let p = i.parent_id, n = 0; p && n < 50; p = all.find((x) => x.id === p)?.parent_id ?? null, n++) if (p === self) return true;
    return false;
  };
  const items = all.filter((i) => i.id !== self && !under(i));
  return (
    <select className="input" aria-label="Parent" value={value ?? ""} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
      <option value="">No parent</option>
      {items.map((i) => (
        <option key={i.id} value={i.id}>
          {i.key} {i.name}
        </option>
      ))}
    </select>
  );
}

/** A work item's entity: its project's (0.13.1), not the item's own. */
export function useEntityOf(): (i: Pick<PmItem, "project_id">) => Entity | undefined {
  const projects = usePmProjects().data;
  const entities = useEntities(true).data;
  return (i) => {
    const id = projects?.find((p) => p.id === i.project_id)?.entity_id;
    return id ? entities?.find((e) => e.id === id) : undefined;
  };
}

/** The properties a row, a card or a timeline label shows, as the display says. */
export function ItemProps({ item: i, has, labels, who }: { item: PmItem; has: (p: Property) => boolean; labels: PmLabel[]; who: (w: string) => string }) {
  const entity = useEntityOf()(i);
  return (
    <span className={styles.rowProps}>
      {has("entity") && entity && <EntityChip entity={entity} />}
      {has("state") && (
        <span className={styles.prop}>
          <Dot color={i.state_color} /> {i.state_name}
        </span>
      )}
      {has("priority") && <PriorityMark value={i.priority} />}
      {has("labels") &&
        i.labels.map((l) => {
          const label = labels.find((x) => x.id === l);
          return label ? (
            <span key={l} className="chip">
              <Dot color={label.color} /> {label.name}
            </span>
          ) : null;
        })}
      {has("assignees") && i.assignees.length > 0 && <span className={styles.prop}>{i.assignees.map(who).join(", ")}</span>}
      {has("start") && i.start_date && <span className={styles.prop}>From {formatDay(i.start_date, { short: true })}</span>}
      {has("due") && i.target_date && <span className={styles.prop}>Due {formatDay(i.target_date, { short: true })}</span>}
      {has("estimate") && i.estimate_value && <span className="chip">{i.estimate_value}</span>}
      {has("cycle") && i.cycle_name && <span className="chip">↻ {i.cycle_name}</span>}
      {has("modules") &&
        i.modules.map((m) => (
          <span key={m.id} className="chip">
            ▦ {m.name}
          </span>
        ))}
      {has("sub_items") && i.sub_items > 0 && (
        <span className={styles.prop}>
          {i.sub_done}/{i.sub_items - i.sub_cancelled} done
        </span>
      )}
      {has("attachments") && i.attachments > 0 && <span className={styles.prop}>📎 {i.attachments}</span>}
      {has("links") && i.links > 0 && <span className={styles.prop}>🔗 {i.links}</span>}
      {has("created") && <span className={styles.prop}>Created {formatDateTime(i.created_at)}</span>}
      {has("created_by") && <span className={styles.prop}>by {who(i.created_by)}</span>}
      {has("updated") && <span className={styles.prop}>Updated {formatDateTime(i.updated_at)}</span>}
    </span>
  );
}

const composing = (e: ReactKeyboardEvent) => e.nativeEvent.isComposing || e.keyCode === 229;

/** Plane's quick add at a group's end: a title, Enter — the item takes the group's state,
 *  priority, label or assignee (a board's cell: its column's and its row's). */
export function QuickAdd({ projectId, label, value }: { projectId: string; label: string; value: Group["value"] }) {
  const create = useCreatePmItem();
  const [name, setName] = useState("");
  const add = () =>
    name.trim() &&
    create.mutate(
      { project_id: projectId, name, state_id: value.state_id ?? null, priority: value.priority ?? null, assignees: value.assignees ?? [], labels: value.labels ?? [], cycle_id: value.cycle_id ?? null, modules: value.modules ?? [] },
      { onSuccess: () => setName("") },
    );
  return (
    <div className={styles.quick}>
      <input className="input" aria-label={`New work item in ${label}`} placeholder="+ New work item" value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && !composing(e) && add()} />
      {create.error && <span className="formError">{create.error.message}</span>}
    </div>
  );
}

/** A date saved once it's written — WebKit's field changes at every part typed (the year's
 *  digits one by one), so it saves on leaving the field or Enter. */
export function DateField({ label, value, disabled, onSave }: { label: string; value: string | null; disabled: boolean; onSave: (day: string) => void }) {
  return (
    <input
      key={value ?? ""}
      className="input"
      type="date"
      aria-label={label}
      defaultValue={value ?? ""}
      disabled={disabled}
      onBlur={(e) => e.target.value !== (value ?? "") && onSave(e.target.value)}
      onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
    />
  );
}

/** A work item's cycle (D-078): the project's cycles that take work (active, upcoming, drafts)
 *  and the one it is in; "No cycle". */
export function CyclePick({ projectId, value, disabled, onChange }: { projectId: string; value: string | null; disabled?: boolean; onChange: (id: string) => void }) {
  const cycles = (usePmCycles(projectId).data ?? []).filter((c) => c.status !== "completed" || c.id === value);
  return (
    <select className="input" aria-label="Cycle" value={value ?? ""} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
      <option value="">No cycle</option>
      {cycles.map((c) => (
        <option key={c.id} value={c.id} disabled={c.status === "completed"}>
          {c.name}
          {c.status === "completed" ? " (completed)" : ""}
        </option>
      ))}
    </select>
  );
}

/** A work item's modules (D-079): several — the ones it is in (an archived one stays) and the
 *  project's others not archived. */
export function ModulePick({ projectId, value, disabled, onChange }: { projectId: string; value: string[]; disabled?: boolean; onChange: (modules: string[]) => void }) {
  const modules = usePmModules(projectId).data ?? [];
  const open = modules.filter((m) => !m.archived_at && !value.includes(m.id));
  return (
    <span className={styles.chips}>
      {value.map((id) => {
        const m = modules.find((x) => x.id === id);
        return (
          <span key={id} className="chip" title={m?.archived_at ? "Archived — restore the module to take work out" : undefined}>
            {m?.name ?? "A module"}
            <button type="button" className={styles.chipX} aria-label={`Remove ${m?.name ?? "module"}`} disabled={disabled || !!m?.archived_at} onClick={() => onChange(value.filter((x) => x !== id))}>
              ✕
            </button>
          </span>
        );
      })}
      <select className={`input ${styles.add}`} aria-label="Add to a module" value="" disabled={disabled || !open.length} onChange={(e) => e.target.value && onChange([...value, e.target.value])}>
        <option value="">{open.length ? (value.length ? "Add…" : "No module — add…") : "No other modules in this project"}</option>
        {open.map((m) => (
          <option key={m.id} value={m.id}>
            {m.name}
          </option>
        ))}
      </select>
    </span>
  );
}

/** One person — "No one", you, or someone in the people memory (one gone since: by its name). */
export function PersonPick({ label, value, disabled, onChange }: { label: string; value: string | null; disabled?: boolean; onChange: (v: string) => void }) {
  const people = usePeople().data ?? [];
  const gone = !!value && value !== "me" && !people.some((x) => x.id === value);
  return (
    <select className="input" aria-label={label} value={value ?? ""} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
      <option value="">No one</option>
      <option value="me">You</option>
      {gone && value && <option value={value}>{whoName(value, people)}</option>}
      {people.map((x) => (
        <option key={x.id} value={x.id}>
          {x.name}
        </option>
      ))}
    </select>
  );
}
