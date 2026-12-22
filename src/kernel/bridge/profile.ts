import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type OwnerVoice_Serialize, type Profile, type ProfilePatch_Deserialize, type VoiceLang } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Profile, VoiceLang };
export type ProfilePatch = ProfilePatch_Deserialize;
export type OwnerVoice = OwnerVoice_Serialize;

const PROFILE_KEY = ["profile"] as const;

/** You: your name (app-wide; each workspace adds your title) and who attends by default. */
export function useProfile() {
  return useQuery({ queryKey: PROFILE_KEY, queryFn: () => unwrap(commands.getProfile()) });
}

export function useSetProfile() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (patch: ProfilePatch) => unwrap(commands.setProfile(patch)),
    onSuccess: (saved) => queryClient.setQueryData(PROFILE_KEY, saved),
  });
}

const OWNER_VOICE_KEY = ["owner-voice"] as const;

/** Your recorded voice (D-095); polled while a recording runs (its level and length). */
export function useOwnerVoice() {
  return useQuery({
    queryKey: OWNER_VOICE_KEY,
    queryFn: () => unwrap(commands.getOwnerVoice()),
    refetchInterval: (query) => (query.state.data?.recording ? 120 : false),
  });
}

function useOwnerVoiceMutation<T>(run: (input: T) => Promise<OwnerVoice>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: run,
    onSuccess: (voice) => queryClient.setQueryData(OWNER_VOICE_KEY, voice),
    onSettled: () => void queryClient.invalidateQueries({ queryKey: OWNER_VOICE_KEY }),
  });
}

export const useStartOwnerVoice = () => useOwnerVoiceMutation((lang: VoiceLang) => unwrap(commands.startOwnerVoice(lang)));
/** `true` learns your voice from the recording; `false` throws it away. */
export const useStopOwnerVoice = () => useOwnerVoiceMutation((keep: boolean) => unwrap(commands.stopOwnerVoice(keep)));
/** Throws away a take still running (the page that showed it went away). */
export const cancelOwnerVoice = () => unwrap(commands.stopOwnerVoice(false));
export const useForgetOwnerVoice = () => useOwnerVoiceMutation((lang: VoiceLang | null) => unwrap(commands.forgetOwnerVoice(lang)));
