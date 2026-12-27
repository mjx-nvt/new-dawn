import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type Commitment, type CommitmentStatus, type MetIn, type PersonCard, type PersonDossier } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Commitment, CommitmentStatus, MetIn, PersonCard, PersonDossier };

/** Everyone in the people memory, with last contact and commitments (D-055). */
export function usePeopleCards() {
  return useQuery({ queryKey: ["people-cards"], queryFn: () => unwrap(commands.listPeopleCards()) });
}

/** Commitments from new summaries, waiting for you; they arrive after a summary, so it looks again
 *  every minute (the sidebar's count). */
export function useWaitingCommitments() {
  return useQuery({
    queryKey: ["commitments-waiting"],
    queryFn: () => unwrap(commands.listWaitingCommitments()),
    refetchInterval: 60_000,
  });
}

/** Confirmed commitments of someone the people memory doesn't know (an organisation, a name). */
export function useUnlinkedCommitments() {
  return useQuery({ queryKey: ["commitments-unlinked"], queryFn: () => unwrap(commands.listUnlinkedCommitments()) });
}

/** The newest dismissed, for Undo. */
export function useDismissedCommitments() {
  return useQuery({ queryKey: ["commitments-dismissed"], queryFn: () => unwrap(commands.listDismissedCommitments()) });
}

export function usePerson(id: string) {
  return useQuery({ queryKey: ["person", id], queryFn: () => unwrap(commands.getPerson(id)) });
}

function useRefresh() {
  const queryClient = useQueryClient();
  return () => {
    for (const key of ["people-cards", "commitments-waiting", "commitments-unlinked", "commitments-dismissed", "person"]) void queryClient.invalidateQueries({ queryKey: [key] });
  };
}

/** Confirm (open), kept, dropped or dismissed. */
export function useSetCommitmentStatus() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (v: { id: string; status: CommitmentStatus }) => unwrap(commands.setCommitmentStatus(v.id, v.status)), onSettled: refresh });
}

/** "Look through earlier meetings": resolves with how many commitments it found. */
export function useCollectCommitments() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: () => unwrap(commands.collectCommitments()), onSuccess: refresh });
}

export function useSetPersonNotes() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (v: { id: string; notes: string }) => unwrap(commands.setPersonNotes(v.id, v.notes)), onSuccess: refresh });
}
