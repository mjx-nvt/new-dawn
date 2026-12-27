import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { commands, type Language, type MeetingTypeView } from "../../bindings";
import { unwrap } from "./unwrap";

export type { MeetingTypeView };

const keys = {
  types: () => ["meeting-type-templates"] as const,
};

/** The meeting types, the default first (a first one is made if there are none). */
export function useMeetingTypeTemplates() {
  return useQuery({ queryKey: keys.types(), queryFn: () => unwrap(commands.listMeetingTypeTemplates()) });
}

/** Every type mutation returns the fresh list; pickers elsewhere (["meeting-types"]) refresh too. */
function useTypesMutation<V>(call: (vars: V) => Promise<MeetingTypeView[]>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: call,
    onSuccess: (list) => store(queryClient, list),
  });
}

function store(queryClient: QueryClient, list: MeetingTypeView[]) {
  queryClient.setQueryData(keys.types(), list);
  void queryClient.invalidateQueries({ queryKey: ["meeting-types"] });
}

export function useCreateMeetingType() {
  return useTypesMutation((v: { name: string; language: Language }) => unwrap(commands.createMeetingType(v.name, v.language)));
}

export function useUpdateMeetingType() {
  return useTypesMutation((v: { id: string; name: string; language: Language }) => unwrap(commands.updateMeetingType(v.id, v.name, v.language)));
}

export function useSetDefaultMeetingType() {
  return useTypesMutation((id: string) => unwrap(commands.setDefaultMeetingType(id)));
}

export function useDeleteMeetingType() {
  return useTypesMutation((id: string) => unwrap(commands.deleteMeetingType(id)));
}
