import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { commands, type AttendeeEdit, type Person, type PersonInput } from "../../bindings";
import { invalidateTasks } from "./tasks";
import { unwrap } from "./unwrap";

export type { AttendeeEdit, Person, PersonInput };

const key = () => ["people"] as const;

export function usePeople() {
  return useQuery({ queryKey: key(), queryFn: () => unwrap(commands.listPeople()) });
}

export function useSavePerson() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (person: PersonInput) => unwrap(commands.savePerson(person)),
    onSettled: () => queryClient.invalidateQueries({ queryKey: key() }),
  });
}

export function useDeletePerson() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrap(commands.deletePerson(id)),
    onSettled: () => queryClient.invalidateQueries({ queryKey: key() }),
  });
}

/** `other` becomes another spelling of `keep`. */
export function useMergePeople() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { keep: string; other: string }) => unwrap(commands.mergePeople(v.keep, v.other)),
    onSettled: () => queryClient.invalidateQueries({ queryKey: key() }),
  });
}

/** Saves a meeting's corrected attendees; `remember` teaches the people memory. */
export function useUpdateAttendees(meetingId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (v: { attendees: AttendeeEdit[]; remember: boolean }) =>
      unwrap(commands.updateAttendees(meetingId, v.attendees, v.remember)),
    onSuccess: (view) => {
      queryClient.setQueryData(["summary", meetingId], view);
      void queryClient.invalidateQueries({ queryKey: key() });
      invalidateTasks(queryClient); // a rename reaches the meeting's tasks
    },
  });
}
