import { openUrl } from "@tauri-apps/plugin-opener";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type ApiKey_Serialize, type ApiStatus, type Delivery_Serialize, type HookFormat, type NewApiKey_Serialize, type Webhook, type WebhookInput_Deserialize } from "../../bindings";
import { unwrap } from "./unwrap";

/** The local API (D-071, 0.10.14): on/off and its address, keys, webhooks — Twenty's and, with
 *  D-084, Plane's (the same keys; webhooks by format). */
export type { ApiStatus, HookFormat, Webhook };
export type ApiKey = ApiKey_Serialize;
export type NewApiKey = NewApiKey_Serialize;
export type Delivery = Delivery_Serialize;
export type WebhookInput = WebhookInput_Deserialize;

export function useApiStatus() {
  return useQuery({ queryKey: ["api-status"], queryFn: () => unwrap(commands.apiStatus()) });
}

export function useSetApiEnabled() {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: (on: boolean) => unwrap(commands.setApiEnabled(on)), onSuccess: (status) => queryClient.setQueryData(["api-status"], status) });
}

export function useApiKeys() {
  return useQuery({ queryKey: ["api-keys"], queryFn: () => unwrap(commands.listApiKeys()) });
}

export function useCreateApiKey() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ name, description, expiresDays }: { name: string; description?: string; expiresDays: number | null }) => unwrap(commands.createApiKey(name, description ?? "", expiresDays)),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["api-keys"] }),
  });
}

export function useRevokeApiKey() {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.revokeApiKey(id)), onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["api-keys"] }) });
}

export function useWebhooks(format: HookFormat = "twenty") {
  return useQuery({ queryKey: ["webhooks", format], queryFn: () => unwrap(commands.listWebhooks(format)) });
}

export function useSaveWebhook() {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: (input: WebhookInput) => unwrap(commands.saveWebhook(input)), onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["webhooks"] }) });
}

/** A new secret for a webhook: the old one stops at once. */
export function useRegenerateWebhookSecret() {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.regenerateWebhookSecret(id)), onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["webhooks"] }) });
}

export function useDeleteWebhook() {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.deleteWebhook(id)), onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["webhooks"] }) });
}

/** A webhook's last deliveries, read again every few seconds while shown. */
export function useWebhookDeliveries(webhookId: string | null) {
  return useQuery({ queryKey: ["webhook-deliveries", webhookId ?? ""], queryFn: () => unwrap(commands.webhookDeliveries(webhookId ?? "")), enabled: !!webhookId, refetchInterval: 5000 });
}

/** The docs page of the running API, in the browser (an address on this Mac). */
export function openApiDocs(address: string): Promise<void> {
  if (!/^http:\/\/localhost:\d+$/.test(address)) return Promise.reject(new Error("The local API isn't running"));
  return openUrl(`${address}/docs`);
}
