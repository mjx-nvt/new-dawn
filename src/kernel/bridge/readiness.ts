import { useState } from "react";
import {
  GEMINI_MODEL,
  modelLabel,
  useCancelModelDownload,
  useCloudSettings,
  useModelDownloads,
  useModels,
  useSpeechChoices,
  useStartModelDownload,
  type Provider,
} from "./models";
import { useOllamaPull } from "./onboarding";
import { openOllamaApp, useOllamaStatus } from "./summary";

/** The Whisper model a fresh Mac downloads (the Live default, and the fast one for meetings). */
const DEFAULT_SPEECH = "large-v3-turbo";

export interface SpeechReadiness {
  ready: boolean;
  downloading: boolean;
  /** 0–100 while downloading or paused part way. */
  percent: number;
  downloadedBytes: number;
  sizeBytes: number;
  /** The model meetings use ("Whisper large-v3-turbo"), or the one Download fetches. */
  label: string;
  /** What the one button does; null when ready. */
  action: "download" | "resume" | "cancel" | null;
  run: () => void;
  error: { message: string } | null;
}

export type TextProblem = "ollama-not-running" | "ollama-not-installed" | "model-missing" | "no-key";

export interface TextReadiness {
  mode: Provider;
  ready: boolean;
  /** Why it isn't ready; null when ready. */
  problem: TextProblem | null;
  /** The model that writes: "qwen3.5:4b" on this Mac, "Claude Opus 5.5" in the cloud. */
  label: string;
  /** The local model is being pulled. */
  downloading: boolean;
  completedMb: number;
  totalMb: number;
  /** Opens Ollama; when it can't be opened, the problem becomes "ollama-not-installed". */
  openOllama: () => void;
  /** Pulls the selected local model. */
  download: () => void;
  error: { message: string } | null;
}

export interface Readiness {
  /** Still asking the engine; show ghosts. */
  loading: boolean;
  speech: SpeechReadiness;
  text: TextReadiness;
  /** Speech can transcribe and the text jobs can run. */
  ready: boolean;
}

/** What New Dawn needs before it can transcribe and summarise (plan 0.13.8 G2): a Whisper model,
 *  and Ollama with its model or a cloud key. One check for Settings → AI, setup and Today. */
export function useReadiness(): Readiness {
  const models = useModels();
  const choices = useSpeechChoices();
  const { progress, errors } = useModelDownloads();
  const start = useStartModelDownload();
  const cancel = useCancelModelDownload();
  const ollama = useOllamaStatus();
  const pull = useOllamaPull();
  const cloud = useCloudSettings();
  const [notInstalled, setNotInstalled] = useState(false);

  const list = models.data ?? [];
  const meetings = choices.data?.find((c) => c.job === "meetings");
  const inUse = list.find((m) => m.status.state === "ready" && m.id === (meetings?.chosen ?? meetings?.automatic)) ?? list.find((m) => m.status.state === "ready");
  const busy = list.find((m) => m.status.state === "downloading" || m.status.state === "partial");
  const target = inUse ?? busy ?? list.find((m) => m.id === DEFAULT_SPEECH) ?? list[0];
  const state = target?.status.state;
  const downloadedBytes = target ? (progress[target.id]?.downloaded ?? (target.status.state === "partial" ? target.status.bytes : 0)) : 0;
  const sizeBytes = target?.size_bytes ?? 0;
  const action = inUse ? null : state === "downloading" ? "cancel" : state === "partial" ? "resume" : "download";
  const speech: SpeechReadiness = {
    ready: !!inUse,
    downloading: !inUse && state === "downloading",
    percent: sizeBytes ? Math.min(100, Math.round((downloadedBytes / sizeBytes) * 100)) : 0,
    downloadedBytes,
    sizeBytes,
    label: target?.label ?? "",
    action,
    run: () => {
      if (!target || !action) return;
      if (action === "cancel") cancel.mutate(target.id);
      else start.mutate(target.id);
    },
    error: start.error ?? (target ? errors[target.id] ?? null : null),
  };

  const s = ollama.data;
  const c = cloud.data;
  const mode: Provider = c?.provider ?? "local";
  const hasKey = mode === "claude" ? !!c?.has_claude_key : mode === "gemini" ? !!c?.has_gemini_key : true;
  const problem: TextProblem | null =
    mode !== "local"
      ? hasKey
        ? null
        : "no-key"
      : !s?.running
        ? notInstalled
          ? "ollama-not-installed"
          : "ollama-not-running"
        : s.model_installed
          ? null
          : "model-missing";
  const localModel = s?.model ?? "";
  const text: TextReadiness = {
    mode,
    ready: !problem,
    problem,
    label: mode === "claude" ? modelLabel(c?.claude_model ?? "") : mode === "gemini" ? modelLabel(GEMINI_MODEL) : localModel,
    downloading: pull.running && (pull.model === localModel || pull.model === ""),
    completedMb: pull.completedMb,
    totalMb: pull.totalMb,
    openOllama: () => void openOllamaApp().then((opened) => setNotInstalled(!opened)),
    download: () => pull.start(),
    error: pull.model === localModel || pull.model === "" ? pull.error : null,
  };

  const loading = models.isPending || ollama.isPending || cloud.isPending;
  return { loading, speech, text, ready: speech.ready && text.ready };
}
