import { useNavigate } from "@tanstack/react-router";
import { useGetReady, useReadiness, type GetReady, type Readiness } from "../../kernel/bridge/readiness";
import { useRecorderStatus } from "../../kernel/bridge/recorder";
import styles from "./Readiness.module.css";

/** Bytes as "5.6" (GB, as the downloads count them). */
export const gb = (bytes: number) => (bytes / 1e9).toFixed(1);

const PROVIDER = { local: "On this Mac", claude: "Claude", gemini: "Gemini" } as const;

/** The one button's name: "Get ready" when it fetches the text model, else what it fetches. */
export function startLabel(g: GetReady): string {
  return g.text ? "Get ready" : "Download speech";
}

/** Whatever is downloading, as one bar and one line: "2.1 of 5.6 GB · about 7 min". */
export function ReadyProgress({ g }: { g: GetReady }) {
  if (!g.running) return null;
  const percent = g.totalBytes ? Math.min(100, Math.round((g.doneBytes / g.totalBytes) * 100)) : 0;
  const left = g.secondsLeft === null ? "" : g.secondsLeft < 60 ? " · less than a minute" : ` · about ${Math.round(g.secondsLeft / 60)} min`;
  return (
    <div className={styles.progress}>
      <div className={styles.bar} role="progressbar" aria-label="Downloading" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
        <span style={{ width: `${percent}%` }} />
      </div>
      <p className="fieldHint" role="status">
        {gb(g.doneBytes)} of {gb(g.totalBytes)} GB{left}
      </p>
    </div>
  );
}

/** What New Dawn still needs, in words; empty when ready. */
export function missingLines({ speech, text }: Readiness): string[] {
  const lines: string[] = [];
  if (!speech.ready)
    lines.push(speech.downloading ? "Speech recognition is downloading." : `Speech recognition isn't downloaded yet (${gb(speech.sizeBytes - speech.downloadedBytes)} GB), so recordings can't be transcribed.`);
  switch (text.problem) {
    case "ollama-not-running":
      lines.push("Ollama isn't running. It writes the summaries on this Mac.");
      break;
    case "ollama-not-installed":
      lines.push("Ollama isn't installed. Install Ollama (free, from ollama.com), then open it — this page notices.");
      break;
    case "model-missing":
      lines.push(text.downloading ? `The text model (${text.label}) is downloading.` : `The text model (${text.label}) isn't downloaded yet, so summaries can't be written.`);
      break;
    case "no-key":
      lines.push(`No ${PROVIDER[text.mode]} key is saved, so summaries can't be written.`);
      break;
    case null:
      break;
  }
  return lines;
}

/** Today's "Finish setting up" (plan 0.13.8 G6): while New Dawn can't transcribe or summarise —
 *  what's missing and the same one-button actions as setup. It goes away by itself when ready. */
export function FinishSetup() {
  const readiness = useReadiness();
  const g = useGetReady(readiness);
  const navigate = useNavigate();
  const recorder = useRecorderStatus().data;
  if (readiness.loading || readiness.ready) return null;
  const { text, speech } = readiness;
  const ollama = text.problem === "ollama-not-running" || text.problem === "ollama-not-installed";
  // The setup page has no recorder controls: never leave a running recording behind.
  const recording = !!recorder && recorder.phase !== "idle";
  const error = speech.error ?? text.error;
  return (
    <section className={`card ${styles.card}`} aria-labelledby="finish-setup">
      <h2 id="finish-setup" className={styles.title}>
        Finish setting up
      </h2>
      <ul className={styles.missing}>
        {missingLines(readiness).map((line) => (
          <li key={line}>{line}</li>
        ))}
      </ul>
      <ReadyProgress g={g} />
      <div className={styles.actions}>
        {(g.speech || g.text) && (
          <button type="button" className="btn btnPrimary btnCompact" onClick={g.start}>
            {startLabel(g)}
          </button>
        )}
        {ollama && (
          <button type="button" className="btn btnSecondary btnCompact" onClick={text.openOllama}>
            Open Ollama
          </button>
        )}
        <button
          type="button"
          className="btn btnGhost btnCompact"
          disabled={recording}
          title={recording ? "Something is recording: stop it first" : undefined}
          onClick={() => void navigate({ to: "/welcome", search: { step: "ai" } })}
        >
          Open setup
        </button>
      </div>
      {error?.message && (
        <p className="formError" role="alert">
          {error.message}
        </p>
      )}
    </section>
  );
}
