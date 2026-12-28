import { Link } from "@tanstack/react-router";
import {
  useCancelModelDownload,
  useDeleteModel,
  useModelDownloads,
  useModels,
  useStartModelDownload,
  type DownloadProgress,
  type ModelInfo,
} from "../../kernel/bridge/models";
import { useAiPolicy, useSetAiPolicy } from "../../kernel/bridge/activity";
import { useReadiness } from "../../kernel/bridge/readiness";
import type { AppError } from "../../kernel/bridge/unwrap";
import MenuButton from "../../kernel/shell/MenuButton";
import styles from "./ModelsPanel.module.css";
import CloudChoice from "./CloudChoice";
import { formatMb } from "./TextModels";

const MB = 1024 * 1024;

function formatSize(bytes: number): string {
  return bytes >= 1024 * MB ? `${(bytes / (1024 * MB)).toFixed(2)} GB` : `${Math.round(bytes / MB)} MB`;
}

/** The Whisper models with download / resume / delete (Settings → Advanced, and the welcome steps). */
export function SpeechModels() {
  const models = useModels();
  const { progress, errors } = useModelDownloads();
  return <ModelList models={models.data ?? []} progress={progress} errors={errors} loading={models.isPending} />;
}

/** Settings → AI (plan 0.13.8 S2): where the text jobs run (this Mac, Claude or Gemini, D-107),
 *  what's ready, in plain words, and how the work shares the Mac. The model details are in
 *  Settings → Advanced. */
export default function ModelsPanel() {
  return (
    <>
      <CloudChoice />

      <section className="section">
        <h2 className="sectionTitle">What's ready</h2>
        <p className="sectionSubtitle">What a meeting needs: a transcript, then a summary</p>
        <WhatsReady />
      </section>

      <section className="section">
        <h2 className="sectionTitle">While you work</h2>
        <p className="sectionSubtitle">How transcriptions and summaries share the Mac with you</p>
        <PolicyChoice />
      </section>

      <p className={`fieldHint ${styles.spaced}`}>
        The models themselves, the agents and memory are in{" "}
        <Link to="/settings" search={{ tab: "advanced" }} replace>
          Advanced
        </Link>
        .
      </p>
    </>
  );
}

const SPEECH_ACTION = { download: "Download", resume: "Resume", cancel: "Cancel" } as const;

/** Speech recognition and Writing summaries: Ready, or the one thing to do. */
function WhatsReady() {
  const { loading, speech, text } = useReadiness();
  if (loading) return <div className={`${styles.ghost} ghostCard`} />;

  const speechHint = speech.ready
    ? speech.label
    : speech.downloading
      ? `${speech.label} · ${formatSize(speech.downloadedBytes)} of ${formatSize(speech.sizeBytes)}`
      : speech.action === "resume"
        ? `${speech.label} · paused at ${speech.percent} %`
        : `${speech.label} · ${formatSize(speech.sizeBytes)}. Transcribes on this Mac.`;

  const where = text.mode === "local" ? "On this Mac" : text.mode === "claude" ? "Claude" : "Gemini";
  const textHint = (() => {
    switch (text.problem) {
      case null:
        return text.mode === "local" ? `${where} · ${text.label}` : `${text.label} · key saved`;
      case "no-key":
        return `${text.label} · no key saved. Paste one above.`;
      case "ollama-not-running":
        return "Ollama isn't running. It writes the summaries on this Mac.";
      case "ollama-not-installed":
        return "Ollama isn't installed. Install it (free, from ollama.com), then open it — this page notices.";
      case "model-missing":
        return text.downloading
          ? `${text.label} · ${text.totalMb > 0 ? `${formatMb(text.completedMb)} of ${formatMb(text.totalMb)}` : "starting"}`
          : `${text.label} isn't downloaded yet.`;
    }
  })();

  return (
    <div className="group">
      <div className="groupRow">
        <div className="rowText">
          <p className="rowLabel">Speech recognition</p>
          <p className="rowHint">{speechHint}</p>
          {speech.downloading && <Bar percent={speech.percent} />}
          {speech.error?.message && <p className={styles.error}>{speech.error.message}</p>}
        </div>
        <div className="rowControl">
          {speech.ready ? (
            <span className="chip chipPositive">Ready</span>
          ) : (
            speech.action && (
              <button type="button" className={`btn ${speech.action === "cancel" ? "btnGhost" : "btnSecondary"} btnCompact`} onClick={speech.run}>
                {SPEECH_ACTION[speech.action]}
              </button>
            )
          )}
        </div>
      </div>
      <div className="groupRow">
        <div className="rowText">
          <p className="rowLabel">Writing summaries</p>
          <p className="rowHint">{textHint}</p>
          {text.downloading && <Bar percent={text.totalMb > 0 ? Math.round((text.completedMb / text.totalMb) * 100) : 0} />}
          {text.error && <p className={styles.error}>{text.error.message}</p>}
        </div>
        <div className="rowControl">
          {text.ready ? (
            <span className="chip chipPositive">Ready</span>
          ) : text.problem === "no-key" ? (
            <span className="chip chipWarning">No key</span>
          ) : text.problem === "model-missing" ? (
            <button type="button" className="btn btnSecondary btnCompact" disabled={text.downloading} onClick={text.download}>
              {text.downloading ? "Downloading…" : "Download"}
            </button>
          ) : (
            <button type="button" className="btn btnSecondary btnCompact" onClick={text.openOllama}>
              Open Ollama
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

function Bar({ percent }: { percent: number }) {
  return (
    <div className={styles.progress}>
      <div className={styles.bar}>
        <span style={{ width: `${percent}%` }} />
      </div>
    </div>
  );
}

const PACE_HINT = {
  gentle:
    "While you use the Mac, on battery or when it runs hot: half the processor threads at a lower priority, and the text model leaves memory a minute after a job. Jobs take a little longer.",
  full: "Every core at full priority, whatever else you're doing.",
} as const;

/** The pace of the work you wait for, and when catch-up work (model checks) may run. */
function PolicyChoice() {
  const { data: policy } = useAiPolicy();
  const save = useSetAiPolicy();
  return (
    <>
      <div className="segmented" role="group" aria-label="While you work">
        <button type="button" aria-pressed={policy?.pace === "gentle"} disabled={!policy} onClick={() => policy && save.mutate({ ...policy, pace: "gentle" })}>
          Gentle
        </button>
        <button type="button" aria-pressed={policy?.pace === "full"} disabled={!policy} onClick={() => policy && save.mutate({ ...policy, pace: "full" })}>
          Full speed
        </button>
      </div>
      {policy && <p className={`fieldHint ${styles.hint}`}>{PACE_HINT[policy.pace]}</p>}
      <p className="groupTitle">Catch-up work</p>
      <div className="group">
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Model checks and other work nobody waits for</p>
            <p className="rowHint">Never on battery below 30 %, when the Mac runs hot or is short of memory.</p>
          </div>
          <div className="rowControl">
            <div className="segmented" role="group" aria-label="Catch-up work">
              <button
                type="button"
                aria-pressed={policy?.background_while_working === false}
                disabled={!policy}
                onClick={() => policy && save.mutate({ ...policy, background_while_working: false })}
              >
                When I'm away
              </button>
              <button
                type="button"
                aria-pressed={policy?.background_while_working === true}
                disabled={!policy}
                onClick={() => policy && save.mutate({ ...policy, background_while_working: true })}
              >
                Also while I work
              </button>
            </div>
          </div>
        </div>
      </div>
    </>
  );
}

interface ListProps {
  models: ModelInfo[];
  progress: Record<string, DownloadProgress>;
  errors: Record<string, AppError | null>;
  loading: boolean;
}

function ModelList({ models, progress, errors, loading }: ListProps) {
  if (loading || !models.length) return <div className={`${styles.ghost} ghostCard`} />;
  return (
    <ul className={styles.list}>
      {models.map((model) => (
        <ModelRow key={model.id} model={model} progress={progress[model.id]} error={errors[model.id]} />
      ))}
    </ul>
  );
}

function ModelRow({ model, progress, error }: { model: ModelInfo; progress?: DownloadProgress; error?: AppError | null }) {
  const start = useStartModelDownload();
  const cancel = useCancelModelDownload();
  const remove = useDeleteModel();
  const status = model.status;
  const done = progress?.downloaded ?? (status.state === "partial" ? status.bytes : 0);
  const percent = Math.min(100, (done / model.size_bytes) * 100);
  const failure = start.error ?? remove.error ?? error;

  return (
    <li className={`card ${styles.row}`}>
      <div className={styles.main}>
        <p className={styles.name}>
          {model.label}
          <span className="fieldHint">{formatSize(model.size_bytes)}</span>
          {status.state === "ready" && <span className="chip chipPrimary">Ready</span>}
          {status.state === "partial" && <span className="chip">Paused at {Math.round(percent)} %</span>}
        </p>
        <p className="fieldHint">{model.description}</p>

        {status.state === "downloading" && (
          <div className={styles.progress}>
            <div className={styles.bar}>
              <span style={{ width: `${percent}%` }} />
            </div>
            <span className="fieldHint">
              {formatSize(done)} of {formatSize(model.size_bytes)}
              {progress && ` · ${(progress.bytesPerSec / MB).toFixed(1)} MB/s`}
            </span>
          </div>
        )}
        {failure && failure.message && <p className={styles.error}>{failure.message}</p>}
      </div>

      <div className={styles.actions}>
        {status.state === "downloading" ? (
          <button type="button" className="btn btnGhost btnCompact" onClick={() => cancel.mutate(model.id)}>
            Cancel
          </button>
        ) : status.state !== "ready" ? (
          <button type="button" className="btn btnPrimary btnCompact" onClick={() => start.mutate(model.id)}>
            {status.state === "partial" ? "Resume" : "Download"}
          </button>
        ) : null}
        <MenuButton
          label={`More actions for ${model.label}`}
          items={[
            {
              label: status.state === "partial" ? "Discard download" : "Delete",
              onSelect: () => remove.mutate(model.id),
              danger: true,
              disabled: status.state !== "ready" && status.state !== "partial",
            },
          ]}
        />
      </div>
    </li>
  );
}
