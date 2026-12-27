import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type AssistantAgent, type AssistantAgentInput_Deserialize, type ChatMessage, type ChatThread } from "../../bindings";
import { unwrap } from "./unwrap";
import { refreshAfterRun } from "./workflows";

export type { AssistantAgent, ChatMessage, ChatThread };
export type AssistantAgentInput = AssistantAgentInput_Deserialize;

/** The CRM's assistant (D-070, 0.10.13): its agents, the chats, a question, the proposals. */

export const ASSISTANT_TOOLS: { name: string; label: string; writes: boolean }[] = [
  { name: "find_records", label: "Find records", writes: false },
  { name: "count_records", label: "Count records", writes: false },
  { name: "aggregate", label: "Sum, average, smallest, largest", writes: false },
  { name: "open_record", label: "Open a record", writes: false },
  { name: "propose_create", label: "Propose a new record", writes: true },
  { name: "propose_update", label: "Propose a change", writes: true },
  { name: "propose_note", label: "Propose a note", writes: true },
];

export function useAssistantAgents() {
  return useQuery({ queryKey: ["assistant-agents"], queryFn: () => unwrap(commands.listAssistantAgents()) });
}

export function useSaveAssistantAgent() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: AssistantAgentInput) => unwrap(commands.saveAssistantAgent(input)),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["assistant-agents"] }),
  });
}

export function useDeleteAssistantAgent() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrap(commands.deleteAssistantAgent(id)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["assistant-agents"] });
      void queryClient.invalidateQueries({ queryKey: ["chat-threads"] });
    },
  });
}

/** The chats, newest first: all, or a record's. */
export function useChatThreads(on: { object: string; id: string } | null) {
  return useQuery({
    queryKey: ["chat-threads", on?.object ?? "", on?.id ?? ""],
    queryFn: () => unwrap(commands.listChatThreads(on?.object ?? null, on?.id ?? null)),
  });
}

export function useNewChatThread() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ agentId, on }: { agentId: string | null; on: { object: string; id: string } | null }) => unwrap(commands.newChatThread(agentId, on?.object ?? "", on?.id ?? "")),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["chat-threads"] }),
  });
}

export function useDeleteChatThread() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrap(commands.deleteChatThread(id)),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["chat-threads"] }),
  });
}

export function useChatMessages(threadId: string | null) {
  return useQuery({ queryKey: ["chat-messages", threadId ?? ""], queryFn: () => unwrap(commands.chatMessages(threadId ?? "")), enabled: !!threadId });
}

/** A question: the thread comes back with the agent's turn in it. */
export function useAskAssistant() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ threadId, text }: { threadId: string; text: string }) => unwrap(commands.askAssistant(threadId, text)),
    onSuccess: (messages, { threadId }) => {
      queryClient.setQueryData(["chat-messages", threadId], messages);
      void queryClient.invalidateQueries({ queryKey: ["chat-threads"] });
    },
    onError: (_e, { threadId }) => void queryClient.invalidateQueries({ queryKey: ["chat-messages", threadId] }),
  });
}

/** Apply or dismiss a proposal; an applied one changed records, so they're read again. */
export function useProposalAction(threadId: string | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ messageId, action }: { messageId: string; action: "apply" | "dismiss" }) => unwrap(action === "apply" ? commands.applyChatProposal(messageId) : commands.dismissChatProposal(messageId)),
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: ["chat-messages", threadId ?? ""] });
      refreshAfterRun(queryClient);
    },
  });
}

/** Opens the assistant's panel — on a record, or for a chat of its own. */
export function askAssistant(on?: { object: string; id: string; label?: string; objectLabel?: string }) {
  window.dispatchEvent(new CustomEvent("newdawn:ask-ai", { detail: on ?? null }));
}
