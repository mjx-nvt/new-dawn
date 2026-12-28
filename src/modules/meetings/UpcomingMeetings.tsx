import { useProjects } from "../../kernel/bridge/projects";
import { ALL_MODULES, useModules } from "../../kernel/bridge/modules";
import { Link } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { useCalendarAccounts, useRefreshCalendars, useUpcomingMeetings, type CalendarAccount, type UpcomingMeeting } from "../../kernel/bridge/calendar";
import { useEntities, type Entity } from "../../kernel/bridge/entities";
import { useMeetingTypes, type MeetingTypeSummary } from "../../kernel/bridge/meetings";
import { useRecorderStatus, useStartRecording, type RecorderStatus } from "../../kernel/bridge/recorder";
import { openSettings } from "../../kernel/bridge/settings";
import { currentFormats, dayKeyIn, formatDay, formatTime } from "../../kernel/format/format";
import { EntityChip } from "../../kernel/shell/EntityChip";
import styles from "./MeetingsPage.module.css";

const PLATFORM: Record<string, string> = { meet: "Meet", teams: "Teams", zoom: "Zoom", in_person: "In person" };
/** Today's "Next meetings": at most this many. */
const SOON_MAX = 6;
/** The notetaker gives up after 10 minutes alone in a lobby, so it's sent from then. */
const OPENS_BEFORE_MS = 10 * 60_000;

/** The time, each half-minute (a Send button opens 10 minutes before its meeting). */
function useClock(): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(t);
  }, []);
  return now;
}

/** Meetings → Upcoming meetings (D-104): the meetings coming up in the connected calendars — a
 *  repeating one's next 7 days — each sent to the notetaker in one click (Zoom and meetings in person:
 *  recorded on this Mac), from 10 minutes before it starts. The calendars are read when the window
 *  loads, when the Mac wakes and on Refresh. `soon`: Today's "Next meetings" — the rest of today and
 *  tomorrow morning, at most six. */
export default function UpcomingMeetings({ soon = false }: { soon?: boolean }) {
  const upcoming = useUpcomingMeetings();
  const accounts = useCalendarAccounts();
  const refresh = useRefreshCalendars();
  const entities = useEntities();
  const types = useMeetingTypes();
  const projects = useProjects();
  const modules = useModules().data ?? ALL_MODULES;
  const recorder = useRecorderStatus().data ?? null;
  const now = useClock();
  const until = soon ? tomorrowNoon(now) : Infinity;
  const list = (upcoming.data ?? []).filter((m) => new Date(m.starts_at).getTime() < until).slice(0, soon ? SOON_MAX : undefined);
  const connected = accounts.data ?? [];
  const troubled = connected.filter((a) => a.problem);

  return (
    <section className={soon ? "section" : styles.group} aria-labelledby="upcoming-title">
      <div className={styles.groupHead}>
        <h2 id="upcoming-title" className={soon ? "sectionTitle" : styles.groupTitle}>
          {soon ? "Next meetings" : "Upcoming meetings"}
        </h2>
        {connected.length > 0 && (
          <button type="button" className="btn btnGhost btnCompact" disabled={refresh.isPending} onClick={() => refresh.mutate()}>
            {refresh.isPending ? "Reading calendars…" : "Refresh"}
          </button>
        )}
      </div>
      {soon && <p className="sectionSubtitle">From your calendars: the rest of today and tomorrow morning</p>}
      {troubled.map((a) => (
        <p key={a.id} className={styles.error}>
          {a.email}: {a.problem}
        </p>
      ))}
      {refresh.error && <p className={styles.error}>{refresh.error.message}</p>}
      {list.length ? (
        <div className={styles.list}>
          {list.map((m) => (
            <UpcomingRow
              key={`${m.account_id}/${m.key}`}
              meeting={m}
              account={connected.find((a) => a.id === m.account_id)}
              entities={entities.data ?? []}
              types={types.data ?? []}
              project={modules.projects ? projects.data?.find((p) => p.id === m.project_id)?.name : undefined}
              recorder={recorder}
              now={now}
            />
          ))}
          {soon && (
            <Link to="/meetings" search={{}} className={styles.allUpcoming}>
              All upcoming meetings →
            </Link>
          )}
        </div>
      ) : (
        <>
          <p className="ghostText">
            {upcoming.isPending || accounts.isPending ? (
              "Loading…"
            ) : connected.length ? (
              soon ? "Nothing more today or tomorrow morning" : "No meetings coming up"
            ) : (
              <>
                Not yet connected —{" "}
                <button type="button" className={styles.clear} onClick={() => void openSettings("accounts")}>
                  connect a calendar in Settings → Accounts
                </button>
              </>
            )}
          </p>
          <div className={styles.list}>
            {[0, 1].map((i) => (
              <div key={i} className={`${styles.slot} ghostCard`} />
            ))}
          </div>
        </>
      )}
    </section>
  );
}

function UpcomingRow({
  meeting,
  account,
  entities,
  types,
  project,
  recorder,
  now,
}: {
  meeting: UpcomingMeeting;
  account: CalendarAccount | undefined;
  entities: Entity[];
  types: MeetingTypeSummary[];
  /** Its series' project (D-110): the meeting recorded from it joins it. */
  project?: string;
  recorder: RecorderStatus | null;
  now: number;
}) {
  // The account's entities (D-104); none chosen (or all since archived): any, the Default first.
  const chosen = entities.filter((e) => account?.entity_ids.includes(e.id));
  const allowed = chosen.length ? chosen : entities;
  const fallback = chosen.length ? chosen[0] : entities.find((e) => e.is_default);
  const [picked, setPicked] = useState<string | null>(null);
  const entity = allowed.find((e) => e.id === picked) ?? fallback ?? null;
  const start = useStartRecording();

  const startsAt = new Date(meeting.starts_at).getTime();
  const opensAt = startsAt - OPENS_BEFORE_MS;
  const busy = !!recorder && recorder.phase !== "idle";
  const recordingThis = busy && !!meeting.meeting_id && recorder?.meeting_id === meeting.meeting_id;
  // Zoom and meetings in person are recorded on this Mac; the notetaker joins Meet and Teams.
  const here = meeting.platform === "zoom" || meeting.platform === "in_person";

  const send = () => {
    const typeId = entity?.meeting_type_id ?? types.find((t) => t.is_default)?.id ?? null;
    start.mutate({
      title: meeting.title,
      language: types.find((t) => t.id === typeId)?.language ?? "en",
      meetingTypeId: typeId,
      presentation: false,
      presenter: null,
      live: false,
      notetaker: here ? null : meeting.link,
      entityId: entity?.id ?? null,
      calendarEvent: meeting.key,
    });
  };

  return (
    <div className={`card ${styles.row}`}>
      <div className={styles.main}>
        <p className={styles.title}>
          {meeting.title}
          {meeting.repeats && (
            <span className={styles.repeats} title="Repeats" aria-label="Repeats">
              {" "}↻
            </span>
          )}
        </p>
        <p className={styles.meta}>
          {when(meeting, now)}
          {account && ` · ${account.email}`}
        </p>
        {start.error && <p className={styles.error}>{start.error.message}</p>}
      </div>
      <span className="chip">{PLATFORM[meeting.platform] ?? meeting.platform}</span>
      {project && (
        <span className="chip" title="Its series' project: the meeting recorded from it joins it">
          {project}
        </span>
      )}
      {allowed.length > 1 ? (
        <select className="input" aria-label={`Entity for ${meeting.title}`} value={entity?.id ?? ""} onChange={(e) => setPicked(e.target.value)}>
          {allowed.map((e) => (
            <option key={e.id} value={e.id}>
              {e.name}
            </option>
          ))}
        </select>
      ) : entity ? (
        <EntityChip entity={entity} />
      ) : (
        <span className="chip ghostPill">No entity</span>
      )}
      {recordingThis && meeting.meeting_id ? (
        <Link to="/meetings/$meetingId" params={{ meetingId: meeting.meeting_id }} search={{ tab: "transcript" }} className="btn btnSecondary btnCompact">
          Recording · Open
        </Link>
      ) : meeting.meeting_id ? (
        <Link to="/meetings/$meetingId" params={{ meetingId: meeting.meeting_id }} search={{ tab: "summary" }} className="btn btnGhost btnCompact">
          Recorded · Open
        </Link>
      ) : (
        <span className={styles.action}>
          {now < opensAt && <span className="fieldHint">from {formatTime(new Date(opensAt))}</span>}
          <button
            type="button"
            className="btn btnSecondary btnCompact"
            disabled={now < opensAt || busy || start.isPending}
            title={busy ? "Something is recording: stop it first" : undefined}
            onClick={send}
          >
            {start.isPending ? "Starting…" : here ? "Record on this Mac" : "Send the notetaker"}
          </button>
        </span>
      )}
    </div>
  );
}

/** Tomorrow at 12:00, this Mac's time: where Today's "Next meetings" stops. */
function tomorrowNoon(now: number): number {
  const d = new Date(now);
  d.setDate(d.getDate() + 1);
  d.setHours(12, 0, 0, 0);
  return d.getTime();
}

/** "Today 10:00–10:45 · in 12 min", "Tomorrow 14:00–15:00", "Wed 6 Jan 09:00–09:30". */
function when(meeting: UpcomingMeeting, now: number): string {
  const start = new Date(meeting.starts_at);
  const day = dayKeyIn(start);
  const label =
    day === dayKeyIn(new Date(now))
      ? "Today"
      : day === dayKeyIn(new Date(now + 86_400_000))
        ? "Tomorrow"
        : `${start.toLocaleDateString("en-GB", { weekday: "short", timeZone: currentFormats().timeZone || undefined })} ${formatDay(start, { short: true })}`;
  const minutes = Math.round((start.getTime() - now) / 60_000);
  const soon = minutes <= 0 ? " · now" : minutes < 60 ? ` · in ${minutes} min` : "";
  return `${label} ${formatTime(start)}–${formatTime(meeting.ends_at)}${soon}`;
}
