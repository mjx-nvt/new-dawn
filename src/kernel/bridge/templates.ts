import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { commands, type Language, type MeetingTypeView } from "../../bindings";
import { unwrap } from "./unwrap";

export type { MeetingTypeView };

const keys = {
  types: (slug: string) => ["meeting-type-templates", slug] as const,
};

/** The meeting types, the default first (a first one is made if there are none). */
export function useMeetingTypeTemplates(slug: string) {
  return useQuery({ queryKey: keys.types(slug), queryFn: () => unwrap(commands.listMeetingTypeTemplates(slug)), enabled: !!slug });
}

/** Every type mutation returns the fresh list; pickers elsewhere (["meeting-types"]) refresh too. */
function useTypesMutation<V>(slug: string, call: (vars: V) => Promise<MeetingTypeView[]>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: call,
    onSuccess: (list) => store(queryClient, slug, list),
  });
}

function store(queryClient: QueryClient, slug: string, list: MeetingTypeView[]) {
  queryClient.setQueryData(keys.types(slug), list);
  void queryClient.invalidateQueries({ queryKey: ["meeting-types", slug] });
}

export function useCreateMeetingType(slug: string) {
  return useTypesMutation(slug, (v: { name: string; language: Language }) => unwrap(commands.createMeetingType(slug, v.name, v.language)));
}

export function useUpdateMeetingType(slug: string) {
  return useTypesMutation(slug, (v: { id: string; name: string; language: Language }) => unwrap(commands.updateMeetingType(slug, v.id, v.name, v.language)));
}

export function useSetDefaultMeetingType(slug: string) {
  return useTypesMutation(slug, (id: string) => unwrap(commands.setDefaultMeetingType(slug, id)));
}

export function useDeleteMeetingType(slug: string) {
  return useTypesMutation(slug, (id: string) => unwrap(commands.deleteMeetingType(slug, id)));
}
