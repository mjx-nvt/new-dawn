import type { Language, MeetingStatus, Stage } from "../../kernel/bridge/meetings";
import type { SummaryLang } from "../../kernel/bridge/summary";
import type { LiveStatus } from "../../kernel/bridge/recorder";
import { formatDateTime } from "../../kernel/format/format.ts";

/** 754_000 → "12:34"; 3_723_000 → "1:02:03". */
export function formatClock(ms: number): string {
  const total = Math.floor(ms / 1000);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

/** "04:47", "75:12" or "1:02:03" → milliseconds. */
export function clockMs(clock: string): number {
  return clock.split(":").reduce((total, part) => total * 60 + Number(part), 0) * 1000;
}

/** ISO-8601 UTC → "24 Oct 2026, 14:05", as the owner's formats read it (D-072). */
export function formatWhen(iso: string): string {
  return formatDateTime(iso);
}

/** "Nguyễn Văn Tiến" → "nguyen van tien": case, accents and đ don't matter. */
export function foldName(name: string): string {
  return name.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/gi, "d").toLowerCase().trim();
}

export const LANGUAGE_LABEL: Record<Language, string> = { en: "English", vi: "Tiếng Việt", auto: "Auto-detect" };

/** The languages a summary can be read in besides English (D-046), in menu order. */
export const SUMMARY_LANGS: { id: SummaryLang; label: string }[] = [
  { id: "vi", label: "Vietnamese" },
  { id: "fr", label: "French" },
  { id: "de", label: "German" },
  { id: "ja", label: "Japanese" },
  { id: "ko", label: "Korean" },
  { id: "zh", label: "Chinese" },
  { id: "es", label: "Spanish" },
];

export function summaryLangLabel(lang: SummaryLang): string {
  return SUMMARY_LANGS.find((l) => l.id === lang)?.label ?? lang;
}

export const STATUS_LABEL: Record<MeetingStatus, string> = {
  recording: "Recording",
  recorded: "Not transcribed",
  transcribing: "Transcribing",
  transcribed: "Transcribed",
  summarising: "Summarising",
  summarised: "Summarised",
  failed: "Failed",
};

export const STAGE_LABEL: Record<Stage, string> = {
  queued: "Waiting for another AI job",
  decoding: "Reading the audio",
  detecting_speech: "Finding speech",
  transcribing: "Transcribing",
  speakers: "Finding who spoke",
  saving: "Saving",
};

/** What a live session still writes with translation off. */
const UNTRANSLATED: Record<LiveStatus["direction"], string> = { vi_en: "Vietnamese only", en_vi: "English only", both: "Transcript only" };

/** A live session's one status word (D-041). Translation off shows only while waiting for speech. */
export function liveStatusWord(live: LiveStatus, paused: boolean): string {
  if (paused) return "Paused";
  if (live.behind > 0) return `Behind by ${live.behind} ${live.behind === 1 ? "line" : "lines"}`;
  switch (live.phase) {
    case "listening":
      return "Listening";
    case "transcribing":
      return "Transcribing";
    case "translating":
      return "Translating";
    case "ready":
      return `${UNTRANSLATED[live.direction]} — ${live.translation_off_reason ?? "no text model"}`;
  }
}

/** The translation cell of a line without one. Lines are translated in order, so during a
 *  live session a line before the last translated one was skipped; with translation off the
 *  column says why once, in its head (null = leave the cell empty). */
export function pendingEnglish(seq: number, lastTranslated: number, live: LiveStatus | null): string | null {
  if (!live) return "Not translated";
  if (live.translation_off_reason) return null;
  return seq > lastTranslated ? "Translating…" : "Not translated";
}
