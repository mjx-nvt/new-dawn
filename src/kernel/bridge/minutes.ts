import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type MinutesExport, type MinutesFile } from "../../bindings";
import { unwrap } from "./unwrap";

export type { MinutesExport, MinutesFile };

const exportsKey = (meetingId: string) => ["minutes-exports", meetingId] as const;

/** The meeting's files: PDFs, and Word documents exported before 0.13.0. */
export function useMinutesExports(meetingId: string) {
  return useQuery({ queryKey: exportsKey(meetingId), queryFn: () => unwrap(commands.listMinutesExports(meetingId)) });
}

/** The minutes as a PDF from the print page (`html`, the canvas's sheets). */
export function useExportMinutesPdf(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ html, fileName }: { html: string; fileName: string | null }) => unwrap(commands.exportMinutesPdf(meetingId, html, fileName)),
    onSettled: () => queryClient.invalidateQueries({ queryKey: exportsKey(meetingId) }),
  });
}

/** Moves the export's files to the Trash and drops it from the list. */
export function useDeleteExport(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (exportId: string) => unwrap(commands.deleteMinutesExport(exportId)),
    onSettled: () => queryClient.invalidateQueries({ queryKey: exportsKey(meetingId) }),
  });
}

export function openMinutesFile(exportId: string, file: MinutesFile, reveal: boolean): Promise<null> {
  return unwrap(commands.openMinutesFile(exportId, file, reveal));
}

// ---- the minutes as a document (plan v6, D-099) ----

export type Minutes = import("../../bindings").Minutes_Serialize;
export type { MinutesVersion } from "../../bindings";

const docKey = (meetingId: string) => ["minutes-doc", meetingId] as const;
const versionsKey = (meetingId: string) => ["minutes-versions", meetingId] as const;

/** The meeting's minutes: made from the summary the first time, in step with it until edited. */
export function useMinutes(meetingId: string, enabled = true) {
  return useQuery({ queryKey: docKey(meetingId), enabled, queryFn: () => unwrap(commands.getMinutes(meetingId)), retry: false });
}

function useMinutesMutation<T>(meetingId: string, run: (input: T) => Promise<Minutes>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: run,
    onSuccess: (minutes) => {
      queryClient.setQueryData(docKey(meetingId), minutes);
      void queryClient.invalidateQueries({ queryKey: versionsKey(meetingId) });
    },
  });
}

/** The owner's edit (the editor's JSON). */
export function useSaveMinutes(meetingId: string) {
  return useMinutesMutation(meetingId, (doc: string) => unwrap(commands.saveMinutes(meetingId, doc)));
}

/** Made again from the summary, in `labels` when given; what they were becomes a version. */
export function useRegenerateMinutes(meetingId: string) {
  return useMinutesMutation(meetingId, (labels: import("../../bindings").Labels | null) => unwrap(commands.regenerateMinutes(meetingId, labels)));
}

/** The brand for these minutes (null: the entity's). */
export function useSetMinutesBrand(meetingId: string) {
  return useMinutesMutation(meetingId, (brandId: string | null) => unwrap(commands.setMinutesBrand(meetingId, brandId)));
}

export function useMinutesVersions(meetingId: string, enabled: boolean) {
  return useQuery({ queryKey: versionsKey(meetingId), enabled, queryFn: () => unwrap(commands.listMinutesVersions(meetingId)) });
}

export function useRestoreMinutes(meetingId: string) {
  return useMinutesMutation(meetingId, (versionId: string) => unwrap(commands.restoreMinutesVersion(meetingId, versionId)));
}
