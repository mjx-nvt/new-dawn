import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type MeetingSpeaker_Serialize, type MeetingSpeakers_Serialize, type VoiceMemory_Serialize, type VoiceState, type Who } from "../../bindings";
import { unwrap } from "./unwrap";

export type { VoiceState, Who };
export type MeetingSpeaker = MeetingSpeaker_Serialize;
export type MeetingSpeakers = MeetingSpeakers_Serialize;
export type VoiceMemory = VoiceMemory_Serialize;

const keys = {
  speakers: (slug: string, id: string) => ["speakers", slug, id] as const,
  memory: (slug: string) => ["voice-memory", slug] as const,
};

/** A meeting's voices (D-093); polled while they're being found. */
export function useMeetingSpeakers(slug: string | undefined, meetingId: string) {
  return useQuery({
    queryKey: keys.speakers(slug ?? "", meetingId),
    queryFn: () => unwrap(commands.listMeetingSpeakers(slug ?? "", meetingId)),
    enabled: !!slug,
    refetchInterval: (q) => (q.state.data?.running ? 3000 : false),
  });
}

function useRefresh(slug: string, meetingId: string) {
  const queryClient = useQueryClient();
  return (speakers?: MeetingSpeakers) => {
    if (speakers) queryClient.setQueryData(keys.speakers(slug, meetingId), speakers);
    else void queryClient.invalidateQueries({ queryKey: keys.speakers(slug, meetingId) });
    void queryClient.invalidateQueries({ queryKey: ["transcript", slug, meetingId] });
    void queryClient.invalidateQueries({ queryKey: keys.memory(slug) });
  };
}

/** Finds who spoke in a meeting that has a transcript; resolves when done (minutes for an hour). */
export function useFindSpeakers(slug: string, meetingId: string) {
  const refresh = useRefresh(slug, meetingId);
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => unwrap(commands.findMeetingSpeakers(slug, meetingId)),
    onMutate: () => queryClient.setQueryData<MeetingSpeakers>(keys.speakers(slug, meetingId), (d) => (d ? { ...d, running: true } : d)),
    onSuccess: refresh,
    onError: () => refresh(),
  });
}

/** Says who a voice is; naming remembers the voice for the next meetings. */
export function useNameSpeaker(slug: string, meetingId: string) {
  const refresh = useRefresh(slug, meetingId);
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ speakerId, who }: { speakerId: string; who: Who }) => unwrap(commands.nameMeetingSpeaker(slug, meetingId, speakerId, who)),
    onSuccess: (data, { who }) => {
      refresh(data);
      if (who.kind === "new") void queryClient.invalidateQueries({ queryKey: ["people", slug] });
    },
  });
}

/** One line said by another of the meeting's voices (null: no one known). */
export function useSetLineSpeaker(slug: string, meetingId: string) {
  const refresh = useRefresh(slug, meetingId);
  return useMutation({
    mutationFn: ({ seq, speakerId }: { seq: number; speakerId: string | null }) => unwrap(commands.setLineSpeaker(slug, meetingId, seq, speakerId)),
    onSuccess: () => refresh(),
  });
}

/** How many prints each remembered voice has (person null = the owner). */
export function useVoiceMemory(slug: string) {
  return useQuery({ queryKey: keys.memory(slug), queryFn: () => unwrap(commands.listVoiceMemory(slug)), enabled: !!slug });
}

export function useForgetVoice(slug: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (personId: string | null) => unwrap(commands.forgetVoice(slug, personId)),
    onSettled: () => queryClient.invalidateQueries({ queryKey: keys.memory(slug) }),
  });
}
