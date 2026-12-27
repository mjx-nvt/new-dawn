import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type CrmProposal_Serialize, type CrmProposalKind } from "../../bindings";
import { unwrap } from "./unwrap";

export type CrmProposal = CrmProposal_Serialize;
export type { CrmProposalKind };

/** The CRM agent's proposals waiting (D-072): all, or those about one record. They arrive in the
 *  background after a summary or an email, so the list looks again every minute. */
export function useCrmProposals(about?: string | null) {
  return useQuery({
    queryKey: ["crm-proposals", about ?? ""],
    queryFn: () => unwrap(commands.listCrmProposals(about ?? null)),
    refetchInterval: 60_000,
  });
}

/** After a decision: the proposals, the CRM's lists and records, Tasks and Today. */
function useRefresh() {
  const queryClient = useQueryClient();
  return () => {
    for (const key of ["crm-proposals", "records", "record", "search", "timeline", "linked"]) void queryClient.invalidateQueries({ queryKey: [key] });
    for (const key of ["tasks", "open-task-count", "today"]) void queryClient.invalidateQueries({ queryKey: [key] });
  };
}

export function useApplyCrmProposal() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.applyCrmProposal(id)), onSettled: refresh });
}

export function useDismissCrmProposal() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.dismissCrmProposal(id)), onSettled: refresh });
}

/** A meeting's ⋯ → Find CRM proposals: reads its summary now; how many it proposed. */
export function useFindCrmProposals() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (meetingId: string) => unwrap(commands.findCrmProposals(meetingId)), onSuccess: refresh });
}
