import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { openPath, openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import {
  commands,
  type ItemInput_Deserialize,
  type ItemPatch_Deserialize,
  type PmActivity_Serialize,
  type PmAttachment,
  type PmBulkAction,
  type PmDisplay,
  type PmItemRef,
  type PmLink,
  type PmRelation,
  type PmRelationKind,
  type PmComment_Serialize,
  type PmDraft_Serialize,
  type PmItem_Serialize,
  type PmVersion_Serialize,
  type Priority,
  type Reaction,
} from "../../bindings";
import type { Attached } from "./files";
import { unwrap } from "./unwrap";

/** Plane's work items (D-074). */
export type PmItem = PmItem_Serialize;
export type ItemInput = ItemInput_Deserialize;
export type ItemPatch = ItemPatch_Deserialize;
export type PmComment = PmComment_Serialize;
export type PmActivity = PmActivity_Serialize;
export type PmVersion = PmVersion_Serialize;
export type PmDraft = PmDraft_Serialize;
export type { PmAttachment, PmBulkAction, PmDisplay, PmItemRef, PmLink, PmRelation, PmRelationKind, Priority, Reaction };

/** After any change to items: the lists, the items, their comments and activity, the drafts. */
function useRefresh() {
  const queryClient = useQueryClient();
  return () => {
    for (const key of ["pm-items", "pm-item", "pm-sub-items", "pm-activity", "pm-versions", "pm-comments", "pm-reactions", "pm-drafts", "pm-relations", "pm-links", "pm-attachments", "notices", "notice-counts", "pm-cycles", "pm-modules", "pm-intake"]) void queryClient.invalidateQueries({ queryKey: [key] });
  };
}

export function usePmItems(projectId: string, archived = false) {
  return useQuery({ queryKey: ["pm-items", projectId, archived], queryFn: () => unwrap(commands.listPmItems(projectId, archived)), enabled: !!projectId });
}

export function usePmItem(id: string | undefined) {
  return useQuery({ queryKey: ["pm-item", id ?? ""], queryFn: () => unwrap(commands.getPmItem(id ?? "")), enabled: !!id });
}

export function usePmSubItems(id: string) {
  return useQuery({ queryKey: ["pm-sub-items", id], queryFn: () => unwrap(commands.listPmSubItems(id)), enabled: !!id });
}

export function useCreatePmItem() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (input: ItemInput) => unwrap(commands.createPmItem(input)), onSuccess: refresh });
}

export function useUpdatePmItem() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, patch }: { id: string; patch: ItemPatch }) => unwrap(commands.updatePmItem(id, patch)),
    // The item as answered; the lists and what hangs off items read again — other items too (a
    // parent's progress), not this one, just written. Autosaves of a description come here.
    onSuccess: (item) => {
      queryClient.setQueryData(["pm-item", item.id], item);
      for (const key of ["pm-items", "pm-sub-items", "pm-activity", "pm-versions", "pm-cycles", "pm-modules", "pm-intake"]) void queryClient.invalidateQueries({ queryKey: [key] });
      void queryClient.invalidateQueries({ queryKey: ["pm-item"], predicate: (q) => q.queryKey[2] !== item.id });
    },
  });
}

export function useArchivePmItem() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: ({ id, archived }: { id: string; archived: boolean }) => unwrap(commands.archivePmItem(id, archived)), onSuccess: refresh });
}

export function useDeletePmItem() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.deletePmItem(id)), onSuccess: refresh });
}

export function useCopyPmItem() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: ({ id, projectId }: { id: string; projectId: string | null }) => unwrap(commands.copyPmItem(id, projectId)), onSuccess: refresh });
}

export function useSubscribePmItem() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: ({ id, on }: { id: string; on: boolean }) => unwrap(commands.subscribePmItem(id, on)), onSuccess: refresh });
}

export function usePmActivity(id: string) {
  return useQuery({ queryKey: ["pm-activity", id], queryFn: () => unwrap(commands.listPmActivity(id)), enabled: !!id });
}

export function usePmVersions(id: string, enabled: boolean) {
  return useQuery({ queryKey: ["pm-versions", id], queryFn: () => unwrap(commands.listPmVersions(id)), enabled: !!id && enabled });
}

export function useRestorePmVersion() {
  const refresh = useRefresh();
  return useMutation({ mutationFn: (versionId: string) => unwrap(commands.restorePmVersion(versionId)), onSuccess: refresh });
}

export function usePmComments(itemId: string) {
  return useQuery({ queryKey: ["pm-comments", itemId], queryFn: () => unwrap(commands.listPmComments(itemId)), enabled: !!itemId });
}

export function useCommentMutations(itemId: string) {
  const queryClient = useQueryClient();
  const refresh = useRefresh();
  const done = (comments: PmComment[]) => {
    queryClient.setQueryData(["pm-comments", itemId], comments);
    refresh();
  };
  return {
    add: useMutation({ mutationFn: ({ body, parentId }: { body: string; parentId: string | null }) => unwrap(commands.addPmComment(itemId, body, parentId)), onSuccess: done }),
    edit: useMutation({ mutationFn: ({ id, body }: { id: string; body: string }) => unwrap(commands.editPmComment(id, body)), onSuccess: done }),
    remove: useMutation({ mutationFn: (id: string) => unwrap(commands.deletePmComment(id)), onSuccess: done }),
  };
}

export function usePmItemReactions(itemId: string) {
  return useQuery({ queryKey: ["pm-reactions", itemId], queryFn: () => unwrap(commands.listPmItemReactions(itemId)), enabled: !!itemId });
}

export function useToggleReaction(itemId: string) {
  const refresh = useRefresh();
  return useMutation({ mutationFn: ({ commentId, emoji }: { commentId: string | null; emoji: string }) => unwrap(commands.togglePmReaction(itemId, commentId, emoji)), onSuccess: refresh });
}

export function usePmDrafts() {
  return useQuery({ queryKey: ["pm-drafts"], queryFn: () => unwrap(commands.listPmDrafts()) });
}

export function useDraftMutations() {
  const refresh = useRefresh();
  return {
    save: useMutation({ mutationFn: ({ id, input }: { id: string | null; input: ItemInput }) => unwrap(commands.savePmDraft(id, input)), onSuccess: refresh }),
    copy: useMutation({ mutationFn: (id: string) => unwrap(commands.copyPmDraft(id)), onSuccess: refresh }),
    remove: useMutation({ mutationFn: (id: string) => unwrap(commands.deletePmDraft(id)), onSuccess: refresh }),
    publish: useMutation({ mutationFn: ({ id, input }: { id: string; input: ItemInput }) => unwrap(commands.publishPmDraft(id, input)), onSuccess: refresh }),
  };
}

/** Where an item's pictures go (the editor's files hook). */
export function itemFiles(itemId: string) {
  return {
    add: async (path: string): Promise<Attached | null> => unwrap(commands.addPmItemFile(itemId, path)),
    addBytes: async (name: string, bytes: Uint8Array): Promise<Attached | null> => unwrap(commands.addPmItemFileBytes(itemId, name, Array.from(bytes))),
  };
}

export async function openItemWindow(projectId: string, itemId: string): Promise<void> {
  await unwrap(commands.openPmItemWindow(projectId, itemId));
}

// ── 0.11.2 (D-075): relations, links, attachments, votes, bulk changes ──

export function usePmRelations(itemId: string) {
  return useQuery({ queryKey: ["pm-relations", itemId], queryFn: () => unwrap(commands.listPmRelations(itemId)), enabled: !!itemId });
}

/** Work items to relate to, from every project or `project`'s (by key or title words). */
export function useSearchPmItems(query: string, except: string, enabled: boolean, project: string | null = null) {
  return useQuery({ queryKey: ["pm-search", query, except, project], queryFn: () => unwrap(commands.searchPmItems(query, except, project)), enabled: enabled, placeholderData: keepPreviousData });
}

export function useRelationMutations(itemId: string) {
  const refresh = useRefresh();
  return {
    add: useMutation({ mutationFn: ({ kind, otherId }: { kind: PmRelationKind; otherId: string }) => unwrap(commands.addPmRelation(itemId, kind, otherId)), onSuccess: refresh }),
    remove: useMutation({ mutationFn: (id: string) => unwrap(commands.removePmRelation(id)), onSuccess: refresh }),
  };
}

export function usePmLinks(itemId: string) {
  return useQuery({ queryKey: ["pm-links", itemId], queryFn: () => unwrap(commands.listPmLinks(itemId)), enabled: !!itemId });
}

export function useLinkMutations(itemId: string) {
  const refresh = useRefresh();
  return {
    add: useMutation({ mutationFn: ({ url, title }: { url: string; title: string }) => unwrap(commands.addPmLink(itemId, url, title)), onSuccess: refresh }),
    edit: useMutation({ mutationFn: ({ id, url, title }: { id: string; url: string; title: string }) => unwrap(commands.editPmLink(id, url, title)), onSuccess: refresh }),
    remove: useMutation({ mutationFn: (id: string) => unwrap(commands.removePmLink(id)), onSuccess: refresh }),
  };
}

/** A link opens in the owner's browser or Mail — never inside New Dawn. */
export function openLink(url: string): Promise<void> {
  return openUrl(url);
}

export function usePmAttachments(itemId: string) {
  return useQuery({ queryKey: ["pm-attachments", itemId], queryFn: () => unwrap(commands.listPmAttachments(itemId)), enabled: !!itemId });
}

export function useAttachmentMutations(itemId: string) {
  const refresh = useRefresh();
  return {
    add: useMutation({ mutationFn: (paths: string[]) => unwrap(commands.addPmAttachments(itemId, paths)), onSuccess: refresh }),
    remove: useMutation({ mutationFn: (id: string) => unwrap(commands.removePmAttachment(id)), onSuccess: refresh }),
  };
}

export function openAttachmentFile(a: PmAttachment, reveal = false): Promise<void> {
  return reveal ? revealItemInDir(a.path) : openPath(a.path);
}

export function useVotePmItem() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, vote }: { id: string; vote: number }) => unwrap(commands.votePmItem(id, vote)),
    onSuccess: (item) => queryClient.setQueryData(["pm-item", item.id], item),
  });
}

/** Bulk changes (List): the same edits, an action, or copies — every item checked first. */
export function useBulkPmItems() {
  const refresh = useRefresh();
  return {
    update: useMutation({ mutationFn: ({ ids, patch }: { ids: string[]; patch: ItemPatch }) => unwrap(commands.bulkUpdatePmItems(ids, patch)), onSuccess: refresh }),
    act: useMutation({ mutationFn: ({ ids, action }: { ids: string[]; action: PmBulkAction }) => unwrap(commands.bulkPmItems(ids, action)), onSuccess: refresh }),
    copy: useMutation({ mutationFn: ({ ids, projectId }: { ids: string[]; projectId: string }) => unwrap(commands.copyPmItems(ids, projectId)), onSuccess: refresh }),
  };
}

// ── 0.11.3 (D-076): a project's layout and display, remembered ──

export function usePmDisplay(projectId: string) {
  return useQuery({ queryKey: ["pm-display", projectId], queryFn: () => unwrap(commands.getPmDisplay(projectId)), enabled: !!projectId });
}

export function useSetPmDisplay(projectId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (display: PmDisplay) => unwrap(commands.setPmDisplay(projectId, display)),
    // At once on screen; a refusal reads the kept one back.
    onMutate: (display) => queryClient.setQueryData(["pm-display", projectId], display),
    onError: () => void queryClient.invalidateQueries({ queryKey: ["pm-display", projectId] }),
  });
}
