import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type Modules } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Modules };

/** Until the choice is read, both modules show. */
export const ALL_MODULES: Modules = { projects: true, crm: true };

/** Which modules are on — Projects, CRM (D-059). */
export function useModules() {
  return useQuery({ queryKey: ["modules"], queryFn: () => unwrap(commands.getModules()) });
}

export const setModules = (modules: Modules) => unwrap(commands.setModules(modules));

export function useSetModules() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (modules: Modules) => setModules(modules),
    onSuccess: (modules) => {
      queryClient.setQueryData(["modules"], modules);
      void queryClient.invalidateQueries({ queryKey: ["today"] });
    },
  });
}
