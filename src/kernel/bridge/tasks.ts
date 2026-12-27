import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { commands, type TaskPatch_Deserialize, type TaskView_Serialize } from "../../bindings";
import { unwrap } from "./unwrap";

export type TaskView = TaskView_Serialize;
export type TaskPatch = TaskPatch_Deserialize;

const keys = {
  tasks: () => ["tasks"] as const,
  count: () => ["task-count"] as const,
};

// "Today" turns over at midnight while the app stays open: the list and the badge follow within a minute.
const EVERY_MINUTE = 60_000;
/** How long a ticked task stays in place, struck through, before it moves to Completed. */
const SETTLE_MS = 1500;

/** The Tasks page and the sidebar badge, after anything that changes the library's tasks (a
 *  summary's tasks pass, a tick in a summary, a change here). */
export function invalidateTasks(queryClient: QueryClient) {
  void queryClient.invalidateQueries({ queryKey: keys.tasks() });
  void queryClient.invalidateQueries({ queryKey: keys.count() });
}

export function useTasks() {
  return useQuery({
    queryKey: keys.tasks(),
    queryFn: () => unwrap(commands.listTasks()),
    refetchInterval: EVERY_MINUTE,
    // A new list each time, so the page redraws and "Today" / "Yesterday" follow the clock even
    // when no task changed section.
    structuralSharing: false,
  });
}

/** Open tasks due today or overdue: the sidebar badge. */
export function useOpenTaskCount() {
  return useQuery({
    queryKey: keys.count(),
    queryFn: () => unwrap(commands.openTaskCount()),
    refetchInterval: EVERY_MINUTE,
  });
}

/** A typed task (no date). */
export function useAddTask() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (title: string) => unwrap(commands.addTask(title)),
    onSettled: () => invalidateTasks(queryClient),
  });
}

/** Renames, dates (`due_on: null` removes the date), ticks or prioritises (`priority` 0–3) a
 *  task; a tick follows to its meeting's action item. A ticked task moves to Completed a moment
 *  later, so the row can show it done first (and be unticked in place). */
export function useUpdateTask() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, patch }: { id: string; patch: TaskPatch }) => unwrap(commands.updateTask(id, patch)),
    onSettled: (_task, _error, { patch }) => {
      void queryClient.invalidateQueries({ queryKey: keys.count() });
      const refresh = () => void queryClient.invalidateQueries({ queryKey: keys.tasks() });
      if (patch.done) setTimeout(refresh, SETTLE_MS);
      else refresh();
    },
  });
}

/** Deletes a task; "Add to Tasks" on its action item brings it back. */
export function useDeleteTask() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrap(commands.deleteTask(id)),
    onSettled: () => invalidateTasks(queryClient),
  });
}

/** "Add to Tasks" on action item `index` of a meeting's summary; the summary comes back linked. */
export function useAddActionItemToTasks(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (index: number) => unwrap(commands.addActionItemToTasks(meetingId, index)),
    onSuccess: (view) => queryClient.setQueryData(["summary", meetingId], view),
    onSettled: () => invalidateTasks(queryClient),
  });
}
