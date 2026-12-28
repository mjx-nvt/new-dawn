import { Link } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import type { ActionItem_Serialize, NameSuspect, SectionKind } from "../../bindings";
import { useSaveNotes, type Meeting } from "../../kernel/bridge/meetings";
import {
  cancelSummary,
  openOllamaApp,
  useCopyEmail,
  useDismissNames,
  useOllamaStatus,
  useApplyCorrections,
  useOpenInMail,
  useRewriteEmail,
  useSummarise,
  useSummary,
  useSummaryError,
  useSummaryProgress,
  useSummaryTranslation,
  useTranslateSummary,
  useUpdateSection,
  type SummaryLang,
  type SummaryProgress,
  type SummaryView,
} from "../../kernel/bridge/summary";
import { useAddActionItemToTasks } from "../../kernel/bridge/tasks";
import { useMeetingTypeTemplates } from "../../kernel/bridge/templates";
import { CheckIcon, SparkleIcon } from "../../kernel/shell/icons";
import MenuButton from "../../kernel/shell/MenuButton";
import AiProgress, { SummaryBar, useNow } from "./AiProgress";
import { useAgents } from "../../kernel/bridge/agents";
import { modelLabel } from "../../kernel/bridge/models";
import { useProfile } from "../../kernel/bridge/profile";
import AttendeesBlock from "./AttendeesBlock";
import NamesSheet from "./NamesSheet";
import { clockMs, foldName, formatClock, formatWhen, SUMMARY_LANGS, summaryLangLabel } from "./format";
import styles from "./SummaryTab.module.css";

// Before the meeting's type is read: the Standard template's sections.
const SKELETON = ["Summary", "Decisions", "Action items", "Open questions", "Discussion"];

/** Executive summary: your notes on top (pinned while you scroll), then the summary with its
 *  highlights and sections — in English, or translated into `lang` (D-046); the email and
 *  attendees on the right, which stay in view too. */
export default function SummaryTab({ meeting, lang, onLang }: { meeting: Meeting; lang?: SummaryLang; onLang: (lang?: SummaryLang) => void }) {
  const summary = useSummary(meeting.id);
  const progress = useSummaryProgress(meeting.id);
  const lastError = useSummaryError(meeting.id);
  const ollama = useOllamaStatus();
  const summarise = useSummarise();
  const writing = !!progress || meeting.status === "summarising";
  const transcribed = ["transcribed", "summarising", "summarised"].includes(meeting.status);
  const agents = useAgents();
  const profile = useProfile();
  // The Summary agent's own model, or the app's (the backend falls back to it when the agent's is gone).
  const agentModel = agents.data?.find((g) => g.agent === "summary")?.model;
  // Claude or Gemini need no Ollama (D-107).
  const ollamaReady = !!ollama.data?.cloud_model || (!!ollama.data?.running && (ollama.data.model_installed || ollama.data.installed.some((m) => m.name === agentModel)));
  // The newest problem wins: a fresh start attempt clears an older job error and vice versa.
  const error = summarise.error ?? lastError ?? summary.error;
  // `reread`: read the transcript again; without it a re-run rewrites from the last reading.
  const run = (deep: boolean, keepEdits: boolean, reread = false) => summarise.mutate({ meetingId: meeting.id, deep, keepEdits, reread });
  const types = useMeetingTypeTemplates();
  const skeleton = types.data?.find((t) => t.id === meeting.meeting_type_id)?.template.sections.map((s) => s.title) ?? SKELETON;
  const busy = writing || summarise.isPending;
  const view = summary.data;

  return (
    <div className={styles.layout}>
      <div className={styles.main}>
        {ollama.data && !ollamaReady && !writing && <OllamaCard running={ollama.data.running} model={ollama.data.model} />}
        {writing && <ProgressCard meetingId={meeting.id} progress={progress} />}
        {error && (
          <p className={styles.error} role="alert">
            {error.message}
          </p>
        )}
        <div className={`card ${styles.asideCard} ${styles.notesPinned}`}>
          <NotesCard key={meeting.id} meeting={meeting} canRun={!!view && ollamaReady && !busy} onRerun={() => run(false, true)} />
        </div>
        {view ? (
          <Sections
            meeting={meeting}
            view={view}
            busy={busy}
            canRun={ollamaReady}
            onRun={run}
            lang={lang}
            otherLang={profile.data?.summary_language ?? "vi"}
            onLang={onLang}
          />
        ) : (
          <>
            {!writing && !summary.isPending && !summary.error && (
              <div className={`card ${styles.empty}`}>
                <div>
                  <p className={styles.emptyTitle}>{transcribed ? "No summary yet" : "Transcript first"}</p>
                  <p className="fieldHint">
                    {transcribed ? "Qwen reads the transcript and your notes, then writes it. About a minute." : "The summary is written once the transcript is ready."}
                  </p>
                </div>
                {transcribed && (
                  <button type="button" className="btn btnPrimary btnAi" aria-busy={busy || undefined} disabled={!ollamaReady || summarise.isPending} onClick={() => run(false, true)}>
                    <SparkleIcon />
                    Write summary
                  </button>
                )}
              </div>
            )}
            {skeleton.map((title, i) => (
              <div key={i} className={styles.section}>
                <h3 className="sectionTitle">{title}</h3>
                <div className={`${styles.slot} ghostCard`} />
              </div>
            ))}
          </>
        )}
      </div>

      <aside className={styles.aside}>
        <EmailCard meeting={meeting} view={view ?? undefined} busy={busy} />
        <div className={`card ${styles.asideCard}`}>
          <AttendeesBlock key={view?.doc.generated_at ?? "none"} meetingId={meeting.id} attendees={view?.doc.attendees ?? []} you={profile.data?.name ?? ""} locked={busy || !view} />
        </div>
        <div className={`card ${styles.asideCard}`}>
          <CorrectionsCard meetingId={meeting.id} canRun={transcribed && ollamaReady && !busy} />
        </div>
      </aside>
    </div>
  );
}

function OllamaCard({ running, model }: { running: boolean; model: string }) {
  const [openFailed, setOpenFailed] = useState(false);
  return (
    <div className={`card ${styles.notice}`}>
      <div>
        <p className={styles.noticeTitle}>{running ? `${model} isn't installed in Ollama` : "Ollama isn't running"}</p>
        <p className="fieldHint">
          {running
            ? "Download it in Settings → Models."
            : openFailed
              ? "Not found in Applications — start it yourself; this page picks it up within seconds."
              : "Summaries are written on this Mac by Qwen through Ollama. Open it and this page picks it up within seconds."}
        </p>
      </div>
      {!running && (
        <button type="button" className="btn btnSecondary btnCompact" onClick={() => void openOllamaApp().then((ok) => setOpenFailed(!ok))}>
          Open Ollama
        </button>
      )}
    </div>
  );
}

function ProgressCard({ meetingId, progress }: { meetingId: string; progress: SummaryProgress | null | undefined }) {
  return (
    <div className={`card ${styles.notice} ${styles.progressCard}`}>
      <div className={styles.progressBody}>
        <p className={`${styles.noticeTitle} aiMark`}>
          <SparkleIcon />
          Summarising
        </p>
        {progress ? <SummaryBar progress={progress} /> : <p className="fieldHint">Starting…</p>}
        <p className="fieldHint">You'll get a notification when it's ready; you can leave this page.</p>
      </div>
      <button type="button" className="btn btnGhost btnCompact" onClick={() => void cancelSummary(meetingId)}>
        Cancel
      </button>
    </div>
  );
}

interface BodyProps {
  meeting: Meeting;
  view: SummaryView;
  busy: boolean;
  canRun: boolean;
  onRun: (deep: boolean, keepEdits: boolean, reread: boolean) => void;
  /** Shown in this language instead of English; `otherLang` is offered when none is. */
  lang?: SummaryLang;
  otherLang: SummaryLang;
  onLang: (lang?: SummaryLang) => void;
}

/** The sections, each editable, with the re-run choice when something was edited. */
function Sections({ meeting, view, busy, canRun, onRun, lang, otherLang, onLang }: BodyProps) {
  const [pendingRun, setPendingRun] = useState<null | boolean>(null); // deep? while choosing keep/discard
  const edited = !!view.edited_at;
  const editedCount = view.doc.sections.filter((s) => s.edited).length;

  function rerun(deep: boolean) {
    if (edited) setPendingRun(deep);
    else onRun(deep, true, true);
  }

  function choose(keepEdits: boolean) {
    if (pendingRun === null) return;
    onRun(pendingRun, keepEdits, true);
    setPendingRun(null);
  }

  return (
    <>
      <div className={styles.sectionsHead}>
        <p className="fieldHint aiMark">
          <SparkleIcon />
          {edited ? `Edited ${formatWhen(view.edited_at ?? view.updated_at)} · written by ${modelLabel(view.model ?? "Qwen")}` : `Written by ${modelLabel(view.model ?? "Qwen")} · ${formatWhen(view.updated_at)}`}
          {view.doc.template && ` · ${view.doc.template}`}
        </p>
        <MenuButton
          className="btn btnCompact btnAi"
          label="Re-run options"
          items={[
            { label: "Re-run", onSelect: () => rerun(false), disabled: busy || !canRun },
            { label: "Deep re-run (thinks first, slower)", onSelect: () => rerun(true), disabled: busy || !canRun },
          ]}
        >
          <SparkleIcon />
          Re-run ▾
        </MenuButton>
      </div>

      {pendingRun !== null && (
        <div className={`card ${styles.notice}`} role="alertdialog" aria-labelledby="rerun-title">
          <div>
            <p id="rerun-title" className={styles.noticeTitle}>
              {editedCount > 0 ? `Keep your ${editedCount === 1 ? "edit" : `${editedCount} edits`}?` : "This summary has older edits"}
            </p>
            <p className="fieldHint">
              {editedCount > 0 ? "Kept sections stay as you wrote them; Qwen rewrites the rest." : "They can't be kept section by section, so a re-run replaces them."}
            </p>
          </div>
          <div className={styles.choice}>
            <button type="button" className="btn btnGhost btnCompact" autoFocus={editedCount === 0} onClick={() => setPendingRun(null)}>
              Cancel
            </button>
            <button type="button" className={`btn btnCompact ${editedCount > 0 ? "btnDanger" : "btnPrimary btnAi"}`} onClick={() => choose(false)}>
              {editedCount === 0 && <SparkleIcon />}
              {editedCount > 0 ? "Discard edits" : "Re-run and replace"}
            </button>
            {editedCount > 0 && (
              <button type="button" className="btn btnPrimary btnCompact btnAi" autoFocus onClick={() => choose(true)}>
                <SparkleIcon />
                Keep my edits
              </button>
            )}
          </div>
        </div>
      )}
      {view.transcript_changed && !busy && <p className={`fieldHint ${styles.stale}`}>The transcript changed since — re-run to use it; your edits are kept.</p>}

      <LanguageBar lang={lang} other={lang ?? otherLang} onLang={onLang} />
      {lang ? <TranslatedSummary meetingId={meeting.id} view={view} lang={lang} /> : <EnglishSummary meeting={meeting} view={view} busy={busy} />}
    </>
  );
}

/** English | the second language (D-046): the summary as written, or its translation; the menu
 *  picks the language while it is shown. */
function LanguageBar({ lang, other, onLang }: { lang?: SummaryLang; other: SummaryLang; onLang: (lang?: SummaryLang) => void }) {
  return (
    <div className={styles.languageBar}>
      <div className="segmented" role="group" aria-label="Summary language">
        <button type="button" aria-pressed={!lang} onClick={() => onLang(undefined)}>
          English
        </button>
        <button type="button" aria-pressed={!!lang} onClick={() => onLang(other)}>
          {summaryLangLabel(other)}
        </button>
      </div>
      {lang && (
        <select className="input" aria-label="Summary language" value={lang} onChange={(e) => onLang(SUMMARY_LANGS.find((l) => l.id === e.target.value)?.id)}>
          {SUMMARY_LANGS.map((l) => (
            <option key={l.id} value={l.id}>
              {l.label}
            </option>
          ))}
        </select>
      )}
    </div>
  );
}

/** The summary translated into `lang` on this Mac — only when asked (Translate), kept per meeting,
 *  marked out of date when the summary changes. Read-only: edits happen in English. */
function TranslatedSummary({ meetingId, view, lang }: { meetingId: string; view: SummaryView; lang: SummaryLang }) {
  const version = `${view.doc.generated_at}|${view.edited_at ?? ""}`;
  const translation = useSummaryTranslation(meetingId, lang, version);
  const translate = useTranslateSummary(meetingId);
  const [startedAt, setStartedAt] = useState(0);
  const label = summaryLangLabel(lang);
  // One translation at a time; its progress and any error belong to the language it was for.
  const running = translate.isPending && translate.variables === lang;
  const busy = translate.isPending;
  const failed = translate.variables === lang ? translate.error : null;
  const t = translation.data;
  const run = () => {
    setStartedAt(Date.now());
    translate.mutate(lang);
  };
  const htmlLang = lang === "zh" ? "zh-Hans" : lang;
  return (
    <>
      {running && (
        <div className={`card ${styles.notice}`}>
          <AiProgress name={`Translation into ${label}`} label={`Translating into ${label} on this Mac`} fraction={null} startedAt={startedAt} etaMs={null} />
        </div>
      )}
      {(failed ?? translation.error) && !running && (
        <p className={styles.error} role="alert">
          {(failed ?? translation.error)?.message}
        </p>
      )}
      {!running && t && (
        <div className={styles.sectionsHead}>
          <p className="fieldHint aiMark">
            <SparkleIcon />
            Translated on this Mac by Apple · {formatWhen(t.translated_at)}
          </p>
          {!t.stale && (
            <button type="button" className="btn btnCompact btnAi" disabled={busy} onClick={run}>
              <SparkleIcon />
              Translate again
            </button>
          )}
        </div>
      )}
      {!running && t?.stale && (
        <div className={`card ${styles.notice}`}>
          <div>
            <p className={styles.noticeTitle}>The summary changed since</p>
            <p className="fieldHint">This {label} version is from before. Translate again to bring it up to date.</p>
          </div>
          <button type="button" className="btn btnPrimary btnCompact btnAi" disabled={busy} onClick={run}>
            <SparkleIcon />
            Translate again
          </button>
        </div>
      )}
      {!running && !t && !translation.isPending && (
        <div className={`card ${styles.empty}`}>
          <div>
            <p className={styles.emptyTitle}>Read this summary in {label}</p>
            <p className="fieldHint">Translated on this Mac by Apple — nothing leaves it. Usually under a minute; the email and minutes stay in English.</p>
          </div>
          <button type="button" className="btn btnPrimary btnAi" disabled={busy} onClick={run}>
            <SparkleIcon />
            Translate
          </button>
        </div>
      )}
      {t ? (
        <div lang={htmlLang}>
          {t.highlights.length > 0 && (
            <div className={`${styles.section} ${styles.highlights}`}>
              <p className="eyebrow">From your notes</p>
              <h3 className="sectionTitle">Highlights</h3>
              <ul className={styles.highlightList}>
                {t.highlights.map((h, i) => (
                  <li key={i}>{h}</li>
                ))}
              </ul>
            </div>
          )}
          {t.sections.map((section, i) => (
            <div key={i} className={styles.section}>
              <h3 className="sectionTitle">{section.title}</h3>
              {t.sections_html[i]?.trim() ? (
                // Rendered in Rust like the English sections (email::to_html: raw HTML escaped, links reduced to text).
                <div className={styles.prose} dangerouslySetInnerHTML={{ __html: t.sections_html[i] ?? "" }} />
              ) : (
                <p className="ghostText">Not yet captured</p>
              )}
            </div>
          ))}
        </div>
      ) : (
        view.doc.sections.map((section, i) => (
          <div key={i} className={styles.section}>
            <h3 className="sectionTitle">{section.title}</h3>
            <div className={`${styles.slot} ghostCard`} />
          </div>
        ))
      )}
    </>
  );
}

/** The summary as written (English): names to confirm, highlights, the editable sections. */
function EnglishSummary({ meeting, view, busy }: { meeting: Meeting; view: SummaryView; busy: boolean }) {
  return (
    <>
      {view.naming && !busy && <NamesCard meetingId={meeting.id} suspects={view.naming.suspects} aiChecked={view.naming.ai_checked} />}

      {/* Summaries before 0.13.3 only: since, your notes' points lead the overview (D-105). */}
      {view.doc.highlights.length > 0 && (
        <div className={`${styles.section} ${styles.highlights}`}>
          <p className="eyebrow">From your notes</p>
          <h3 className="sectionTitle">Highlights</h3>
          <ul className={styles.highlightList}>
            {view.doc.highlights.map((h, i) => (
              <li key={i}>{h}</li>
            ))}
          </ul>
        </div>
      )}

      {view.doc.sections.map((section, index) => (
        <SectionBlock
          key={`${view.doc.generated_at}-${index}`}
          meetingId={meeting.id}
          index={index}
          kind={section.kind}
          edited={section.edited}
          title={section.title}
          markdown={section.markdown}
          html={view.sections_html[index] ?? ""}
          locked={busy}
          untasked={section.kind === "action_items" ? peopleWithoutTasks(view) : []}
          items={section.kind === "action_items" ? view.doc.action_items : undefined}
          timed={
            section.kind === "decisions"
              ? view.doc.decisions.map((d) => ({ text: d.text, at: d.at }))
              : section.kind === "open_questions"
                ? view.doc.open_issues.map((q) => ({ text: q.issue, at: q.at }))
                : undefined
          }
          inTasks={view.in_tasks}
        />
      ))}
    </>
  );
}

/** The naming agent's doubts: how many, open the sheet, or dismiss. */
function NamesCard({ meetingId, suspects, aiChecked }: { meetingId: string; suspects: NameSuspect[]; aiChecked: boolean }) {
  const [open, setOpen] = useState(false);
  const dismiss = useDismissNames(meetingId);
  const n = suspects.length;
  return (
    <div className={`card ${styles.notice}`} role="status">
      <div>
        <p className={`${styles.noticeTitle} aiMark`}>
          <SparkleIcon />
          {n === 1 ? "1 name to confirm" : `${n} names to confirm`}
        </p>
        <p className="fieldHint">
          {suspects
            .slice(0, 4)
            .map((s) => (s.suggestion !== s.heard_as ? `${s.heard_as} → ${s.suggestion}` : s.heard_as))
            .join(" · ")}
          {n > 4 ? " · …" : ""}
          {aiChecked ? "" : " (checked against the people memory only)"}
        </p>
      </div>
      <div className={styles.choice}>
        <button type="button" className="btn btnGhost btnCompact" disabled={dismiss.isPending} onClick={() => dismiss.mutate()}>
          Dismiss
        </button>
        <button type="button" className="btn btnPrimary btnCompact" onClick={() => setOpen(true)}>
          Review names
        </button>
      </div>
      {open && <NamesSheet meetingId={meetingId} suspects={suspects} onClose={() => setOpen(false)} />}
    </div>
  );
}

/** The summary as an email: subject, copy, open in Mail, and a preview on request. */
function EmailCard({ meeting, view, busy }: { meeting: Meeting; view: SummaryView | undefined; busy: boolean }) {
  const copy = useCopyEmail();
  const mail = useOpenInMail();
  const rewrite = useRewriteEmail(meeting.id);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(t);
  }, [copied]);
  const actionError = copy.error ?? mail.error ?? rewrite.error;
  return (
    <div className={`card ${styles.asideCard}`}>
      <p className={styles.asideTitle}>Email</p>
      {view ? <p className={styles.subject}>{view.email_subject}</p> : <p className="ghostText">Not yet captured</p>}
      <p className="fieldHint">{view?.edited_at ? "Edited since the email was written — Rewrite refreshes it." : "A cover note: the minutes attached, the key points in detail. Open in Mail attaches the latest export."}</p>
      <div className={styles.asideActions}>
        <button type="button" className="btn btnPrimary btnCompact" disabled={!view || busy || copy.isPending} onClick={() => copy.mutate({ meetingId: meeting.id }, { onSuccess: () => setCopied(true) })}>
          {copied ? "Copied" : "Copy as email"}
        </button>
        <button type="button" className="btn btnSecondary btnCompact" disabled={!view || busy} onClick={() => mail.mutate({ meetingId: meeting.id })}>
          Open in Mail
        </button>
        <button type="button" className="btn btnCompact btnAi" aria-busy={rewrite.isPending || undefined} disabled={!view || busy || rewrite.isPending} title="The email agent writes the cover note again from the summary as it is now" onClick={() => rewrite.mutate()}>
          <SparkleIcon />
          {rewrite.isPending ? "Writing…" : "Rewrite"}
        </button>
      </div>
      <span className="srOnly" aria-live="polite">
        {copied ? "Email copied to the clipboard" : ""}
      </span>
      {actionError && (
        <p className={styles.error} role="alert">
          {actionError.message}
        </p>
      )}
      {view && (
        <details className={styles.preview}>
          <summary>Preview</summary>
          <p className={styles.previewBody}>{view.email_md}</p>
        </details>
      )}
    </div>
  );
}

interface SectionProps {
  meetingId: string;
  index: number;
  kind: SectionKind;
  edited: boolean;
  title: string;
  markdown: string;
  html: string;
  locked: boolean;
  /** Attendees with no task in the to-do list (shown under Action items). */
  untasked?: string[];
  /** The action items behind the to-do lines (Action items only), and this meeting's tasks in Tasks. */
  items?: ActionItem_Serialize[];
  /** Decisions and open questions with where each was said (D-105). */
  timed?: Timed[];
  inTasks?: string[];
}

interface Timed {
  text: string;
  at: string;
}

// The minutes are rebuilt from these sections' bullets, so the format matters there (D-025).
const FORMAT_HINT: Partial<Record<SectionKind, string>> = {
  key_points: "One “- ” line per point",
  discussion: "“- **Topic**”, then its points as indented “  - ” lines",
  done: "One “- ” line per thing done",
  decisions: "One “- ” line per decision",
  action_items: "“- [ ] **Owner** — task — *due*”, one per line; “- [x] ” when done",
  next_steps: "“- [ ] ” one step per line; “- [x] ” when done",
  open_questions: "One “- ” line per question",
};

function SectionBlock({ meetingId, index, kind, edited, title, markdown, html, locked, untasked = [], items, timed, inTasks = [] }: SectionProps) {
  const [draft, setDraft] = useState<string | null>(null);
  const update = useUpdateSection(meetingId);
  const add = useAddActionItemToTasks(meetingId);
  const lines = toLines(markdown);
  const error = update.error ?? add.error;
  return (
    <div className={styles.section}>
      <div className={styles.sectionHead}>
        <div className={styles.titleRow}>
          <h3 className="sectionTitle">{title}</h3>
          {edited && <span className="chip">Edited</span>}
        </div>
        {draft === null && (
          <button type="button" className={`btn btnGhost btnCompact ${styles.editButton}`} disabled={locked} onClick={() => setDraft(markdown)} aria-label={`Edit ${title}`}>
            Edit
          </button>
        )}
      </div>
      {draft !== null ? (
        <div className={styles.editor}>
          <textarea
            className="input"
            autoFocus
            rows={Math.min(14, Math.max(4, draft.split("\n").length + 1))}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            aria-label={`${title} (Markdown)`}
          />
          {update.error && (
            <p className={styles.error} role="alert">
              {update.error.message}
            </p>
          )}
          <div className={styles.editorActions}>
            <span className="fieldHint">{FORMAT_HINT[kind] ?? "Markdown: “- ” for bullets, **bold**"}</span>
            <button type="button" className="btn btnGhost btnCompact" onClick={() => setDraft(null)}>
              Cancel
            </button>
            <button type="button" className="btn btnPrimary btnCompact" disabled={locked || update.isPending} onClick={() => update.mutate({ index, markdown: draft }, { onSuccess: () => setDraft(null) })}>
              Save
            </button>
          </div>
        </div>
      ) : (kind === "next_steps" || kind === "action_items") && lines.length > 0 ? (
        <>
          <Checklist
            meetingId={meetingId}
            markdown={markdown}
            locked={locked || update.isPending}
            onChange={(next) => update.mutate({ index, markdown: next })}
            // Line k is item k only while the counts agree (a hand edit can add a stray paragraph).
            items={items?.length === lines.length ? items : undefined}
            inTasks={inTasks}
            adding={add.isPending}
            onAdd={(k) => add.mutate(k)}
          />
          {untasked.length > 0 && (
            <p className={`fieldHint ${styles.untasked}`}>
              No task for {untasked.join(", ")}. If one was given a task, add it with Edit or in Corrections.
            </p>
          )}
          {error && (
            <p className={styles.error} role="alert">
              {error.message}
            </p>
          )}
        </>
      ) : !edited && timed?.some((x) => x.at) ? (
        // Written from the list, so line k is item k: each with where it was said.
        <ul className={`${styles.prose} ${styles.timed}`}>
          {timed.map((x, k) => (
            <li key={k}>
              {x.text}
              {x.at && <TimeLink meetingId={meetingId} at={x.at} />}
            </li>
          ))}
        </ul>
      ) : html.trim() ? (
        // Rendered in Rust by pulldown-cmark with raw HTML escaped and links/images reduced to
        // text (email::to_html, tested), so it carries no markup the model could inject.
        <div className={styles.prose} dangerouslySetInnerHTML={{ __html: html }} />
      ) : (
        <p className="ghostText">Not yet captured</p>
      )}
    </div>
  );
}

/** A to-do line of the section's Markdown (an action item, or an older summary's next step). */
interface Line {
  line: number;
  done: boolean;
  text: string;
}

/** Present attendees who own no task: the coverage check under the to-do list (D-038). Only
 *  the attendees — the others the meeting involves needn't have one. */
function peopleWithoutTasks(view: SummaryView): string[] {
  const owners = view.doc.action_items.map((a) => foldName(a.owner)).filter((o) => o && o !== "unassigned");
  return view.doc.attendees
    .filter((a) => a.attending && a.name.trim() && a.attendance !== "Absent")
    .filter((a) => !owners.some((o) => o === foldName(a.name) || o.includes(foldName(a.name)) || foldName(a.name).includes(o)))
    .map((a) => a.name);
}

/** "- [ ] text", "- [x] text", and plain "- text" bullets (older summaries) as to-do lines. */
function toLines(markdown: string): Line[] {
  return markdown.split("\n").flatMap((raw, line) => {
    const m = raw.match(/^[-*]\s+(?:\[( |x|X)\]\s+)?(.+)$/); // top-level lines only
    return m ? [{ line, done: !!m[1] && m[1] !== " ", text: m[2].replace(/\*+/g, "") }] : [];
  });
}

/** Where an item was said, as a link to that line of the transcript (D-105). */
function TimeLink({ meetingId, at }: { meetingId: string; at: string }) {
  const ms = clockMs(at);
  return (
    <Link to="/meetings/$meetingId" params={{ meetingId }} search={{ tab: "transcript", t: ms }} className={styles.at} aria-label={`Said at ${formatClock(ms)}: open the transcript there`}>
      {formatClock(ms)}
    </Link>
  );
}

const WAITING_ON = "Waiting on ";

/** "Owner — task — due": the owner in bold ("Waiting on" before it plain), the due date quieter. */
function LineText({ text }: { text: string }) {
  const parts = text.split(" — ");
  if (parts.length < 2) return <span>{text}</span>;
  const due = parts.length > 2 ? parts[parts.length - 1] : null;
  const task = parts.slice(1, due ? -1 : undefined).join(" — ");
  const waiting = parts[0].startsWith(WAITING_ON);
  return (
    <span>
      {waiting && WAITING_ON}
      <strong>{waiting ? parts[0].slice(WAITING_ON.length) : parts[0]}</strong> — {task}
      {due && <span className={styles.taskDue}> · {due}</span>}
    </span>
  );
}

interface ChecklistProps {
  meetingId: string;
  markdown: string;
  locked: boolean;
  onChange: (markdown: string) => void;
  /** The action item behind each line: then each line ends with "Add to Tasks" or "In Tasks". */
  items?: ActionItem_Serialize[];
  inTasks: string[];
  adding: boolean;
  onAdd: (index: number) => void;
}

/** The to-do list (Action items; Next steps in older summaries): ticking saves the section. */
function Checklist({ meetingId, markdown, locked, onChange, items, inTasks, adding, onAdd }: ChecklistProps) {
  const lines = toLines(markdown);
  const toggle = (line: Line) => {
    const rows = markdown.split("\n");
    rows[line.line] = `- [${line.done ? " " : "x"}] ${rows[line.line].replace(/^\s*[-*]\s+(?:\[( |x|X)\]\s+)?/, "")}`;
    onChange(rows.join("\n"));
  };
  return (
    <ul className={styles.tasks}>
      {lines.map((t, k) => {
        const item = items?.[k];
        return (
          <li key={t.line} className={styles.taskRow}>
            <label className={t.done ? `${styles.task} ${styles.taskDone}` : styles.task}>
              <input type="checkbox" checked={t.done} disabled={locked} onChange={() => toggle(t)} />
              <LineText text={t.text} />
            </label>
            {item?.at && <TimeLink meetingId={meetingId} at={item.at} />}
            {item &&
              (item.task_id && inTasks.includes(item.task_id) ? (
                <Link
                  to="/tasks"
                  className={`btn btnGhost btnCompact ${styles.taskButton}`}
                  aria-label={`In Tasks: ${item.item}`}
                  title="Open Tasks"
                  // The second click of a double-click on "Add to Tasks" lands here: stay on the meeting.
                  onClick={(e) => {
                    if (e.detail > 1) e.preventDefault();
                  }}
                >
                  <CheckIcon />
                  In Tasks
                </Link>
              ) : (
                <button type="button" className={`btn btnGhost btnCompact ${styles.taskButton}`} aria-label={`Add to Tasks: ${item.item}`} disabled={locked || adding} onClick={() => onAdd(k)}>
                  Add to Tasks
                </button>
              ))}
          </li>
        );
      })}
    </ul>
  );
}

function CorrectionsProgress({ startedAt, typical }: { startedAt: number; typical: number | null }) {
  const now = useNow();
  return <AiProgress name="Applying corrections" label="Applying corrections" fraction={null} startedAt={startedAt} etaMs={typical != null ? Math.max(0, typical - (now - startedAt)) : null} />;
}

/** Corrections (D-037): names, titles, terms or facts that are wrong. The corrections agent
 *  patches the summary, the email and the transcript — no full re-run — and remembers the
 *  people and terms for the next transcript. */
function CorrectionsCard({ meetingId, canRun }: { meetingId: string; canRun: boolean }) {
  const [draft, setDraft] = useState("");
  const [startedAt, setStartedAt] = useState(0);
  const apply = useApplyCorrections(meetingId);
  const agents = useAgents();
  const typical = agents.data?.find((a) => a.agent === "corrections")?.last_run?.duration_ms ?? null;
  const done = apply.data;
  return (
    <>
      <p className={`${styles.asideTitle} aiMark`}>
        <SparkleIcon />
        Corrections
      </p>
      <textarea
        className="input"
        rows={4}
        value={draft}
        aria-label="Corrections"
        placeholder={"Dean is Đạt – KTC, Fabrikam Center\nClear Path → ClearPath\nThe go-live was 10 Oct, not 15 Oct"}
        onChange={(e) => setDraft(e.target.value)}
      />
      {apply.isPending ? (
        <CorrectionsProgress startedAt={startedAt} typical={typical} />
      ) : (
        <p className="fieldHint">
          {apply.error
            ? apply.error.message
            : done
              ? `Done: ${done.summary_changes} change${done.summary_changes === 1 ? "" : "s"} in the summary${done.sections_rewritten ? ` (${done.sections_rewritten} section${done.sections_rewritten === 1 ? "" : "s"} rewritten)` : ""}, ${done.transcript_lines} transcript line${done.transcript_lines === 1 ? "" : "s"}; remembered ${done.people_remembered} ${done.people_remembered === 1 ? "person" : "people"} and ${done.terms_learned} term${done.terms_learned === 1 ? "" : "s"}.`
              : "Fixes the summary, email and transcript without a re-run, and remembers the names and terms for the next transcript."}
        </p>
      )}
      <button
        type="button"
        className="btn btnCompact btnAi"
        aria-busy={apply.isPending || undefined}
        disabled={!canRun || !draft.trim() || apply.isPending}
        onClick={() => {
          setStartedAt(Date.now());
          apply.mutate(draft, { onSuccess: () => setDraft("") });
        }}
      >
        <SparkleIcon />
        {apply.isPending ? "Applying…" : "Apply corrections"}
      </button>
    </>
  );
}

/** The owner's notes: saved as you type, read by the next summary run. */
function NotesCard({ meeting, canRun, onRerun }: { meeting: Meeting; canRun: boolean; onRerun: () => void }) {
  const save = useSaveNotes(meeting.id);
  const [draft, setDraft] = useState(meeting.notes_md ?? "");
  const saved = useRef(meeting.notes_md ?? "");
  const latest = useRef(draft);
  const { mutate } = save;

  // Leaving the tab within the debounce still saves.
  useEffect(
    () => () => {
      if (latest.current !== saved.current) mutate(latest.current);
    },
    [mutate],
  );

  useEffect(() => {
    if (draft === saved.current) return;
    const t = setTimeout(() => {
      saved.current = draft;
      mutate(draft);
    }, 800);
    return () => clearTimeout(t);
  }, [draft, mutate]);

  return (
    <>
      <p className={styles.asideTitle}>Your notes</p>
      <textarea
        className="input"
        rows={4}
        value={draft}
        aria-label="Your notes"
        placeholder="Names, who chaired, what the recording missed…"
        onChange={(e) => {
          latest.current = e.target.value;
          setDraft(e.target.value);
        }}
        onBlur={() => {
          // Clicking Re-run right after typing: save now, not after the debounce.
          if (latest.current !== saved.current) {
            saved.current = latest.current;
            mutate(latest.current);
          }
        }}
      />
      <p className="fieldHint">{save.error ? save.error.message : save.isPending ? "Saving…" : "What you note here comes first in the summary."}</p>
      <button
        type="button"
        className="btn btnCompact btnAi"
        disabled={!canRun || !draft.trim()}
        title="Qwen rewrites the summary with your notes as the highlights; your edited sections are kept"
        onClick={() => {
          if (latest.current !== saved.current) {
            saved.current = latest.current;
            mutate(latest.current);
          }
          onRerun();
        }}
      >
        <SparkleIcon />
        Re-run with my notes
      </button>
    </>
  );
}
