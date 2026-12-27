import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { commands, events, type CalendarAccount_Serialize, type UpcomingMeeting_Serialize } from "../../bindings";
import { unwrap } from "./unwrap";

/** A connected account (D-104): its provider, address, allowed entities and last read. */
export type CalendarAccount = CalendarAccount_Serialize;
/** A meeting with a link coming up, from a connected calendar. */
export type UpcomingMeeting = UpcomingMeeting_Serialize;
export type CalendarProvider = "google" | "outlook";

const ACCOUNTS_KEY = ["calendar-accounts"] as const;
const UPCOMING_KEY = ["upcoming-meetings"] as const;

export function useCalendarAccounts() {
  return useQuery({ queryKey: ACCOUNTS_KEY, queryFn: () => unwrap(commands.calendarAccounts()) });
}

export function useUpcomingMeetings() {
  return useQuery({ queryKey: UPCOMING_KEY, queryFn: () => unwrap(commands.upcomingMeetings()) });
}

function useInvalidate() {
  const queryClient = useQueryClient();
  return () => Promise.all([ACCOUNTS_KEY, UPCOMING_KEY].map((queryKey) => queryClient.invalidateQueries({ queryKey })));
}

/** Reads every calendar now (Refresh). */
export function useRefreshCalendars() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: () => unwrap(commands.refreshCalendars()), onSettled: invalidate });
}

/** Connects an account by its private link; the link is read first, so a bad one says why. */
export function useAddCalendar() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: (input: { provider: CalendarProvider; email: string; link: string }) => unwrap(commands.addCalendar(input.provider, input.email, input.link)),
    onSuccess: invalidate,
  });
}

export function useReplaceCalendarLink() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: (input: { id: string; link: string }) => unwrap(commands.replaceCalendarLink(input.id, input.link)), onSuccess: invalidate });
}

export function useSetCalendarEntities() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: (input: { id: string; entityIds: string[] }) => unwrap(commands.setCalendarEntities(input.id, input.entityIds)), onSuccess: invalidate });
}

export function useRemoveCalendar() {
  const invalidate = useInvalidate();
  return useMutation({ mutationFn: (id: string) => unwrap(commands.removeCalendar(id)), onSuccess: invalidate });
}

/** Reads the calendars as the window loads (and reloads), and keeps Upcoming and Settings current
 *  when they're read again — after the Mac wakes, Refresh, or a change in Settings. Mount once per
 *  window; `read` only in the main window. */
export function useCalendarSync(read: boolean) {
  const queryClient = useQueryClient();
  useEffect(() => {
    const refresh = () => Promise.all([ACCOUNTS_KEY, UPCOMING_KEY].map((queryKey) => queryClient.invalidateQueries({ queryKey })));
    if (read) void commands.refreshCalendars().then(refresh);
    const unlisten = events.calendarChanged.listen(() => void refresh());
    return () => void unlisten.then((stop) => stop());
  }, [queryClient, read]);
}
