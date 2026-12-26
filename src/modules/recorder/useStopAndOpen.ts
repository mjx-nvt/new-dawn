import { useNavigate } from "@tanstack/react-router";
import { useStopRecording } from "../../kernel/bridge/recorder";

/** Stop the recording, then open its meeting (transcription is already queued). */
export function useStopAndOpen() {
  const stop = useStopRecording();
  const navigate = useNavigate();
  return {
    stop: () => {
      stop.mutate(undefined, {
        onSuccess: (meeting) => {
          if (!meeting) return; // a quick translation: nothing saved, nothing to open
          void navigate({ to: "/meetings/$meetingId", params: { meetingId: meeting.id }, search: { tab: "transcript" } });
        },
      });
    },
    isPending: stop.isPending,
    error: stop.error,
  };
}
