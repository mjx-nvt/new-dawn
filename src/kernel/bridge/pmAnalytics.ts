import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { save } from "@tauri-apps/plugin-dialog";
import { commands, type DayCount, type ExportFormat, type ImportProblem, type PmExportReport, type PmImportPreview, type PmImportSummary, type PmOverview, type PmRule } from "../../bindings";
import { devPath } from "./transfer";
import { unwrap } from "./unwrap";

/** Plane's analytics, exports and CSV importer (D-083). */
export type { DayCount, ExportFormat, ImportProblem, PmExportReport, PmImportPreview, PmImportSummary, PmOverview };

export function usePmOverview(projectId: string | null) {
  return useQuery({ queryKey: ["pm-items", "overview", projectId ?? ""], queryFn: () => unwrap(commands.pmOverview(projectId)) });
}

export function usePmCreatedVsResolved(projectId: string | null, from: string, to: string) {
  return useQuery({ queryKey: ["pm-items", "created-resolved", projectId ?? "", from, to], queryFn: () => unwrap(commands.pmCreatedVsResolved(projectId, from, to)) });
}

export function usePmInsights(projectId: string | null, axis: string) {
  return useQuery({ queryKey: ["pm-items", "insights", projectId ?? "", axis], queryFn: () => unwrap(commands.pmInsights(projectId, axis)) });
}

/** The save dialog, then the work items the rules keep as CSV, XLSX or JSON; null when
 *  cancelled. */
export async function exportPmItems(projectId: string | null, rules: PmRule[], format: ExportFormat, label: string): Promise<PmExportReport | null> {
  const name = `${label.replace(/[/:]/g, "-") || "Work items"}.${format}`;
  const path = devPath("__newdawnDevSave") ?? (await save({ defaultPath: name, filters: [{ name: format.toUpperCase(), extensions: [format] }] }));
  if (!path) return null;
  return unwrap(commands.exportPmItems(projectId, rules, format, path, label));
}

export function previewPmImport(projectId: string, path: string): Promise<PmImportPreview> {
  return unwrap(commands.previewPmImport(projectId, path));
}

export function useImportPmItems() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ projectId, path }: { projectId: string; path: string }) => unwrap(commands.importPmItems(projectId, path)),
    // What new work items touch (as a work item made), the states and labels made, the history.
    onSuccess: () =>
      Promise.all(
        ["pm-items", "pm-item", "pm-sub-items", "pm-activity", "pm-comments", "pm-relations", "pm-links", "notices", "notice-counts", "pm-cycles", "pm-modules", "pm-states", "pm-labels", "transfer-jobs"].map((key) =>
          queryClient.invalidateQueries({ queryKey: [key] }),
        ),
      ),
  });
}
