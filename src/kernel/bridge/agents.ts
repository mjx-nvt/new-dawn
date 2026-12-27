import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type Agent, type AgentGuide, type Judged, type Lesson } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Agent, AgentGuide, Judged, Lesson };

const key = () => ["agents"] as const;

/** The agents that talk to the model, each with the guide in force and its last run. */
export function useAgents() {
  return useQuery({ queryKey: key(), queryFn: () => unwrap(commands.listAgents()) });
}

/** Saves the library's own guide; empty text restores the bundled default. */
export function useSetAgentGuide() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { agent: Agent; text: string }) => unwrap(commands.setAgentGuide(v.agent, v.text)),
    onSuccess: (guides) => queryClient.setQueryData(key(), guides),
  });
}

/** Chooses the model an agent runs on (null = the app's selected model). */
export function useSetAgentModel() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { agent: Agent; model: string | null }) => unwrap(commands.setAgentModel(v.agent, v.model)),
    onSuccess: (guides) => queryClient.setQueryData(key(), guides),
  });
}

export function useResetAgentGuide() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (agent: Agent) => unwrap(commands.resetAgentGuide(agent)),
    onSuccess: (guides) => queryClient.setQueryData(key(), guides),
  });
}

/** "Check now": reads your newest decisions about the agent's work without waiting for a free Mac
 *  (D-052); resolves with how many lines it proposes. */
export function useLearnNow() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (agent: Agent) => unwrap(commands.learnNow(agent)),
    onSettled: () => queryClient.invalidateQueries({ queryKey: key() }),
  });
}

/** Approve adds the proposed line to the agent's guide; Dismiss sets it aside for good. */
export function useJudgeLesson() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { id: string; approve: boolean }) => unwrap(v.approve ? commands.approveLesson(v.id) : commands.dismissLesson(v.id)),
    onSuccess: (guides) => queryClient.setQueryData(key(), guides),
  });
}

/** Stops using a line approved from "What I learned"; it isn't proposed again. */
export function useForgetLearned() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { agent: Agent; line: string }) => unwrap(commands.forgetLearned(v.agent, v.line)),
    onSuccess: (guides) => queryClient.setQueryData(key(), guides),
  });
}
