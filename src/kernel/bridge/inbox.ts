import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { useEffect } from "react";
import { commands, events, type EmailItem_Serialize, type EmailTask_Serialize, type MailboxStatus } from "../../bindings";
import { invalidateTasks } from "./tasks";
import { unwrap } from "./unwrap";

export type EmailItem = EmailItem_Serialize;
export type EmailTask = EmailTask_Serialize;
export type { MailboxStatus };

/** The emails read, newest first, with what came of each (D-056). */
export function useEmails() {
  return useQuery({ queryKey: ["emails"], queryFn: () => unwrap(commands.listEmails()) });
}

/** After a reading: the lists its proposals landed in. Resolves once the emails list is fresh, so
 *  a button stays busy until its row shows the change. */
function useRefresh() {
  const queryClient = useQueryClient();
  return () => {
    for (const key of ["project-emails", "projects", "project", "commitments-waiting", "commitments-unlinked", "commitments-dismissed", "people-cards", "person"]) void queryClient.invalidateQueries({ queryKey: [key] });
    invalidateTasks(queryClient);
    return queryClient.invalidateQueries({ queryKey: ["emails"] });
  };
}

/** Reads the email selected in Apple Mail. */
export function useReadMail() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: () => unwrap(commands.readMailSelection()), onSettled: refresh });
}

/** Picks an .eml file and reads it; resolves with null when the picker is cancelled. */
export function useReadEmailFile() {
  const refresh = useRefresh();
  return useMutation({
    mutationFn: async () => {
      const picked = await open({ multiple: false, directory: false, filters: [{ name: "Email", extensions: ["eml"] }] });
      return typeof picked === "string" ? unwrap(commands.readEmailFile(picked)) : null;
    },
    onSettled: refresh,
  });
}

/** Forget: the email's text and its proposals still waiting go. */
export function useForgetEmail() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.forgetEmail(id)), onSettled: refresh });
}

/** Add to Tasks: an email's proposed task becomes yours. */
export function useAddEmailTask() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.addEmailTask(id)), onSettled: refresh });
}

/** Dismiss an email's proposed task. */
export function useDismissEmailTask() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.dismissEmailTask(id)), onSettled: refresh });
}

/** A project's emails, oldest first: its conversations (D-110). */
export function useProjectEmails(projectId: string) {
  return useQuery({ queryKey: ["project-emails", projectId], queryFn: () => unwrap(commands.projectEmails(projectId)) });
}

/** An email's text; opening it marks it read (the lists refresh once it's fetched). */
export function useEmailText(id: string | null) {
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: ["email-text", id],
    enabled: id != null,
    queryFn: async () => {
      const text = await unwrap(commands.openEmail(id ?? ""));
      void queryClient.invalidateQueries({ queryKey: ["emails"] });
      void queryClient.invalidateQueries({ queryKey: ["project-emails"] });
      void queryClient.invalidateQueries({ queryKey: ["today"] });
      return text;
    },
  });
}

/** Read with AI: the Email reading agent on a kept email (D-110). */
export function useReadEmailWithAi() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.readEmailWithAi(id)), onSettled: refresh });
}

/** Files an email's conversation in a project, or takes it out (null). */
export function useFileEmail() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: ({ id, projectId }: { id: string; projectId: string | null }) => unwrap(commands.fileEmail(id, projectId)), onSettled: refresh });
}

/** .eml files into a project: picked (no paths given) or dropped; resolves with how many were new,
 *  or null when the picker is cancelled. */
export function useAddProjectEmails(projectId: string) {
  const refresh = useRefresh();
  return useMutation({
    mutationFn: async (dropped?: string[]) => {
      const picked = dropped ?? (await open({ multiple: true, directory: false, filters: [{ name: "Email", extensions: ["eml"] }] }));
      const paths = picked == null ? [] : Array.isArray(picked) ? picked : [picked];
      return paths.length ? unwrap(commands.addProjectEmails(projectId, paths)) : null;
    },
    onSettled: refresh,
  });
}

/** New Dawn's mailbox: its address, when it was read, what went wrong (D-110). */
export function useMailbox() {
  return useQuery({ queryKey: ["mailbox"], queryFn: () => unwrap(commands.mailboxStatus()) });
}

function useMailboxChanged() {
  const queryClient = useQueryClient();
  const refresh = useRefresh();
  return (status: MailboxStatus) => {
    queryClient.setQueryData(["mailbox"], status);
    return refresh();
  };
}

export function useSetMailbox() {
  const changed = useMailboxChanged();
  return useMutation({ mutationFn: ({ address, password }: { address: string; password: string }) => unwrap(commands.setMailbox(address, password)), onSuccess: changed });
}

export function useRemoveMailbox() {
  const changed = useMailboxChanged();
  return useMutation({ mutationFn: () => unwrap(commands.removeMailbox()), onSuccess: changed });
}

/** Refresh: reads New Dawn's mailbox now. */
export function useRefreshMailbox() {
  const changed = useMailboxChanged();
  return useMutation({ mutationFn: () => unwrap(commands.refreshMailbox()), onSuccess: changed });
}

/** Once in the main window: when the mailbox was read (in the background too), the lists refresh. */
export function useEmailsSync() {
  const queryClient = useQueryClient();
  useEffect(() => {
    const unlisten = events.emailsChanged.listen(() => {
      for (const key of ["emails", "project-emails", "mailbox", "today"]) void queryClient.invalidateQueries({ queryKey: [key] });
    });
    return () => void unlisten.then((f) => f());
  }, [queryClient]);
}
