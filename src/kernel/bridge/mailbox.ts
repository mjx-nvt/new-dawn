import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { commands, type Blocked, type CalendarEvent, type EmailMessage, type EmailThread, type EmailThreads, type MailSettings, type Participant } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Blocked, CalendarEvent, EmailMessage, EmailThread, EmailThreads, MailSettings, Participant };

/** Apple Mail as the connected account (D-066, 0.10.9): a record's threads and calendar, the
 *  mail settings and the blocklist. Mail answers on this Mac; nothing is fetched or sent. */

const threadsKey = (object: string, id: string) => ["email-threads", object, id];

/** The record's threads from the cache (Mail is asked again when the last read is old). */
export function useEmailThreads(object: string, id: string) {
  return useQuery({ queryKey: threadsKey(object, id), queryFn: () => unwrap(commands.listEmailThreads(object, id, false)), enabled: !!object && !!id, staleTime: 60_000 });
}

/** Refresh: Mail is asked now. */
export function useRefreshEmailThreads(object: string, id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => unwrap(commands.listEmailThreads(object, id, true)),
    onSuccess: (data) => queryClient.setQueryData(threadsKey(object, id), data),
  });
}

export function useEmailMessages(threadId: string | null) {
  return useQuery({ queryKey: ["email-messages", threadId ?? ""], queryFn: () => unwrap(commands.listEmailMessages(threadId ?? "")), enabled: !!threadId });
}

export function useMailSettings() {
  return useQuery({ queryKey: ["mail-settings"], queryFn: () => unwrap(commands.mailSettings()) });
}

export function useSetMailSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (settings: MailSettings) => unwrap(commands.setMailSettings(settings)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["mail-settings"] });
      void queryClient.invalidateQueries({ queryKey: ["email-threads"] });
    },
  });
}

export function useBlocklist() {
  return useQuery({ queryKey: ["blocklist"], queryFn: () => unwrap(commands.listBlocklist()) });
}

function useRefreshBlocklist() {
  const queryClient = useQueryClient();
  return () => {
    void queryClient.invalidateQueries({ queryKey: ["blocklist"] });
    void queryClient.invalidateQueries({ queryKey: ["email-threads"] });
  };
}

export function useBlockHandle() {
  const refresh = useRefreshBlocklist();
  return useMutation({ mutationFn: (handle: string) => unwrap(commands.blockHandle(handle)), onSuccess: refresh });
}

export function useUnblockHandle() {
  const refresh = useRefreshBlocklist();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.unblockHandle(id)), onSuccess: refresh });
}

/** A person the CRM didn't know, from a thread's participant. */
export function useAddPersonFromEmail() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ handle, name }: { handle: string; name: string }) => unwrap(commands.addPersonFromEmail(handle, name)),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["email-threads"] });
      void queryClient.invalidateQueries({ queryKey: ["records"] });
    },
  });
}

export function useCalendarEvents(object: string, id: string) {
  return useQuery({ queryKey: ["calendar-events", object, id], queryFn: () => unwrap(commands.calendarEvents(object, id)), enabled: !!object && !!id });
}

/** Whether Mail is running on this Mac, looked at now and then (the Accounts pane). */
export function useMailRunning() {
  return useQuery({ queryKey: ["mail-running"], queryFn: () => unwrap(commands.mailRunning()), refetchInterval: 15_000 });
}

/** Mail shows the message (its `message:` URL names the Message-ID). */
export function openInMail(messageId: string): Promise<void> {
  return openUrl(`message://${encodeURIComponent(`<${messageId}>`)}`);
}

/** A pre-filled draft in Mail; sending stays yours. */
export function draftEmail(address: string): Promise<void> {
  return openUrl(`mailto:${address}`);
}
