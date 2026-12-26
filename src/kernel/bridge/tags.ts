import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type Tag, type TagInput, type TagPatch } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Tag, TagInput, TagPatch };

const KEY = ["tags"] as const;

/** The tags (D-097), active ones; `archived` adds the archived ones after them. */
export function useTags(archived = false) {
  return useQuery({ queryKey: [...KEY, archived], queryFn: () => unwrap(commands.listTags(archived)) });
}

function useInvalidate() {
  const queryClient = useQueryClient();
  return () => Promise.all(["tags", "meetings", "meeting", "today", "tasks", "pm-projects", "records", "record"].map((key) => queryClient.invalidateQueries({ queryKey: [key] })));
}

export function useCreateTag() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: (input: TagInput) => unwrap(commands.createTag(input)), onSuccess: invalidate });
}

export function useUpdateTag() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: ({ id, patch }: { id: string; patch: TagPatch }) => unwrap(commands.updateTag(id, patch)), onSuccess: invalidate });
}

export function useMergeTags() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: ({ from, into }: { from: string; into: string }) => unwrap(commands.mergeTags(from, into)), onSuccess: invalidate });
}

export function useSetMeetingTag() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: ({ meetingId, tagId }: { meetingId: string; tagId: string | null }) => unwrap(commands.setMeetingTag(meetingId, tagId)),
    onSuccess: invalidate,
  });
}

/** A project's tag (its work items carry it in views). */
export function useSetProjectTag() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ projectId, tagId }: { projectId: string; tagId: string | null }) => unwrap(commands.setProjectTag(projectId, tagId)),
    onSuccess: () => Promise.all(["tags", "pm-projects", "pm-project", "projects"].map((key) => queryClient.invalidateQueries({ queryKey: [key] }))),
  });
}

/** The tag palette's token names, in order. */
export const TAG_COLORS = ["tag-1", "tag-2", "tag-3", "tag-4", "tag-5", "tag-6", "tag-7", "tag-8"] as const;
