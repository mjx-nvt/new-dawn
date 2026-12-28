import { Link } from "@tanstack/react-router";
import { useState } from "react";
import { useUpcomingMeetings } from "../../kernel/bridge/calendar";
import { useMeetings, useSetMeetingProject } from "../../kernel/bridge/meetings";
import type { LinkedMeeting } from "../../bindings";
import { formatDateTime } from "../../kernel/format/format";
import MinutesSentTick from "../meetings/MinutesSentTick";
import StatusChip from "../meetings/StatusChip";
import { formatWhen } from "../meetings/format";
import styles from "./Projects.module.css";

/** A project's meetings (D-110): the next one of its calendar series, then each of its meetings —
 *  status, Minutes sent — newest first; + Add a meeting (one in another project moves here); ×
 *  leaves it in no project. A meeting is in one project. */
export default function ProjectMeetings({ projectId, meetings }: { projectId: string; meetings: LinkedMeeting[] | undefined }) {
  const upcoming = useUpcomingMeetings();
  const set = useSetMeetingProject();
  const next = (upcoming.data ?? []).find((u) => u.project_id === projectId && !u.meeting_id);
  return (
    <section className="section">
      <h2 className="sectionTitle">Meetings</h2>
      <p className="sectionSubtitle">Its series of meetings — a meeting is in one project; the next one of a calendar series joins by itself</p>
      {next && (
        <p className={`fieldHint ${styles.next}`}>
          Next: {formatDateTime(next.starts_at)} · {next.title}
        </p>
      )}
      {meetings?.length ? (
        <ul className={styles.items}>
          {meetings.map((m) => (
            <li key={m.id} className={styles.item}>
              <span className={styles.meetingMain}>
                <Link to="/meetings/$meetingId" params={{ meetingId: m.id }} search={{ tab: "summary" }} className={styles.link}>
                  {m.title}
                </Link>
                <span className="fieldHint">{formatWhen(m.held_on)}</span>
              </span>
              <span className={styles.meetingSide}>
                <StatusChip status={m.status} />
                {m.status === "summarised" && <MinutesSentTick meetingId={m.id} sentAt={m.minutes_sent_at ?? null} compact />}
                <button type="button" className="btn btnGhost btnCompact" aria-label={`Take “${m.title}” out of this project`} title="Not in this project" disabled={set.isPending} onClick={() => set.mutate({ meetingId: m.id, projectId: null })}>
                  ×
                </button>
              </span>
            </li>
          ))}
        </ul>
      ) : (
        <div className={styles.list}>
          <p className="ghostText">Not yet captured — add a meeting below, or pick this project on a meeting</p>
          {[0, 1].map((i) => (
            <div key={i} className={`${styles.ghostRow} ghostCard`} />
          ))}
        </div>
      )}
      <AddMeeting projectId={projectId} />
      {set.error && (
        <p className="formError" role="alert">
          {set.error.message}
        </p>
      )}
    </section>
  );
}

/** + Add a meeting: the meetings not in this project, newest first, searched by title. */
function AddMeeting({ projectId }: { projectId: string }) {
  const meetings = useMeetings();
  const set = useSetMeetingProject();
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const found = q ? (meetings.data ?? []).filter((m) => m.project_id !== projectId && m.title.toLowerCase().includes(q)).slice(0, 8) : [];
  return (
    <div className={styles.addMeeting}>
      <input className="input" type="search" aria-label="Add a meeting" placeholder="+ Add a meeting — search by title" value={query} onChange={(e) => setQuery(e.target.value)} />
      {found.length > 0 && (
        <ul className={styles.items}>
          {found.map((m) => (
            <li key={m.id} className={styles.item}>
              <span className={styles.meetingMain}>
                <span>{m.title}</span>
                <span className="fieldHint">
                  {formatWhen(m.held_on)}
                  {m.project_id ? " · moves here from its project" : ""}
                </span>
              </span>
              <button type="button" className="btn btnSecondary btnCompact" disabled={set.isPending} onClick={() => set.mutate({ meetingId: m.id, projectId }, { onSuccess: () => setQuery("") })}>
                Add
              </button>
            </li>
          ))}
        </ul>
      )}
      {q && !found.length && meetings.isSuccess && <p className="fieldHint">No other meeting by that title</p>}
    </div>
  );
}
