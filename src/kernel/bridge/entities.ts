import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type Entity, type EntityInput, type EntityPatch } from "../../bindings";
import { unwrap } from "./unwrap";

export type { Entity, EntityInput, EntityPatch };

const KEY = ["entities"] as const;

/** The entities (D-097), active ones; `archived` adds the archived ones after them. */
export function useEntities(archived = false) {
  return useQuery({ queryKey: [...KEY, archived], queryFn: () => unwrap(commands.listEntities(archived)) });
}

function useInvalidate() {
  const queryClient = useQueryClient();
  return () => Promise.all(["entities", "brands", "minutes-doc", "meetings", "meeting", "today", "tasks", "pm-projects", "records", "record"].map((key) => queryClient.invalidateQueries({ queryKey: [key] })));
}

export function useCreateEntity() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: (input: EntityInput) => unwrap(commands.createEntity(input)), onSuccess: invalidate });
}

export function useUpdateEntity() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: ({ id, patch }: { id: string; patch: EntityPatch }) => unwrap(commands.updateEntity(id, patch)), onSuccess: invalidate });
}

export function useMergeEntities() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: ({ from, into }: { from: string; into: string }) => unwrap(commands.mergeEntities(from, into)), onSuccess: invalidate });
}

export function useSetMeetingEntity() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: ({ meetingId, entityId }: { meetingId: string; entityId: string | null }) => unwrap(commands.setMeetingEntity(meetingId, entityId)),
    onSuccess: invalidate,
  });
}

/** A project's entity (its work items carry it in views). */
export function useSetProjectEntity() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ projectId, entityId }: { projectId: string; entityId: string | null }) => unwrap(commands.setProjectEntity(projectId, entityId)),
    onSuccess: () => Promise.all(["entities", "pm-projects", "pm-project", "projects"].map((key) => queryClient.invalidateQueries({ queryKey: [key] }))),
  });
}

/** The entity palette's token names, in order. */
export const ENTITY_COLORS = ["entity-1", "entity-2", "entity-3", "entity-4", "entity-5", "entity-6", "entity-7", "entity-8"] as const;
