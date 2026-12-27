import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type MeetingSpeaker_Serialize, type MeetingSpeakers_Serialize, type VoiceMemory_Serialize, type VoiceState, type Who } from "../../bindings";
import { unwrap } from "./unwrap";

export type { VoiceState, Who };
export type MeetingSpeaker = MeetingSpeaker_Serialize;
export type MeetingSpeakers = MeetingSpeakers_Serialize;
export type VoiceMemory = VoiceMemory_Serialize;

const keys = {
  speakers: (id: string) => ["speakers", id] as const,
  memory: () => ["voice-memory"] as const,
};

/** A meeting's voices (D-093); polled while they're being found. */
export function useMeetingSpeakers(meetingId: string) {
  return useQuery({
    queryKey: keys.speakers(meetingId),
    queryFn: () => unwrap(commands.listMeetingSpeakers(meetingId)),
    refetchInterval: (q) => (q.state.data?.running ? 3000 : false),
  });
}

function useRefresh(meetingId: string) {
  const queryClient = useQueryClient();
  return (speakers?: MeetingSpeakers) => {
    if (speakers) queryClient.setQueryData(keys.speakers(meetingId), speakers);
    else void queryClient.invalidateQueries({ queryKey: keys.speakers(meetingId) });
    void queryClient.invalidateQueries({ queryKey: ["transcript", meetingId] });
    void queryClient.invalidateQueries({ queryKey: keys.memory() });
  };
}

/** Finds who spoke in a meeting that has a transcript; resolves when done (minutes for an hour). */
export function useFindSpeakers(meetingId: string) {
  const refresh = useRefresh(meetingId);
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => unwrap(commands.findMeetingSpeakers(meetingId)),
    onMutate: () => queryClient.setQueryData<MeetingSpeakers>(keys.speakers(meetingId), (d) => (d ? { ...d, running: true } : d)),
    onSuccess: refresh,
    onError: () => refresh(),
  });
}

/** Says who a voice is; naming remembers the voice for the next meetings. */
export function useNameSpeaker(meetingId: string) {
  const refresh = useRefresh(meetingId);
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ speakerId, who }: { speakerId: string; who: Who }) => unwrap(commands.nameMeetingSpeaker(meetingId, speakerId, who)),
    onSuccess: (data, { who }) => {
      refresh(data);
      if (who.kind === "new") void queryClient.invalidateQueries({ queryKey: ["people"] });
    },
  });
}

/** One line said by another of the meeting's voices (null: no one known). */
export function useSetLineSpeaker(meetingId: string) {
  const refresh = useRefresh(meetingId);
  return useMutation({
    mutationFn: ({ seq, speakerId }: { seq: number; speakerId: string | null }) => unwrap(commands.setLineSpeaker(meetingId, seq, speakerId)),
    onSuccess: () => refresh(),
  });
}

/** How many prints each remembered voice has (person null = the owner). */
export function useVoiceMemory() {
  return useQuery({ queryKey: keys.memory(), queryFn: () => unwrap(commands.listVoiceMemory()) });
}

export function useForgetVoice() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (personId: string | null) => unwrap(commands.forgetVoice(personId)),
    onSettled: () => queryClient.invalidateQueries({ queryKey: keys.memory() }),
  });
}
