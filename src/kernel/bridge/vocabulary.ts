import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type Term, type TermInput } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Term, TermInput };

const key = () => ["vocabulary"] as const;
const promptKey = () => ["whisper-prompt"] as const;

export function useVocabulary() {
  return useQuery({ queryKey: key(), queryFn: () => unwrap(commands.listVocabulary()) });
}

/** What Whisper is told before the next transcription. */
export function useWhisperPrompt() {
  return useQuery({ queryKey: promptKey(), queryFn: () => unwrap(commands.whisperPromptPreview()) });
}

function useRefresh() {
  const queryClient = useQueryClient();
  return () => {
    void queryClient.invalidateQueries({ queryKey: key() });
    void queryClient.invalidateQueries({ queryKey: promptKey() });
  };
}

export function useSaveTerm() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (term: TermInput) => unwrap(commands.saveVocabularyTerm(term)), onSettled: refresh });
}

export function useDeleteTerm() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.deleteVocabularyTerm(id)), onSettled: refresh });
}
