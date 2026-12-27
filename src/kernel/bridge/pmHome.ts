import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { commands, type HomeWidget, type MyActivity, type PmArchived, type PmArchives, type PmHit, type PmQuickLink, type PmRecent, type PmSticky_Serialize, type RecentKind } from "../../bindings";
import { unwrap } from "./unwrap";

/** Plane's Home, Your work and navigation (D-082). */
export type PmSticky = PmSticky_Serialize;
export type { HomeWidget, MyActivity, PmArchived, PmArchives, PmHit, PmQuickLink, PmRecent, RecentKind };

export function usePmStickies() {
  return useQuery({ queryKey: ["pm-stickies"], queryFn: () => unwrap(commands.listPmStickies()) });
}

export function useStickyMutations() {
  const queryClient = useQueryClient();
  const refresh = () => queryClient.invalidateQueries({ queryKey: ["pm-stickies"] });
  return {
    add: useMutation({ mutationFn: (color: string) => unwrap(commands.addPmSticky(color)), onSuccess: refresh }),
    update: useMutation({ mutationFn: ({ id, description, color }: { id: string; description?: string; color?: string }) => unwrap(commands.updatePmSticky(id, description ?? null, color ?? null)), onSuccess: refresh }),
    remove: useMutation({ mutationFn: (id: string) => unwrap(commands.deletePmSticky(id)), onSuccess: refresh }),
  };
}

export function usePmQuickLinks() {
  return useQuery({ queryKey: ["pm-quick-links"], queryFn: () => unwrap(commands.listPmQuickLinks()) });
}

export function useQuickLinkMutations() {
  const queryClient = useQueryClient();
  const refresh = () => queryClient.invalidateQueries({ queryKey: ["pm-quick-links"] });
  return {
    add: useMutation({ mutationFn: ({ title, url }: { title: string; url: string }) => unwrap(commands.addPmQuickLink(title, url)), onSuccess: refresh }),
    remove: useMutation({ mutationFn: (id: string) => unwrap(commands.deletePmQuickLink(id)), onSuccess: refresh }),
  };
}

export function usePmHomeWidgets() {
  return useQuery({ queryKey: ["pm-home-widgets"], queryFn: () => unwrap(commands.pmHomeWidgets()) });
}

export function useSetPmHomeWidgets() {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: (widgets: HomeWidget[]) => unwrap(commands.setPmHomeWidgets(widgets)), onSuccess: (w) => queryClient.setQueryData(["pm-home-widgets"], w) });
}

/** The Projects section's items hidden (Customize navigation). */
export function usePmHiddenNavigation() {
  return useQuery({ queryKey: ["pm-navigation"], queryFn: () => unwrap(commands.pmHiddenNavigation()) });
}

export function useSetPmNavigation() {
  const queryClient = useQueryClient();
  return useMutation({ mutationFn: ({ key, hidden }: { key: string; hidden: boolean }) => unwrap(commands.setPmNavigation(key, hidden)), onSuccess: (h) => queryClient.setQueryData(["pm-navigation"], h) });
}

export function usePmRecents(kind: RecentKind | null) {
  return useQuery({ queryKey: ["pm-recents", kind ?? "all"], queryFn: () => unwrap(commands.listPmRecents(kind)) });
}

/** Opened now (each time it is): first in the Home's Recents. A failure costs nothing but the
 *  entry. */
export function useVisitPm(kind: RecentKind, id: string | undefined) {
  const queryClient = useQueryClient();
  useEffect(() => {
    if (!id) return;
    void unwrap(commands.visitPm(kind, id)).then(
      () => queryClient.invalidateQueries({ queryKey: ["pm-recents"] }),
      () => undefined,
    );
  }, [kind, id, queryClient]);
}

export function usePmArchives() {
  return useQuery({ queryKey: ["pm-archives"], queryFn: () => unwrap(commands.pmArchives()) });
}

export function usePmMyActivity() {
  return useQuery({ queryKey: ["pm-items", "my-activity"], queryFn: () => unwrap(commands.pmMyActivity()) });
}

/** ⌘K: projects, cycles, modules and pages by name. */
export function useSearchPm(query: string) {
  return useQuery({ queryKey: ["pm-search-all", query], queryFn: () => unwrap(commands.searchPm(query)), enabled: query.trim().length > 1 });
}
