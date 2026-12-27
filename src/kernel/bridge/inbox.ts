import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { commands, type EmailItem_Serialize, type EmailTask_Serialize } from "../../bindings";
import { invalidateTasks } from "./tasks";
import { unwrap } from "./unwrap";

export type EmailItem = EmailItem_Serialize;
export type EmailTask = EmailTask_Serialize;

/** The emails read, newest first, with what came of each (D-056). */
export function useEmails() {
  return useQuery({ queryKey: ["emails"], queryFn: () => unwrap(commands.listEmails()) });
}

/** After a reading: the lists its proposals landed in. Resolves once the emails list is fresh, so
 *  a button stays busy until its row shows the change. */
function useRefresh() {
  const queryClient = useQueryClient();
  return () => {
    for (const key of ["projects", "project", "commitments-waiting", "commitments-unlinked", "commitments-dismissed", "people-cards", "person"]) void queryClient.invalidateQueries({ queryKey: [key] });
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
