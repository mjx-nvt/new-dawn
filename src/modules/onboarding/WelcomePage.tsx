import { getRouteApi, useNavigate } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { useProfileSync } from "../../kernel/bridge/events";
import { testNotification, useFinishOnboarding } from "../../kernel/bridge/onboarding";
import { useProfile, useSetProfile } from "../../kernel/bridge/profile";
import { TEXT_MODEL_BYTES, useGetReady, useReadiness, type GetReady, type Readiness } from "../../kernel/bridge/readiness";
import { openPrivacySettings, useMicrophonePermission, useRecorderStatus, useRequestMicrophone } from "../../kernel/bridge/recorder";
import { openSettings } from "../../kernel/bridge/settings";
import CloudChoice from "../models/CloudChoice";
import StartRecordingDialog from "../recorder/StartRecordingDialog";
import OwnerVoice from "../settings/OwnerVoice";
import { gb, missingLines, ReadyProgress, startLabel } from "./Readiness";
import styles from "./WelcomePage.module.css";

/** Old ids (ollama, whisper, entity, done) fall back to the first step (router.tsx). */
export const WELCOME_STEPS = [
  { id: "welcome", label: "Welcome" },
  { id: "ai", label: "How New Dawn writes" },
  { id: "permissions", label: "Permissions" },
  { id: "voice", label: "Your voice" },
  { id: "ready", label: "Ready" },
] as const;

export type WelcomeStep = (typeof WELCOME_STEPS)[number]["id"];

const route = getRouteApi("/welcome");

/** First-run setup (plan 0.13.8 §4): five steps in a centred column, every one skippable —
 *  Continue never blocks, downloads go on in the background. New Dawn → Run Setup… shows it again. */
export default function WelcomePage() {
  const { step } = route.useSearch();
  const navigate = useNavigate();
  const finish = useFinishOnboarding();
  // One for the whole setup: Get ready's progress follows from step to step.
  const readiness = useReadiness();
  const getReady = useGetReady(readiness);
  useProfileSync();
  const index = WELCOME_STEPS.findIndex((s) => s.id === step);
  const go = (to: number) => void navigate({ to: "/welcome", search: { step: WELCOME_STEPS[to].id }, replace: true });
  // Back never returns here.
  const close = (importing = false) =>
    finish.mutate(true, { onSuccess: () => void navigate({ to: "/meetings", search: importing ? { import: true } : {}, replace: true }) });
  const last = step === "ready";
  // On step 2, Get ready is the primary action while it can start something.
  const continueClass = step === "ai" && (getReady.speech || getReady.text) ? "btnSecondary" : "btnPrimary";

  return (
    <div className={styles.window}>
      <header className={styles.strip} data-tauri-drag-region="deep" />
      <main className={`content-root ${styles.content}`}>
        <div className={styles.setup}>
          <ol className={styles.stepper} aria-label="Setup steps">
            {WELCOME_STEPS.map((s, i) => (
              <li key={s.id} className={i === index ? styles.now : i < index ? styles.done : undefined}>
                <button type="button" aria-current={i === index ? "step" : undefined} onClick={() => go(i)}>
                  <span className={styles.number}>{i + 1}</span>
                  {s.label}
                </button>
              </li>
            ))}
          </ol>
          <div className={styles.body}>
            <StepBody step={step} readiness={readiness} getReady={getReady} onClose={close} />
            {finish.error && (
              <p className="formError" role="alert">
                {finish.error.message}
              </p>
            )}
          </div>
          <footer className={styles.bar}>
            {index > 0 && (
              <button type="button" className="btn btnGhost" onClick={() => go(index - 1)}>
                Back
              </button>
            )}
            {!last && (
              <button type="button" className={styles.quiet} disabled={finish.isPending} onClick={() => close()}>
                Skip setup
              </button>
            )}
            <span className={styles.spacer} />
            {step === "voice" && (
              <button type="button" className="btn btnGhost" onClick={() => go(index + 1)}>
                Later
              </button>
            )}
            {last ? (
              <button type="button" className="btn btnPrimary" autoFocus disabled={finish.isPending} onClick={() => close()}>
                Open New Dawn
              </button>
            ) : (
              <button type="button" className={`btn ${continueClass}`} onClick={() => go(index + 1)}>
                {step === "welcome" ? "Get started" : "Continue"}
              </button>
            )}
          </footer>
        </div>
      </main>
    </div>
  );
}

interface StepProps {
  step: WelcomeStep;
  readiness: Readiness;
  getReady: GetReady;
  onClose: (importing?: boolean) => void;
}

function StepBody({ step, readiness, getReady, onClose }: StepProps) {
  switch (step) {
    case "welcome":
      return <IntroStep />;
    case "ai":
      return <AiStep readiness={readiness} getReady={getReady} />;
    case "permissions":
      return <PermissionsStep />;
    case "voice":
      return (
        <>
          <Intro title="Your voice" eyebrow="Optional">
            Record yourself once and New Dawn knows it's you in every meeting — even the ones where you mostly take the notes. One language is enough to
            start. Sit where you usually sit for meetings; the recordings stay on this Mac.
          </Intro>
          <OwnerVoice />
        </>
      );
    case "ready":
      return <ReadyStep readiness={readiness} getReady={getReady} onClose={onClose} />;
  }
}

function Intro({ title, eyebrow, children }: { title: string; eyebrow: string; children?: React.ReactNode }) {
  return (
    <div className={styles.intro}>
      <p className="eyebrow">{eyebrow}</p>
      <h1 className="pageTitle">{title}</h1>
      {children && <p className={styles.lead}>{children}</p>}
    </div>
  );
}

function IntroStep() {
  const { data: profile } = useProfile();
  const setProfile = useSetProfile();
  const name = profile?.name ?? "";
  const [draft, setDraft] = useState(name);
  useEffect(() => setDraft(name), [name]);
  return (
    <>
      <Intro title="Welcome to New Dawn" eyebrow="Your meetings, written up" />
      <ol className={styles.flow}>
        <li>Record a meeting on this Mac — or send the notetaker to a Meet or Teams call.</li>
        <li>Get the full transcript when it ends.</li>
        <li>Then a summary to email, and minutes in your company's look.</li>
      </ol>
      <div className="group">
        <Row title="Your name" hint="The minute-taker in your minutes and the name in your email sign-off.">
          <input
            className="input"
            value={draft}
            maxLength={120}
            placeholder="Your name"
            aria-label="Your name"
            disabled={!profile}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={() => draft.trim() !== name && setProfile.mutate({ name: draft.trim() })}
            onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && e.currentTarget.blur()}
          />
        </Row>
      </div>
      {setProfile.error && (
        <p className="formError" role="alert">
          {setProfile.error.message}
        </p>
      )}
      <p className={styles.privacy}>Recordings and voices never leave this Mac. The text stays here too, unless you choose Claude or Gemini.</p>
    </>
  );
}

/** Where the text is written (the same choice as Settings → AI), what this Mac still needs, and
 *  one button that starts every download. */
function AiStep({ readiness, getReady: g }: { readiness: Readiness; getReady: GetReady }) {
  const { loading, speech, text } = readiness;
  const can = g.speech || g.text;
  return (
    <>
      <Intro title="How New Dawn writes" eyebrow="Transcripts and summaries">
        Speech becomes text on this Mac. The summary, email and minutes are written here too — or by Claude or Gemini, with your own key.
      </Intro>
      <CloudChoice />
      <section className="section">
        <h2 className="sectionTitle">Get this Mac ready</h2>
        <p className="sectionSubtitle">Downloaded once. You can continue while it downloads.</p>
        {loading ? (
          <div className={`${styles.ghost} ghostCard`} />
        ) : (
          <div className="group">
            <Row title="Speech recognition" hint="Turns recordings into text. Audio never leaves this Mac, whichever writes the text.">
              {speech.ready ? (
                <span className="chip chipPositive">Ready</span>
              ) : speech.downloading ? (
                <span className="chip">Downloading</span>
              ) : (
                <span className="chip">{gb(speech.sizeBytes)} GB</span>
              )}
            </Row>
            <Row title="Writing summaries" hint={writingHint(readiness)}>
              {text.ready ? (
                <span className="chip chipPositive">Ready</span>
              ) : text.problem === "no-key" ? (
                <span className="chip chipWarning">No key</span>
              ) : text.problem === "model-missing" ? (
                <span className="chip">{text.downloading ? "Downloading" : `${gb(TEXT_MODEL_BYTES)} GB`}</span>
              ) : (
                <button type="button" className="btn btnSecondary btnCompact" onClick={text.openOllama}>
                  Open Ollama
                </button>
              )}
            </Row>
          </div>
        )}
        <div className={styles.getReady}>
          {can && (
            <div className={styles.start}>
              <button type="button" className="btn btnPrimary" onClick={g.start}>
                {startLabel(g)}
              </button>
              <span className="fieldHint">About {gb(g.startBytes)} GB</span>
            </div>
          )}
          <ReadyProgress g={g} />
          {!loading && !can && !g.running && speech.ready && text.ready && <p className="fieldHint">This Mac is ready.</p>}
          {(speech.error?.message || text.error) && (
            <p className="formError" role="alert">
              {speech.error?.message || text.error?.message}
            </p>
          )}
        </div>
      </section>
    </>
  );
}

function writingHint({ text }: Readiness): string {
  switch (text.problem) {
    case null:
      return text.mode === "local" ? `On this Mac, by ${text.label}.` : `${text.label}, with your key.`;
    case "no-key":
      return `Paste your ${text.mode === "claude" ? "Claude" : "Gemini"} key above, or choose On this Mac.`;
    case "ollama-not-running":
      return "Ollama writes them on this Mac. Open it to go on.";
    case "ollama-not-installed":
      return "Install Ollama (free, from ollama.com), then open it — this page notices.";
    case "model-missing":
      return `${text.label}, downloaded once by Ollama.`;
  }
}

function PermissionsStep() {
  const mic = useMicrophonePermission();
  const request = useRequestMicrophone();
  const [notified, setNotified] = useState(false);
  return (
    <>
      <Intro title="Permissions" eyebrow="Asked once">
        macOS asks before an app can hear you or show a notification. Say yes once and it won't ask again.
      </Intro>
      <div className="group">
        <Row title="Microphone" hint="Hears your side of the call.">
          {mic.data === "granted" ? (
            <span className="chip chipPositive">Allowed</span>
          ) : mic.data === "not_determined" ? (
            <button type="button" className="btn btnSecondary btnCompact" onClick={() => request.mutate()}>
              Allow…
            </button>
          ) : (
            <button type="button" className="btn btnGhost btnCompact" onClick={() => void openPrivacySettings(false)}>
              Open Settings
            </button>
          )}
        </Row>
        <Row title="Call audio" hint="Hears the other side of the call. macOS asks the first time you record — choose Allow.">
          <span className="chip">At first recording</span>
        </Row>
        <Row title="Notifications" hint="Tells you when a transcript or summary is ready, and when a recording starts or stops.">
          <button
            type="button"
            className="btn btnSecondary btnCompact"
            onClick={() => void testNotification().then(() => setNotified(true))}
          >
            {notified ? "Sent — allow it if macOS asks" : "Send a test"}
          </button>
        </Row>
      </div>
    </>
  );
}

function ReadyStep({ readiness, getReady: g, onClose }: { readiness: Readiness; getReady: GetReady; onClose: (importing?: boolean) => void }) {
  const recorder = useRecorderStatus();
  const [recording, setRecording] = useState(false);
  const missing = readiness.loading ? [] : missingLines(readiness);
  return (
    <>
      <Intro title={readiness.ready ? "You're ready" : "Almost ready"} eyebrow="Ready">
        Record with ⌘R or ● Record in the toolbar when a call starts, and stop when it ends. The transcript and summary follow by themselves, with a
        notification. Settings (⌘,) holds everything from this setup.
      </Intro>
      {(g.running || missing.length > 0) && (
        <section className="section">
          <h2 className="sectionTitle">{g.running ? "Still downloading" : "Still to do"}</h2>
          <p className="sectionSubtitle">Today shows what's left until it's done.</p>
          <ReadyProgress g={g} />
          {!g.running && (
            <ul className={styles.missing}>
              {missing.map((line) => (
                <li key={line}>{line}</li>
              ))}
            </ul>
          )}
        </section>
      )}
      <section className="section">
        <h2 className="sectionTitle">Start</h2>
        <div className="group">
          <Row title="Record a meeting" hint="Now, or any time with ⌘R. Paste a Meet or Teams link to send the notetaker instead.">
            <button type="button" className="btn btnRecord btnCompact" onClick={() => setRecording(true)}>
              <span className="recordDot" aria-hidden="true" /> Record
            </button>
          </Row>
          <Row title="Import a recording" hint="An audio file from your phone or another app.">
            <button type="button" className="btn btnSecondary btnCompact" onClick={() => onClose(true)}>
              Import…
            </button>
          </Row>
          <Row title="Connect your calendar" hint="Your next meetings on Today, with Record or Send the notetaker one click away.">
            <button type="button" className="btn btnSecondary btnCompact" onClick={() => void openSettings("accounts")}>
              Connect…
            </button>
          </Row>
        </div>
        <button type="button" className={styles.link} onClick={() => void openSettings("entities")}>
          Make your minutes look like your company
        </button>
      </section>
      {recording && (
        <StartRecordingDialog
          onClose={() => {
            setRecording(false);
            // Started (rather than cancelled): setup is over, the meetings show the recording.
            void recorder.refetch().then(({ data }) => data && data.phase !== "idle" && onClose());
          }}
        />
      )}
    </>
  );
}

function Row({ title, hint, children }: { title: string; hint: string; children: React.ReactNode }) {
  return (
    <div className="groupRow">
      <div className="rowText">
        <p className="rowLabel">{title}</p>
        <p className="rowHint">{hint}</p>
      </div>
      <div className="rowControl">{children}</div>
    </div>
  );
}
