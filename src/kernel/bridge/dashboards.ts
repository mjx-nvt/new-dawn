import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type Axis, type ChartConfig, type ChartData, type LayoutInput, type Measure } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Axis, ChartConfig, ChartData, Measure };

/** Dashboards (D-067, 0.10.10): a dashboard's own layout, its copy, and the chart query. */

export function useDashboardLayout(id: string | undefined) {
  return useQuery({ queryKey: ["dashboard-layout", id ?? ""], queryFn: () => unwrap(commands.dashboardLayout(id ?? "")), enabled: !!id });
}

export function useSaveDashboardLayout(id: string | undefined) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: LayoutInput) => unwrap(commands.saveDashboardLayout(id ?? "", input)),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["dashboard-layout", id ?? ""] }),
  });
}

export function useDuplicateDashboard() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrap(commands.duplicateDashboard(id)),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: ["records", "dashboard"] }),
  });
}

/** A chart's data. The key starts like the records' queries, so every change the UI already
 *  announces for the object refreshes the chart too. */
export function useChartData(config: ChartConfig | null) {
  return useQuery({
    queryKey: ["records", config?.source ?? "", "chart", config],
    queryFn: () => unwrap(commands.chartData(config as ChartConfig)),
    enabled: !!config,
    placeholderData: (previous) => previous,
  });
}
