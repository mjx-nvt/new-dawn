import { useRef, useState } from "react";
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
  /** Ollama's step of the pull ("pulling 3f2a…": one per layer, each with its own size). */
  status: string;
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
    status: pull.status,
    completedMb: pull.completedMb,
    totalMb: pull.totalMb,
    openOllama: () => void openOllamaApp().then((opened) => setNotInstalled(!opened), () => setNotInstalled(true)),
    download: () => pull.start(),
    error: pull.model === localModel || pull.model === "" ? pull.error : null,
  };

  const loading = models.isPending || ollama.isPending || cloud.isPending;
  return { loading, speech, text, ready: speech.ready && text.ready };
}

/** qwen3.5:4b as Ollama lists it: Get ready's size for the text model until the pull sends its own. */
export const TEXT_MODEL_BYTES = 4.0e9;

export interface GetReady {
  /** What one press would start: the speech model (or the rest of it), the local text model. */
  speech: boolean;
  text: boolean;
  /** About how much that press downloads. */
  startBytes: number;
  start: () => void;
  /** Something downloads: one line for all of it. */
  running: boolean;
  doneBytes: number;
  totalBytes: number;
  /** At the speed so far; null in the first seconds. */
  secondsLeft: number | null;
}

/** Get ready (plan 0.13.8 G3): the speech and text downloads started with one press, and their
 *  progress as one line. A part this view saw downloading stays in the total once it is done. */
export function useGetReady({ speech, text }: Readiness): GetReady {
  const run = useRef<{ speech: boolean; text: boolean; at: number; from: number | null } | null>(null);
  // Ollama pulls a model layer by layer, each with its own size: summed by layer.
  const layers = useRef(new Map<string, [number, number]>());
  const canSpeech = !speech.ready && (speech.action === "download" || speech.action === "resume") && speech.sizeBytes > 0;
  const canText = text.mode === "local" && text.problem === "model-missing" && !text.downloading;
  const running = speech.downloading || text.downloading;
  if (!running) {
    run.current = null;
    layers.current.clear();
  } else {
    run.current ??= { speech: false, text: false, at: Date.now(), from: null };
    if (speech.downloading) run.current.speech = true;
    if (text.downloading) run.current.text = true;
    if (text.downloading && text.totalMb > 0) layers.current.set(text.status, [text.completedMb * 1e6, text.totalMb * 1e6]);
  }
  const r = run.current;
  let pulled = 0;
  let pullSize = 0;
  for (const [done, size] of layers.current.values()) {
    pulled += done;
    pullSize += size;
  }
  const textTotal = r?.text ? pullSize || TEXT_MODEL_BYTES : 0;
  const totalBytes = (r?.speech ? speech.sizeBytes : 0) + textTotal;
  const doneBytes = (r?.speech ? (speech.ready ? speech.sizeBytes : speech.downloadedBytes) : 0) + (r?.text ? (text.ready ? textTotal : pulled) : 0);
  if (r && r.from === null) r.from = doneBytes;
  const seconds = r ? (Date.now() - r.at) / 1000 : 0;
  const rate = r && r.from !== null && seconds >= 5 ? (doneBytes - r.from) / seconds : 0;
  return {
    speech: canSpeech,
    text: canText,
    startBytes: (canSpeech ? speech.sizeBytes - speech.downloadedBytes : 0) + (canText ? TEXT_MODEL_BYTES : 0),
    start: () => {
      if (canSpeech) speech.run();
      if (canText) text.download();
    },
    running,
    doneBytes,
    totalBytes,
    secondsLeft: rate > 0 ? Math.max(0, totalBytes - doneBytes) / rate : null,
  };
}
