import { useState, type ReactNode } from "react";
import { useAppInfo } from "../../kernel/bridge/app";
import {
  revealModelsFolder,
  useModels,
  useSetSpeechModel,
  useSetWhisperIdleUnload,
  useSpeechChoices,
  useWhisperIdleUnload,
  type SpeechJob,
} from "../../kernel/bridge/models";
import { useOllamaPull } from "../../kernel/bridge/onboarding";
import { useOllamaStatus, useRemoveOllamaModel } from "../../kernel/bridge/summary";
import MenuButton from "../../kernel/shell/MenuButton";
import AgentsPanel from "../settings/AgentsPanel";
import ModelCheckSection from "./ModelCheck";
import { SpeechModels } from "./ModelsPanel";
import TextModels from "./TextModels";
import styles from "./ModelsPanel.module.css";

export type AdvancedFold = "speech" | "text" | "embed" | "agents" | "check";

/** The fold opened last, per Mac. */
const OPEN_KEY = "settings.advanced.open";

const FOLDS: { id: AdvancedFold; title: string; hint: string; body: () => ReactNode }[] = [
  {
    id: "speech",
    title: "Speech models",
    hint: "Whisper on this Mac: the most accurate model for meetings, the fastest for Live",
    body: () => (
      <>
        <SpeechModels />
        <SpeechChoices />
        <IdleUnload />
      </>
    ),
  },
  {
    id: "text",
    title: "Text models on this Mac",
    hint: "Ollama's models: they write the summaries on this Mac, and Live's translation always",
    body: () => <TextModels />,
  },
  {
    id: "embed",
    title: "Search by meaning",
    hint: "Finds meetings by what was meant, in Vietnamese or English, through Ollama on this Mac",
    body: () => <EmbedModel />,
  },
  {
    id: "agents",
    title: "Agents",
    hint: "What each AI task is told. Edit the text, save, and the next run follows it",
    body: () => <AgentsPanel />,
  },
  {
    id: "check",
    title: "Try a model on your meetings",
    hint: "Compare a model with the one in use on meetings you know, blind, before you switch",
    body: () => <ModelCheckSection />,
  },
];

/** Settings → Advanced (plan 0.13.8 S1): the model details and the agents, each folded; the fold
 *  opened last opens again. New Dawn works without anything here. */
export default function AdvancedPanel({ open: first }: { open?: AdvancedFold }) {
  const [open, setOpen] = useState<string | null>(() => first ?? localStorage.getItem(OPEN_KEY));
  const { data: app } = useAppInfo();
  return (
    <>
      <p className="sectionSubtitle">For tuning. New Dawn works without changing anything here.</p>
      <div className={styles.folds}>
        {FOLDS.map((f) => (
          <details
            key={f.id}
            className={styles.fold}
            open={open === f.id}
            onToggle={(e) => {
              const now = e.currentTarget.open;
              if (now && open !== f.id) {
                setOpen(f.id);
                localStorage.setItem(OPEN_KEY, f.id);
              } else if (!now && open === f.id) {
                setOpen(null);
                localStorage.removeItem(OPEN_KEY);
              }
            }}
          >
            <summary>
              <span className={styles.foldText}>
                <span className="sectionTitle">{f.title}</span>
                <span className="rowHint">{f.hint}</span>
              </span>
            </summary>
            {open === f.id && <div className={styles.foldBody}>{f.body()}</div>}
          </details>
        ))}
      </div>

      <div className={`group ${styles.spaced}`}>
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Models folder</p>
            <p className="rowHint">Files come from Hugging Face at a pinned version and are checked (SHA-256) before use.</p>
          </div>
          <div className="rowControl">
            <button type="button" className="btn btnSecondary btnCompact" onClick={() => void revealModelsFolder()}>
              Show in Finder
            </button>
          </div>
        </div>
        <div className="groupRow">
          <p className="rowLabel">Bundle identifier</p>
          <div className="rowControl">{app?.identifier ? <span className="fieldValue">{app.identifier}</span> : <span className="ghostText">Not yet captured</span>}</div>
        </div>
      </div>
    </>
  );
}

const JOBS: { job: SpeechJob; label: string; hint: string }[] = [
  { job: "meetings", label: "Meetings", hint: "Transcripts after Stop and imports. Automatic: large-v3, the most accurate." },
  { job: "live", label: "Live", hint: "Lines as people speak. Automatic: turbo, twice as fast." },
];

/** Which downloaded model each job uses; "Automatic" follows the job's order. */
function SpeechChoices() {
  const { data: models } = useModels();
  const { data: choices } = useSpeechChoices();
  const save = useSetSpeechModel();
  const ready = (models ?? []).filter((m) => m.status.state === "ready");
  const label = (id: string | null | undefined) => models?.find((m) => m.id === id)?.label ?? "no model downloaded";
  return (
    <>
      <p className="groupTitle">Used for</p>
      <div className="group">
        {JOBS.map(({ job, label: jobLabel, hint }) => {
          const choice = choices?.find((c) => c.job === job);
          return (
            <div key={job} className="groupRow">
              <div className="rowText">
                <p className="rowLabel">{jobLabel}</p>
                <p className="rowHint">{hint}</p>
              </div>
              <div className="rowControl">
                <select
                  className="input"
                  aria-label={`Speech model for ${jobLabel}`}
                  value={choice?.chosen ?? ""}
                  disabled={!choice}
                  onChange={(e) => save.mutate({ job, model: e.target.value || null })}
                >
                  <option value="">Automatic ({label(choice?.automatic)})</option>
                  {ready.map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.label}
                    </option>
                  ))}
                  {choice?.chosen && !ready.some((m) => m.id === choice.chosen) && (
                    <option value={choice.chosen}>{label(choice.chosen)} (not downloaded: automatic runs)</option>
                  )}
                </select>
              </div>
            </div>
          );
        })}
      </div>
    </>
  );
}

const IDLE_CHOICES = [
  [60, "1 min"],
  [120, "2 min"],
  [300, "5 min"],
  [900, "15 min"],
] as const;

/** How long Whisper stays loaded after a transcription. */
function IdleUnload() {
  const { data: secs } = useWhisperIdleUnload();
  const save = useSetWhisperIdleUnload();
  return (
    <>
      <p className="groupTitle">Memory</p>
      <div className="group">
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Unload Whisper after</p>
            <p className="rowHint">It uses 1.5–3 GB while loaded after a transcription.</p>
          </div>
          <div className="rowControl">
            <div className="segmented" role="group" aria-label="Unload Whisper after">
              {IDLE_CHOICES.map(([value, label]) => (
                <button key={value} type="button" aria-pressed={secs === value} onClick={() => save.mutate(value)}>
                  {label}
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>
    </>
  );
}

/** The embedding model behind search by meaning (D-053): download it through Ollama; once there,
 *  meetings are indexed in the background when the Mac is free. */
function EmbedModel() {
  const status = useOllamaStatus();
  const pull = useOllamaPull();
  const remove = useRemoveOllamaModel();
  const s = status.data;
  if (!s) return <div className={`${styles.ghost} ghostCard`} />;
  const pulling = pull.running && pull.model === "bge-m3";
  const percent = pull.totalMb > 0 ? Math.round((pull.completedMb / pull.totalMb) * 100) : 0;
  return (
    <ul className={styles.list}>
      <li className={`card ${styles.row}`}>
        <div className={styles.main}>
          <p className={styles.name}>
            bge-m3
            <span className="fieldHint">1.2 GB</span>
            {s.embed_installed && <span className="chip chipPrimary">Installed</span>}
          </p>
          <p className="fieldHint">
            {s.embed_installed
              ? "Your meetings are indexed in the background when the Mac is free; search on the Meetings page."
              : !s.running
                ? "Needs Ollama running on this Mac."
                : pulling
                  ? `Downloading… ${percent} %`
                  : "Not downloaded. Text search works without it."}
          </p>
          {pull.error && pull.model === "bge-m3" && <p className="formError">{pull.error.message}</p>}
          {remove.error && <p className="formError">{remove.error.message}</p>}
        </div>
        {s.embed_installed && (
          <div className={styles.actions}>
            <MenuButton
              label="More actions for bge-m3"
              items={[{ label: "Remove from Ollama", onSelect: () => remove.mutate("bge-m3"), danger: true, disabled: remove.isPending }]}
            />
          </div>
        )}
        {!s.embed_installed && s.running && (
          <div className={styles.actions}>
            <button type="button" className="btn btnPrimary btnCompact" disabled={pulling} aria-busy={pulling || undefined} onClick={() => pull.start("bge-m3")}>
              {pulling ? "Downloading…" : "Download"}
            </button>
          </div>
        )}
      </li>
    </ul>
  );
}
