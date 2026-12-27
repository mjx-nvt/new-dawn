import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type Project, type ProjectDossier, type ProjectPatch, type ProjectStatus, type ProjectUpdate, type UpdateField } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Project, ProjectDossier, ProjectPatch, ProjectStatus, ProjectUpdate, UpdateField };

const listKey = () => ["projects"] as const;
const projectKey = (id: string) => ["project", id] as const;

/** The projects (D-054): active first, then on hold, then done. */
export function useProjects() {
  // Proposals arrive in the background after a summary: look again every minute.
  return useQuery({ queryKey: listKey(), queryFn: () => unwrap(commands.listProjects()), refetchInterval: 60_000 });
}

/** A project's page: the project, the updates waiting for you, its history and meetings. */
export function useProject(id: string) {
  // Proposals arrive in the background after a summary: look again every minute, as the list.
  return useQuery({ queryKey: projectKey(id), queryFn: () => unwrap(commands.getProject(id)), refetchInterval: 60_000 });
}

function useRefresh() {
  const queryClient = useQueryClient();
  return () => {
    void queryClient.invalidateQueries({ queryKey: ["projects"] });
    void queryClient.invalidateQueries({ queryKey: ["project"] });
    // Plane's side shows the name and the status too (D-073), and an applied proposal makes or
    // changes its work items (D-085).
    for (const key of ["pm-projects", "pm-project", "pm-items", "pm-item", "pm-sub-items", "pm-activity", "pm-comments", "pm-cycles", "notices", "notice-counts", "today"]) {
      void queryClient.invalidateQueries({ queryKey: [key] });
    }
  };
}

export function useUpdateProject() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (v: { id: string; patch: ProjectPatch }) => unwrap(commands.updateProject(v.id, v.patch)), onSuccess: refresh });
}

export function useDeleteProject() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.deleteProject(id)), onSuccess: refresh });
}

/** Apply puts the proposed change into the project; Dismiss sets it aside. */
export function useDecideUpdate() {
  const refresh = useRefresh();
  return useMutation({
    mutationFn: (v: { id: string; apply: boolean }) => unwrap(v.apply ? commands.applyProjectUpdate(v.id) : commands.dismissProjectUpdate(v.id)),
    onSettled: refresh,
  });
}

/** "Find project updates" for a meeting, now; resolves with how many it proposed. */
export function useFindProjectUpdates() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (meetingId: string) => unwrap(commands.findProjectUpdates(meetingId)), onSuccess: refresh });
}
