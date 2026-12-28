import { useState } from "react";
import type { SectionKind, TemplateSection_Serialize, Template_Serialize } from "../../bindings";
import { translateTemplateTitles, useSetMeetingTypeTemplate, useSummaryTemplates, type MeetingTypeView } from "../../kernel/bridge/templates";
import styles from "./MeetingTypesPanel.module.css";

type Draft = Template_Serialize;
type Section = TemplateSection_Serialize;

/** What can fill a section; all but "Your own" once per template (the backend checks it too). */
const KINDS: [SectionKind, string][] = [
  ["overview", "Summary paragraph"],
  ["discussion", "Discussion topics"],
  ["decisions", "Decisions"],
  ["action_items", "Action items"],
  ["done", "Done"],
  ["open_questions", "Open questions"],
  ["custom", "Your own"],
];
const MAX_SECTIONS = 8;
const COUNTED: Partial<Record<SectionKind, string>> = { overview: "sentences", discussion: "topics" };

/** The stored template with every field present (older JSON may leave some out). */
function full(t: MeetingTypeView["template"]): Draft {
  return {
    base: t.base,
    signatures: t.signatures ?? false,
    circulation: t.circulation ?? false,
    sections: t.sections.map((s) => ({ title_vi: "", max: 0, instruction: "", list: false, ...s })),
  };
}

const same = (a: Draft, b: Draft) => JSON.stringify(a) === JSON.stringify(b);

/** A meeting type's template (0.13.4, D-106): the sections of its summaries and minutes, in order —
 *  started from a built-in, then renamed, reordered, capped or added to. */
export default function TemplateEditor({ type }: { type: MeetingTypeView }) {
  const builtins = useSummaryTemplates();
  const save = useSetMeetingTypeTemplate();
  const saved = full(type.template);
  const [draft, setDraft] = useState<Draft>(saved);
  const [replacing, setReplacing] = useState<string | null>(null);
  const [translating, setTranslating] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const base = builtins.data?.find((b) => b.id === draft.base);
  const edited = !!base && !same(full(base.template), draft);
  const dirty = !same(draft, saved);

  const sections = (next: Section[]) => setDraft({ ...draft, sections: next });
  const patch = (i: number, change: Partial<Section>) => sections(draft.sections.map((s, k) => (k === i ? { ...s, ...change } : s)));
  const move = (i: number, by: number) => {
    const next = [...draft.sections];
    const [s] = next.splice(i, 1);
    next.splice(i + by, 0, s);
    sections(next);
  };
  const start = (id: string) => {
    const b = builtins.data?.find((x) => x.id === id);
    if (b) setDraft(full(b.template));
    setReplacing(null);
  };

  async function translate() {
    const missing = draft.sections.flatMap((s, i) => (s.title.trim() && !s.title_vi.trim() ? [i] : []));
    if (!missing.length) return;
    setTranslating(true);
    setProblem(null);
    try {
      const vi = await translateTemplateTitles(missing.map((i) => draft.sections[i].title.trim()));
      sections(draft.sections.map((s, i) => (missing.includes(i) ? { ...s, title_vi: vi[missing.indexOf(i)] ?? "" } : s)));
    } catch (e) {
      setProblem((e as { message?: string }).message ?? "The translator didn't answer");
    } finally {
      setTranslating(false);
    }
  }

  const error = problem ?? save.error?.message;
  return (
    <details className={styles.template}>
      <summary>
        <span className={styles.templateLabel}>Summary and minutes</span>
        <span className="fieldHint">
          {base?.name ?? "Standard"}
          {edited ? " (edited)" : ""} — {draft.sections.map((s) => s.title || "Untitled").join(" · ")}
        </span>
      </summary>
      <div className={styles.templateBody}>
        <div className={styles.actions}>
          <label className="field">
            <span className="fieldLabel">Start from</span>
            <select className="input" value={draft.base} onChange={(e) => (edited ? setReplacing(e.target.value) : start(e.target.value))}>
              {builtins.data?.map((b) => (
                <option key={b.id} value={b.id}>
                  {b.name}
                </option>
              ))}
            </select>
          </label>
          {base && <span className="fieldHint">{base.description}</span>}
        </div>
        {replacing && (
          <div className={styles.actions} role="alertdialog" aria-label="Replace the sections">
            <span>Replace your sections with {builtins.data?.find((b) => b.id === replacing)?.name}?</span>
            <button type="button" className="btn btnGhost btnCompact" onClick={() => setReplacing(null)}>
              Cancel
            </button>
            <button type="button" className="btn btnSecondary btnCompact" onClick={() => start(replacing)}>
              Replace
            </button>
          </div>
        )}

        <div className={styles.sections}>
          {draft.sections.map((s, i) => (
            <div key={i} className={styles.sectionRow}>
              <select className="input" aria-label="What fills it" value={s.kind} onChange={(e) => patch(i, { kind: e.target.value as SectionKind })}>
                {KINDS.map(([kind, label]) => (
                  <option key={kind} value={kind} disabled={kind !== "custom" && kind !== s.kind && draft.sections.some((o) => o.kind === kind)}>
                    {label}
                  </option>
                ))}
              </select>
              <input className="input" aria-label="Title" placeholder="Title" maxLength={60} value={s.title} onChange={(e) => patch(i, { title: e.target.value })} />
              <input className="input" aria-label="Vietnamese title" placeholder="Tiêu đề tiếng Việt" maxLength={60} value={s.title_vi} onChange={(e) => patch(i, { title_vi: e.target.value })} />
              <label className={styles.max}>
                <input
                  className="input"
                  type="number"
                  min={0}
                  max={20}
                  aria-label="At most"
                  value={s.max}
                  onChange={(e) => patch(i, { max: Math.max(0, Math.min(20, Number(e.target.value) || 0)) })}
                />
                <span className="fieldHint">{s.max === 0 ? "all" : (COUNTED[s.kind] ?? (s.kind === "custom" && !s.list ? "sentences" : "items"))}</span>
              </label>
              <span className={styles.rowButtons}>
                <button type="button" className="btn btnGhost btnCompact" aria-label="Move up" disabled={i === 0} onClick={() => move(i, -1)}>
                  ↑
                </button>
                <button type="button" className="btn btnGhost btnCompact" aria-label="Move down" disabled={i === draft.sections.length - 1} onClick={() => move(i, 1)}>
                  ↓
                </button>
                <button type="button" className="btn btnDanger btnCompact" disabled={draft.sections.length === 1} onClick={() => sections(draft.sections.filter((_, k) => k !== i))}>
                  Remove
                </button>
              </span>
              {s.kind === "custom" && (
                <div className={styles.custom}>
                  <input
                    className={`input ${styles.grow}`}
                    aria-label="What to look for"
                    placeholder="What to look for, in one line"
                    maxLength={160}
                    value={s.instruction}
                    onChange={(e) => patch(i, { instruction: e.target.value })}
                  />
                  <label className={styles.check}>
                    <input type="checkbox" checked={s.list} onChange={(e) => patch(i, { list: e.target.checked })} />A list
                  </label>
                </div>
              )}
            </div>
          ))}
        </div>

        <div className={styles.actions}>
          <button
            type="button"
            className="btn btnGhost btnCompact"
            disabled={draft.sections.length >= MAX_SECTIONS}
            onClick={() => sections([...draft.sections, { kind: "custom", title: "", title_vi: "", max: 5, instruction: "", list: true }])}
          >
            Add a section
          </button>
          <button type="button" className="btn btnGhost btnCompact" disabled={translating} onClick={() => void translate()}>
            {translating ? "Translating…" : "Translate empty titles"}
          </button>
          <label className={styles.check}>
            <input type="checkbox" checked={draft.signatures} onChange={(e) => setDraft({ ...draft, signatures: e.target.checked })} />
            Signatures
          </label>
          <label className={styles.check}>
            <input type="checkbox" checked={draft.circulation} onChange={(e) => setDraft({ ...draft, circulation: e.target.checked })} />
            Circulation and filing
          </label>
        </div>
        <div className={styles.actions}>
          <button type="button" className="btn btnPrimary btnCompact" disabled={!dirty || save.isPending} onClick={() => save.mutate({ id: type.id, template: draft }, { onSuccess: (list) => setDraft(full(list.find((t) => t.id === type.id)?.template ?? draft)) })}>
            Save
          </button>
          {dirty && (
            <button type="button" className="btn btnGhost btnCompact" onClick={() => setDraft(saved)}>
              Undo changes
            </button>
          )}
          <span className="fieldHint">New summaries use it; change a meeting's type to rewrite an older one.</span>
        </div>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
      </div>
    </details>
  );
}
