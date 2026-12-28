import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useEffect } from "react";
import {
  commands,
  events,
  type AppError,
  type Language,
  type MeetingHit_Serialize,
  type Meeting_Serialize,
  type MeetingStatus,
  type MeetingTypeSummary,
  type Stage,
  type TranscriptSegment,
} from "../../bindings";
import { unwrap } from "./unwrap";

export type { Language, MeetingStatus, MeetingTypeSummary, Stage, TranscriptSegment };
export type Meeting = Meeting_Serialize;
export type MeetingHit = MeetingHit_Serialize;

export interface TranscriptionProgress {
  stage: Stage;
  percent: number;
  /** When this job first reported (ms since epoch), for the time-left estimate. */
  startedAt: number;
}

const AUDIO_EXTENSIONS = ["m4a", "mp4", "aac", "mp3", "wav", "aif", "aiff", "caf", "flac", "ogg"];

const keys = {
  meetings: () => ["meetings"] as const,
  meeting: (id: string) => ["meeting", id] as const,
  transcript: (id: string) => ["transcript", id] as const,
  waveform: (id: string) => ["waveform", id] as const,
  types: () => ["meeting-types"] as const,
  progress: (id: string) => ["transcription-progress", id] as const,
  error: (id: string) => ["transcription-error", id] as const,
};

export function useMeetings() {
  return useQuery({
    queryKey: keys.meetings(),
    queryFn: () => unwrap(commands.listMeetings()),
  });
}

export function useMeeting(id: string) {
  return useQuery({
    queryKey: keys.meeting(id),
    queryFn: () => unwrap(commands.getMeeting(id)),
    retry: false,
  });
}

/** `live`: a live session is writing it (D-041), so new lines arrive by polling every second. */
export function useTranscript(id: string, live = false) {
  return useQuery({
    queryKey: keys.transcript(id),
    queryFn: () => unwrap(commands.getTranscript(id)),
    refetchInterval: live ? 1000 : false,
  });
}

/** The recording's peaks for the player; the first call decodes the file (seconds), then it's cached. */
export function useWaveform(id: string, enabled: boolean) {
  return useQuery({
    queryKey: keys.waveform(id),
    queryFn: () => unwrap(commands.getWaveform(id)),
    enabled: enabled,
    staleTime: Infinity,
    retry: false,
  });
}

/** Title + transcript + summary search (FTS5); disabled for an empty query. */
export function useSearchMeetings(query: string) {
  const q = query.trim();
  return useQuery({
    queryKey: ["meeting-search", q],
    queryFn: () => unwrap(commands.searchMeetings(q)),
    enabled: q.length > 0,
    placeholderData: (previous) => previous, // keep results on screen while typing
  });
}

/** Search by meaning (D-053): meetings close to what the words mean, whatever words they used,
 *  with how many meetings are indexed so far. Needs the embedding model; off below three characters. */
export function useSearchByMeaning(query: string, enabled: boolean) {
  const q = query.trim();
  return useQuery({
    queryKey: ["meeting-meaning", q],
    queryFn: () => unwrap(commands.searchByMeaning(q)),
    enabled: enabled && q.length >= 3,
    placeholderData: (previous) => previous,
    staleTime: 60_000,
    retry: false,
  });
}

export function useMeetingTypes() {
  return useQuery({
    queryKey: keys.types(),
    queryFn: () => unwrap(commands.listMeetingTypes()),
  });
}

/** Live progress of a running job (written by `useTranscriptionSync`), or undefined. */
export function useTranscriptionProgress(meetingId: string) {
  return useQuery<TranscriptionProgress | null>({ queryKey: keys.progress(meetingId), queryFn: () => null, enabled: false })
    .data;
}

/** The last job's error for a meeting (cleared when a new job starts). */
export function useTranscriptionError(meetingId: string) {
  return useQuery<AppError | null>({ queryKey: keys.error(meetingId), queryFn: () => null, enabled: false }).data;
}

/** Keeps meeting queries in step with transcription events. Mount once in the main window. */
export function useTranscriptionSync() {
  const queryClient = useQueryClient();
  useEffect(() => {
    const onProgress = events.transcriptionProgress.listen(({ payload }) => {
      const prior = queryClient.getQueryData<TranscriptionProgress | null>(keys.progress(payload.meeting_id));
      const first = !prior;
      queryClient.setQueryData(keys.progress(payload.meeting_id), { stage: payload.stage, percent: payload.percent, startedAt: prior && prior.stage !== "queued" ? prior.startedAt : Date.now() });
      if (first) {
        queryClient.setQueryData(keys.error(payload.meeting_id), null);
        void queryClient.invalidateQueries({ queryKey: keys.meetings() });
        void queryClient.invalidateQueries({ queryKey: keys.meeting(payload.meeting_id) });
      }
    });
    const onFinished = events.transcriptionFinished.listen(({ payload }) => {
      queryClient.setQueryData(keys.progress(payload.meeting_id), null); // notifies mounted rows
      const error = payload.error?.code === "cancelled" ? null : payload.error;
      queryClient.setQueryData(keys.error(payload.meeting_id), error);
      void queryClient.invalidateQueries({ queryKey: keys.meetings() });
      void queryClient.invalidateQueries({ queryKey: keys.meeting(payload.meeting_id) });
      void queryClient.invalidateQueries({ queryKey: keys.transcript(payload.meeting_id) });
      void queryClient.invalidateQueries({ queryKey: ["speakers", payload.meeting_id] });
    });
    // An older meeting's voices, found in the background (D-094): its lines and voices only.
    const onVoices = events.voicesFound.listen(({ payload }) => {
      void queryClient.invalidateQueries({ queryKey: keys.transcript(payload.meeting_id) });
      void queryClient.invalidateQueries({ queryKey: ["speakers", payload.meeting_id] });
    });
    return () => {
      void onProgress.then((stop) => stop());
      void onFinished.then((stop) => stop());
      void onVoices.then((stop) => stop());
    };
  }, [queryClient]);
}

export interface ImportAudioInput {
  path: string;
  title: string;
  language: Language;
  meetingTypeId: string | null;
  /** One main presenter (else a discussion), and their name if the audio may not say it. */
  presentation: boolean;
  presenter: string | null;
  /** What it is about (D-097). */
  entityId: string | null;
}

export function useImportAudio() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: ImportAudioInput) =>
      unwrap(commands.importAudio(input.path, input.title, input.language, input.meetingTypeId, input.presentation, input.presenter, input.entityId)),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.meetings() }),
  });
}

export function useRetranscribe() {
  return useMutation({
    mutationFn: ({ meetingId }: { meetingId: string }) =>
      unwrap(commands.transcribeMeeting(meetingId)),
  });
}

export function cancelTranscription(meetingId: string): Promise<null> {
  return unwrap(commands.cancelTranscription(meetingId));
}

/** Native open dialog filtered to supported audio; null when the user cancels. */
export async function pickAudioFile(): Promise<string | null> {
  const picked = await open({ multiple: false, directory: false, filters: [{ name: "Audio", extensions: AUDIO_EXTENSIONS }] });
  return typeof picked === "string" ? picked : null;
}

/** A local file as a URL the webview can play (asset protocol, app data only). */
export function audioUrl(path: string): string {
  return convertFileSrc(path);
}

/** Corrects one transcript line; the summary's "transcript changed" flag and search follow. */
export function useUpdateSegment(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ seq, text }: { seq: number; text: string }) => unwrap(commands.updateTranscriptSegment(meetingId, seq, text)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.transcript(meetingId) });
      void queryClient.invalidateQueries({ queryKey: ["summary", meetingId] });
      void queryClient.invalidateQueries({ queryKey: ["meeting-search"] });
      void queryClient.invalidateQueries({ queryKey: ["vocabulary"] }); // a correction may have taught it
      void queryClient.invalidateQueries({ queryKey: ["whisper-prompt"] });
    },
  });
}

/** Undoes the vocabulary's correction of one line (back to what Whisper wrote). */
export function useRestoreSegment(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (seq: number) => unwrap(commands.restoreTranscriptSegment(meetingId, seq)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.transcript(meetingId) });
      void queryClient.invalidateQueries({ queryKey: ["summary", meetingId] });
      void queryClient.invalidateQueries({ queryKey: ["meeting-search"] });
    },
  });
}

/** Discussion, or a presentation by one presenter (D-038); the next transcript and summary use it. */
export function useSetMeetingFormat(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { presentation: boolean; presenter: string | null }) =>
      unwrap(commands.setMeetingFormat(meetingId, v.presentation ? "presentation" : "discussion", v.presenter)),
    onSuccess: (meeting) => {
      queryClient.setQueryData(keys.meeting(meetingId), meeting);
      void queryClient.invalidateQueries({ queryKey: keys.meetings() });
    },
  });
}

export function useSaveNotes(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (notes: string) => unwrap(commands.setMeetingNotes(meetingId, notes)),
    onSuccess: (meeting) => queryClient.setQueryData(keys.meeting(meetingId), meeting),
  });
}

/** New title; the summary's email subject follows. */
export function useRenameMeeting(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (title: string) => unwrap(commands.renameMeeting(meetingId, title)),
    onSuccess: (meeting) => {
      queryClient.setQueryData(keys.meeting(meetingId), meeting);
      void queryClient.invalidateQueries({ queryKey: keys.meetings() });
      void queryClient.invalidateQueries({ queryKey: ["summary", meetingId] });
      void queryClient.invalidateQueries({ queryKey: ["meeting-search"] });
    },
  });
}

/** Recording to the Trash; transcript, summary and export rows deleted (exported files stay). */
export function useDeleteMeeting(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => unwrap(commands.deleteMeeting(meetingId)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.meetings() });
      void queryClient.invalidateQueries({ queryKey: ["meeting-search"] });
    },
  });
}

/** Changes (or clears) a meeting's type; the next minutes export uses its template. */
export function useSetMeetingType(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (typeId: string | null) => unwrap(commands.setMeetingType(meetingId, typeId)),
    onSuccess: (meeting) => {
      queryClient.setQueryData(keys.meeting(meetingId), meeting);
      void queryClient.invalidateQueries({ queryKey: keys.meetings() });
    },
  });
}

/** After a meeting's tick or project changed: every list that shows it (D-110). */
function useMeetingChanged() {
  const queryClient = useQueryClient();
  return (meetingId: string) => {
    void queryClient.invalidateQueries({ queryKey: keys.meetings() });
    void queryClient.invalidateQueries({ queryKey: keys.meeting(meetingId) });
    void queryClient.invalidateQueries({ queryKey: ["minutes-to-send"] });
    void queryClient.invalidateQueries({ queryKey: ["projects"] });
    void queryClient.invalidateQueries({ queryKey: ["project"] });
  };
}

/** Minutes sent: the owner's tick (D-110). */
export function useSetMinutesSent() {
  const changed = useMeetingChanged();
  return useMutation({
    mutationFn: ({ meetingId, sent }: { meetingId: string; sent: boolean }) => unwrap(commands.setMinutesSent(meetingId, sent)),
    onSettled: (_data, _error, { meetingId }) => changed(meetingId),
  });
}

/** Summarised in the last 30 days and not ticked as sent, oldest first: Today and the sidebar. */
export function useMinutesToSend() {
  return useQuery({ queryKey: ["minutes-to-send"], queryFn: () => unwrap(commands.minutesToSend()), refetchInterval: 60_000 });
}

/** The meeting's one project, or none (D-110). */
export function useSetMeetingProject() {
  const changed = useMeetingChanged();
  return useMutation({
    mutationFn: ({ meetingId, projectId }: { meetingId: string; projectId: string | null }) => unwrap(commands.setMeetingProject(meetingId, projectId)),
    onSettled: (_data, _error, { meetingId }) => changed(meetingId),
  });
}
