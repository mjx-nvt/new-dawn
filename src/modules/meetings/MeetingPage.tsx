import { getRouteApi, Link, useNavigate } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import {
  cancelTranscription,
  useDeleteMeeting,
  useMeeting,
  useMeetingTypes,
  useRenameMeeting,
  useRetranscribe,
  useSetMeetingType,
  useTranscriptionError,
  useTranscriptionProgress,
  type Meeting,
  useSetMeetingFormat,
} from "../../kernel/bridge/meetings";
import { useSetMeetingReference } from "../../kernel/bridge/activity";
import { ALL_MODULES, useModules } from "../../kernel/bridge/modules";
import { useFindProjectUpdates } from "../../kernel/bridge/projects";
import { useFindCrmProposals } from "../../kernel/bridge/crmAgent";
import { useOllamaStatus, useSummarise } from "../../kernel/bridge/summary";
import { useMeetingTypeTemplates } from "../../kernel/bridge/templates";
import { SparkleIcon } from "../../kernel/shell/icons";
import MenuButton from "../../kernel/shell/MenuButton";
import { formatClock, formatWhen, LANGUAGE_LABEL } from "./format";
import styles from "./MeetingPage.module.css";
import MinutesTab from "./MinutesTab";
import { TranscriptionBar } from "./AiProgress";
import StatusChip from "./StatusChip";
import { useSetMeetingEntity, useEntities } from "../../kernel/bridge/entities";
import { EntityPicker } from "../../kernel/shell/EntityChip";
import SummaryTab from "./SummaryTab";
import TranscriptView from "./TranscriptView";
import { usePageTitle } from "../../kernel/shell/pageTitle";
import MinutesSentTick from "./MinutesSentTick";
import ProjectPicker from "./ProjectPicker";

const route = getRouteApi("/shell/meetings/$meetingId");

export const MEETING_TABS = [
  { id: "transcript", label: "Transcript" },
  { id: "summary", label: "Summary" },
  { id: "minutes", label: "Minutes" },
] as const;

export type MeetingTab = (typeof MEETING_TABS)[number]["id"];

/** One meeting: title and facts, the one action for its current step, then
 *  Transcript | Summary | Minutes (the tab lives in the URL). */
export default function MeetingPage() {
  const { meetingId } = route.useParams();
  const { tab, t, lang } = route.useSearch();
  const navigate = useNavigate();
  const meeting = useMeeting(meetingId);
  const progress = useTranscriptionProgress(meetingId);
  const lastError = useTranscriptionError(meetingId);
  const retranscribe = useRetranscribe();
  const summarise = useSummarise();
  const ollama = useOllamaStatus();
  const [renaming, setRenaming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [confirmRetranscribe, setConfirmRetranscribe] = useState(false);
  const setReference = useSetMeetingReference();
  const findUpdates = useFindProjectUpdates();
  const findCrm = useFindCrmProposals();
  const modules = useModules().data ?? ALL_MODULES; // a paused module has no menu item (D-059)
  usePageTitle(meeting.data?.title);

  if (meeting.error) {
    return (
      <div className="page">
        <p className="eyebrow">Meetings</p>
        <h1 className="pageTitle">Meeting not found</h1>
        <p className="pageMeta">It may have been deleted.</p>
        <Link to="/meetings" search={{}} className={`btn btnSecondary ${styles.back}`}>
          Back to meetings
        </Link>
      </div>
    );
  }

  const m = meeting.data;
  const busy = !m || m.status === "recording" || m.status === "transcribing" || m.status === "summarising";
  const ollamaReady = !!ollama.data?.cloud_model || (!!ollama.data?.running && !!ollama.data.model_installed);
  const showTab = (next: MeetingTab) => void navigate({ to: "/meetings/$meetingId", params: { meetingId }, search: { tab: next }, replace: true });
  const error = lastError ?? retranscribe.error ?? summarise.error;

  // The one thing to do next, by where the meeting is.
  const primary = (() => {
    if (!m) return null;
    switch (m.status) {
      case "recorded":
      case "failed":
        return { label: "Transcribe", ai: true, busy: retranscribe.isPending, onClick: () => retranscribe.mutate({ meetingId }), disabled: retranscribe.isPending };
      case "transcribed":
        // The summary waits for the speakers' names (D-109): naming them is the next step.
        if (m.names_wait_until) return { label: "Name speakers", ai: false, busy: false, onClick: () => showTab("transcript"), disabled: false };
        return {
          label: "Write summary",
          ai: true,
          busy: summarise.isPending,
          onClick: () => {
            summarise.mutate({ meetingId, deep: false, keepEdits: true });
            showTab("summary");
          },
          disabled: !ollamaReady || summarise.isPending,
          title: ollamaReady ? undefined : "Ollama isn't running with the text model — see Settings → AI",
        };
      case "summarised":
        return { label: "Export minutes", ai: false, busy: false, onClick: () => showTab("minutes"), disabled: false };
      default:
        return null;
    }
  })();

  return (
    <div className="page">
      <header className={styles.header}>
        <div className={styles.heading}>
          <p className="eyebrow">Meetings</p>
          {renaming && m ? (
            <TitleEditor meetingId={meetingId} title={m.title} onDone={() => setRenaming(false)} />
          ) : (
            <h1 className="pageTitle" title="Double-click to rename" onDoubleClick={() => m && setRenaming(true)}>
              {m?.title ?? ""}
            </h1>
          )}
          {m && (
            <div className={styles.facts}>
              <span className={styles.fact}>{formatWhen(m.held_on)}</span>
              {m.duration_ms != null && <span className={styles.fact}>{formatClock(m.duration_ms)}</span>}
              <span className={styles.fact}>{LANGUAGE_LABEL[m.language]}</span>
              <StatusChip status={m.status} />
              <MeetingEntity meeting={m} />
              {modules.projects && <ProjectPicker meetingId={m.id} projectId={m.project_id} />}
              {<TypePicker meeting={m} />}
              {<FormatPicker meeting={m} />}
              {m.status === "summarised" && <MinutesSentTick meetingId={m.id} sentAt={m.minutes_sent_at} />}
              {m.reference && (
                <span className="chip" title="Model checks compare models with this meeting's transcript and summary">
                  Reference
                </span>
              )}
            </div>
          )}
        </div>
        {m && (
          <div className={styles.actions}>
            {primary && (
              <button
                type="button"
                className={primary.ai ? "btn btnPrimary btnAi" : "btn btnPrimary"}
                aria-busy={primary.busy || undefined}
                disabled={primary.disabled}
                title={primary.title}
                onClick={primary.onClick}
              >
                {primary.ai && <SparkleIcon />}
                {primary.label}
              </button>
            )}
            <MenuButton
              className="btn btnGhost"
              items={[
                { label: "Rename…", onSelect: () => setRenaming(true) },
                {
                  label: m.status === "transcribed" || m.status === "summarised" ? "Transcribe again…" : "Transcribe",
                  onSelect: () => (m.status === "recorded" || m.status === "failed" ? retranscribe.mutate({ meetingId }) : setConfirmRetranscribe(true)),
                  disabled: busy || retranscribe.isPending,
                },
                ...(modules.projects
                  ? [
                      {
                        label: findUpdates.isPending ? "Finding project updates…" : "Find project updates",
                        onSelect: () => findUpdates.mutate(meetingId),
                        disabled: m.status !== "summarised" || findUpdates.isPending,
                        separator: true,
                      },
                    ]
                  : []),
                ...(modules.crm
                  ? [
                      {
                        label: findCrm.isPending ? "Finding CRM proposals…" : "Find CRM proposals",
                        onSelect: () => findCrm.mutate(meetingId),
                        disabled: m.status !== "summarised" || findCrm.isPending,
                        separator: !modules.projects,
                      },
                    ]
                  : []),
                {
                  label: m.reference ? "Stop using as a reference" : "Use as a reference",
                  onSelect: () => setReference.mutate({ meetingId, on: !m.reference }),
                },
                { label: "Delete…", onSelect: () => setDeleting(true), danger: true, disabled: busy, separator: true },
              ]}
            />
          </div>
        )}
      </header>

      {(findUpdates.isPending || findUpdates.data != null || findUpdates.error) && (
        <div className={`card ${styles.notice}`} role="status">
          <p className="fieldHint aiMark">
            <SparkleIcon />{" "}
            {findUpdates.isPending
              ? "Reading this summary against your projects…"
              : findUpdates.error
                ? findUpdates.error.message
                : findUpdates.data
                  ? `${findUpdates.data} project update${findUpdates.data === 1 ? "" : "s"} waiting for you — `
                  : "No project updates in this meeting (or no open projects)."}
            {!findUpdates.isPending && !!findUpdates.data && (
              <Link to="/projects" search={{}}>
                Projects
              </Link>
            )}
          </p>
        </div>
      )}

      {(findCrm.isPending || findCrm.data != null || findCrm.error) && (
        <div className={`card ${styles.notice}`} role="status">
          <p className="fieldHint aiMark">
            <SparkleIcon />{" "}
            {findCrm.isPending
              ? "Reading this summary for the CRM…"
              : findCrm.error
                ? findCrm.error.message
                : findCrm.data
                  ? `${findCrm.data} CRM proposal${findCrm.data === 1 ? "" : "s"} from this meeting wait${findCrm.data === 1 ? "s" : ""} for you — `
                  : "Nothing from this meeting waits for the CRM."}
            {!findCrm.isPending && !!findCrm.data && (
              <Link to="/crm" search={{ tab: "waiting" }}>
                CRM → Waiting for you
              </Link>
            )}
          </p>
        </div>
      )}

      {confirmRetranscribe && (
        <div className={`card ${styles.notice}`} role="alertdialog" aria-labelledby="retranscribe-title">
          <div>
            <p id="retranscribe-title" className={styles.noticeTitle}>
              Transcribe again?
            </p>
            <p className="fieldHint">
              Lines you corrected are replaced — after a live session, so are its lines, their translation and the You / Them labels. The summary stays until you
              re-run it.
            </p>
          </div>
          <div className={styles.noticeActions}>
            <button type="button" className="btn btnGhost btnCompact" autoFocus onClick={() => setConfirmRetranscribe(false)}>
              Cancel
            </button>
            <button
              type="button"
              className="btn btnPrimary btnCompact btnAi"
              onClick={() => {
                setConfirmRetranscribe(false);
                retranscribe.mutate({ meetingId });
              }}
            >
              <SparkleIcon />
              Transcribe again
            </button>
          </div>
        </div>
      )}

      {m?.status === "transcribed" && m.names_wait_until && (
        <div className={`card ${styles.notice}`} role="status">
          <div>
            <p className={styles.noticeTitle}>Name the speakers</p>
            <p className="fieldHint">
              The summary waits for their names, so it says who said what. It starts when the last voice is named — or by itself on {formatWhen(m.names_wait_until)}.
            </p>
          </div>
          <div className={styles.noticeActions}>
            <button
              type="button"
              className="btn btnSecondary btnCompact btnAi"
              disabled={!ollamaReady || summarise.isPending}
              title={ollamaReady ? "Write it now; voices without a name read Speaker 1, 2…" : "Ollama isn't running with the text model — see Settings → AI"}
              onClick={() => {
                summarise.mutate({ meetingId, deep: false, keepEdits: true });
                showTab("summary");
              }}
            >
              <SparkleIcon />
              Skip and summarise
            </button>
          </div>
        </div>
      )}

      {(progress || m?.status === "transcribing") && (
        <div className={`card ${styles.progressCard}`}>
          <div className={styles.progressHead}>
            <p className={styles.noticeTitle}>Transcribing{progress ? ` · ${progress.percent} %` : "…"}</p>
            <button type="button" className="btn btnGhost btnCompact" onClick={() => void cancelTranscription(meetingId)}>
              Cancel
            </button>
          </div>
          {progress ? <TranscriptionBar progress={progress} title={m?.title} /> : <p className="fieldHint">Waiting for the job to report progress</p>}
          <p className="fieldHint">You'll be notified when the transcript is ready.</p>
        </div>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error.message}
        </p>
      )}

      <div className={`segmented ${styles.tabs}`} role="tablist" aria-label="Meeting">
        {MEETING_TABS.map((item) => (
          <button key={item.id} type="button" role="tab" aria-selected={item.id === tab} onClick={() => showTab(item.id)}>
            {item.label}
          </button>
        ))}
      </div>

      <div role="tabpanel">
        {tab === "transcript" && m && <TranscriptView key={m.id} meeting={m} startMs={t} />}
        {tab === "summary" && m && (
          <SummaryTab
            meeting={m}
            lang={lang}
            onLang={(next) => void navigate({ to: "/meetings/$meetingId", params: { meetingId }, search: { tab: "summary", ...(next ? { lang: next } : {}) }, replace: true })}
          />
        )}
        {tab === "minutes" && m && <MinutesTab meeting={m} />}
      </div>
      {deleting && m && <DeleteSheet meetingId={meetingId} title={m.title} onClose={() => setDeleting(false)} />}
    </div>
  );
}

/** Inline title field: Enter saves, Esc cancels. */
function TitleEditor({ meetingId, title, onDone }: { meetingId: string; title: string; onDone: () => void }) {
  const [draft, setDraft] = useState(title);
  const rename = useRenameMeeting(meetingId);
  const save = () => {
    if (draft.trim() === title) return onDone();
    rename.mutate(draft, { onSuccess: onDone });
  };
  return (
    <div className={styles.titleEditor}>
      <input
        className={`input ${styles.titleInput}`}
        autoFocus
        value={draft}
        maxLength={200}
        aria-label="Meeting title"
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.nativeEvent.isComposing) save();
          if (e.key === "Escape") onDone();
        }}
      />
      <button type="button" className="btn btnPrimary btnCompact" disabled={!draft.trim() || rename.isPending} onClick={save}>
        Save
      </button>
      <button type="button" className="btn btnGhost btnCompact" onClick={onDone}>
        Cancel
      </button>
      {rename.error && (
        <p className={styles.error} role="alert">
          {rename.error.message}
        </p>
      )}
    </div>
  );
}

/** Discussion, or one presenter (named when the recording may not say it) — read by the next
 *  transcription (Whisper hears the name) and summary (who said what), D-038. */
function FormatPicker({ meeting }: { meeting: Meeting }) {
  const set = useSetMeetingFormat(meeting.id);
  const presentation = meeting.format === "presentation";
  const [name, setName] = useState(meeting.presenter ?? "");
  useEffect(() => setName(meeting.presenter ?? ""), [meeting.presenter]);
  const save = (p: boolean, presenter: string) => set.mutate({ presentation: p, presenter: presenter.trim() || null });
  return (
    <>
      <select className="input" aria-label="Meeting format" value={presentation ? "presentation" : "discussion"} disabled={set.isPending} onChange={(e) => save(e.target.value === "presentation", name)}>
        <option value="discussion">Discussion</option>
        <option value="presentation">One presenter</option>
      </select>
      {presentation && (
        <input
          className={`input ${styles.presenter}`}
          aria-label="Presenter"
          placeholder="Presenter's name"
          value={name}
          onChange={(e) => setName(e.target.value)}
          onBlur={() => name.trim() !== (meeting.presenter ?? "") && save(true, name)}
          onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && e.currentTarget.blur()}
        />
      )}
      {set.error && (
        <span className={styles.error} role="alert">
          {set.error.message}
        </span>
      )}
    </>
  );
}

/** The meeting's type: picks which Word template its minutes use. */
/** The meeting's entity (D-097): its brand styles the minutes. */
function MeetingEntity({ meeting }: { meeting: Meeting }) {
  const entities = useEntities();
  const setEntity = useSetMeetingEntity();
  return (
    <>
      <EntityPicker
        entities={entities.data ?? []}
        value={meeting.entity_id}
        disabled={setEntity.isPending}
        onChange={(entityId) => setEntity.mutate({ meetingId: meeting.id, entityId })}
      />
      {setEntity.error && (
        <span className={styles.error} role="alert">
          {setEntity.error.message}
        </span>
      )}
    </>
  );
}

function TypePicker({ meeting }: { meeting: Meeting }) {
  const types = useMeetingTypes();
  const templates = useMeetingTypeTemplates();
  const setType = useSetMeetingType(meeting.id);
  const summarise = useSummarise();
  // After a change to a type with other sections: the summary (and so the minutes) rewritten in them.
  const [offer, setOffer] = useState<string | null>(null);
  if (!types.data?.length) return null;
  const templateOf = (id: string | null) => JSON.stringify(templates.data?.find((t) => t.id === id)?.template ?? null);
  function change(id: string | null) {
    const before = templateOf(meeting.meeting_type_id);
    setType.mutate(id, {
      onSuccess: () => setOffer(meeting.status === "summarised" && templateOf(id) !== before ? (types.data?.find((t) => t.id === id)?.name ?? "Standard") : null),
    });
  }
  return (
    <>
      <select
        className="input"
        aria-label="Meeting type"
        value={meeting.meeting_type_id ?? ""}
        disabled={setType.isPending}
        onChange={(e) => change(e.target.value || null)}
      >
        <option value="">No type</option>
        {types.data.map((type) => (
          <option key={type.id} value={type.id}>
            {type.name}
          </option>
        ))}
      </select>
      {setType.error && (
        <span className={styles.error} role="alert">
          {setType.error.message}
        </span>
      )}
      {offer && (
        <>
          <span className="fieldHint">Rewrite the summary as {offer}?</span>
          <button type="button" className="btn btnGhost btnCompact" onClick={() => setOffer(null)}>
            Not now
          </button>
          <button
            type="button"
            className="btn btnCompact btnAi"
            onClick={() => {
              summarise.mutate({ meetingId: meeting.id, deep: false, keepEdits: true });
              setOffer(null);
            }}
          >
            <SparkleIcon />
            Rewrite
          </button>
        </>
      )}
    </>
  );
}

/** Confirm sheet: the recording goes to the Trash; exported minutes stay in the exports folder. */
function DeleteSheet({ meetingId, title, onClose }: { meetingId: string; title: string; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const remove = useDeleteMeeting(meetingId);
  const navigate = useNavigate();
  const close = () => !remove.isPending && onClose();

  useEffect(() => {
    dialog.current?.showModal();
  }, []);

  return (
    <dialog
      ref={dialog}
      className="glass sheet"
      aria-labelledby="delete-title"
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
      onPointerDown={(e) => e.target === e.currentTarget && close()}
    >
      <div className="sheetBody">
        <h2 id="delete-title" className="sheetHeading">
          Delete “{title}”?
        </h2>
        <p className="fieldHint">
          The recording moves to the Trash. The transcript, summary, notes and export list are deleted. Minutes you already
          exported stay in the exports folder, and its tasks stay in Tasks.
        </p>
        {remove.error && (
          <p className="formError" role="alert">
            {remove.error.message}
          </p>
        )}
        <div className="sheetActions">
          <button type="button" className="btn btnGhost" autoFocus onClick={close}>
            Cancel
          </button>
          <button
            type="button"
            className="btn btnDangerFilled"
            disabled={remove.isPending}
            onClick={() => remove.mutate(undefined, { onSuccess: () => void navigate({ to: "/meetings", search: {} }) })}
          >
            Delete meeting
          </button>
        </div>
      </div>
    </dialog>
  );
}
