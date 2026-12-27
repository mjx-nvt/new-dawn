import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  commands,
  type Automations_Deserialize,
  type EstimateInput,
  type EstimateKind,
  type Features,
  type LabelInput_Deserialize,
  type Network,
  type NewPmProject_Deserialize,
  type PmEstimate_Serialize,
  type PmLabel_Serialize,
  type PmProject_Serialize,
  type PmProjectPatch_Deserialize,
  type PmState,
  type StateGroup,
  type StateInput,
  type StatePatch_Deserialize,
} from "../../bindings";
import { unwrap } from "./unwrap";

/** Plane's projects and their settings (D-073). */
export type PmProject = PmProject_Serialize;
export type PmProjectPatch = PmProjectPatch_Deserialize;
export type NewPmProject = NewPmProject_Deserialize;
export type PmLabel = PmLabel_Serialize;
export type PmEstimate = PmEstimate_Serialize;
export type Automations = Automations_Deserialize;
export type { EstimateInput, EstimateKind, Features, Network, PmState, StateGroup, StateInput };

const projectsKey = () => ["pm-projects"] as const;

/** After a change to a project: both lists (Plane's and the dossier's), its page, Today. */
function useRefreshProjects() {
  const queryClient = useQueryClient();
  return () => {
    for (const key of ["pm-projects", "pm-project", "projects", "project", "today"]) void queryClient.invalidateQueries({ queryKey: [key] });
  };
}

export function usePmProjects() {
  return useQuery({ queryKey: projectsKey(), queryFn: () => unwrap(commands.listPmProjects()) });
}

export function usePmProject(id: string) {
  return useQuery({ queryKey: ["pm-project", id], queryFn: () => unwrap(commands.getPmProject(id)), enabled: !!id });
}

export function useCreatePmProject() {
  const refresh = useRefreshProjects();
  return useMutation({ mutationFn: (project: NewPmProject) => unwrap(commands.createPmProject(project)), onSuccess: refresh });
}

export function useUpdatePmProject() {
  const queryClient = useQueryClient();
  const refresh = useRefreshProjects();
  return useMutation({
    mutationFn: ({ id, patch }: { id: string; patch: PmProjectPatch }) => unwrap(commands.updatePmProject(id, patch)),
    // The answer is the project now: the next edit builds on it, not on a stale copy.
    onSuccess: (p) => {
      queryClient.setQueryData(["pm-project", p.id], p);
      refresh();
    },
  });
}

export function useArchivePmProject() {
  const refresh = useRefreshProjects();
  return useMutation({ mutationFn: ({ id, archived }: { id: string; archived: boolean }) => unwrap(commands.archivePmProject(id, archived)), onSuccess: refresh });
}

/** A project's states; every change answers with the whole list. */
export function usePmStates(projectId: string) {
  return useQuery({ queryKey: ["pm-states", projectId], queryFn: () => unwrap(commands.listPmStates(projectId)), enabled: !!projectId });
}

export function usePmStateMutation<V>(projectId: string, call: (vars: V) => Promise<PmState[]>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (vars: V) => call(vars),
    onSuccess: (states) => {
      queryClient.setQueryData(["pm-states", projectId], states);
      void queryClient.invalidateQueries({ queryKey: ["pm-project", projectId] });
    },
  });
}

export const stateCalls = {
  create: (v: { projectId: string; input: StateInput }) => unwrap(commands.createPmState(v.projectId, v.input)),
  update: (v: { id: string; patch: StatePatch_Deserialize }) => unwrap(commands.updatePmState(v.id, v.patch)),
  setDefault: (id: string) => unwrap(commands.setDefaultPmState(id)),
  remove: (id: string) => unwrap(commands.deletePmState(id)),
  move: (v: { id: string; up: boolean }) => unwrap(commands.movePmState(v.id, v.up)),
};

export function usePmLabels(projectId: string) {
  return useQuery({ queryKey: ["pm-labels", projectId], queryFn: () => unwrap(commands.listPmLabels(projectId)), enabled: !!projectId });
}

export function usePmLabelMutation<V>(projectId: string, call: (vars: V) => Promise<PmLabel[]>) {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: (vars: V) => call(vars), onSuccess: (labels) => queryClient.setQueryData(["pm-labels", projectId], labels) });
}

export const labelCalls = {
  create: (v: { projectId: string; input: LabelInput_Deserialize }) => unwrap(commands.createPmLabel(v.projectId, v.input)),
  update: (v: { id: string; input: LabelInput_Deserialize }) => unwrap(commands.updatePmLabel(v.id, v.input)),
  remove: (id: string) => unwrap(commands.deletePmLabel(id)),
};

export function usePmEstimates(projectId: string) {
  return useQuery({ queryKey: ["pm-estimates", projectId], queryFn: () => unwrap(commands.listPmEstimates(projectId)), enabled: !!projectId });
}

export function usePmEstimateMutation<V>(projectId: string, call: (vars: V) => Promise<PmEstimate[]>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (vars: V) => call(vars),
    onSuccess: (estimates) => {
      queryClient.setQueryData(["pm-estimates", projectId], estimates);
      void queryClient.invalidateQueries({ queryKey: ["pm-project", projectId] });
    },
  });
}

export const estimateCalls = {
  create: (v: { projectId: string; input: EstimateInput }) => unwrap(commands.createPmEstimate(v.projectId, v.input)),
  update: (v: { id: string; input: EstimateInput }) => unwrap(commands.updatePmEstimate(v.id, v.input)),
  disable: (projectId: string) => unwrap(commands.disablePmEstimates(projectId)),
};
