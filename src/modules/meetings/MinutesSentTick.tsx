import { useSetMinutesSent } from "../../kernel/bridge/meetings";
import { formatDay } from "../../kernel/format/format";
import styles from "./MeetingMarks.module.css";

/** Minutes sent (D-110): the owner's tick, the same on the meeting, in the list, on Today and on its
 *  project. `compact` shows the box alone (a list row), with the words for screen readers. */
export default function MinutesSentTick({ meetingId, sentAt, compact = false }: { meetingId: string; sentAt: string | null; compact?: boolean }) {
  const set = useSetMinutesSent();
  const sent = sentAt != null;
  const words = sent ? `Minutes sent · ${formatDay(new Date(sentAt), { short: true })}` : "Minutes sent";
  return (
    <label className={`${styles.tick} ${sent ? styles.sent : ""}`} title={sent ? words : "Tick when the minutes have gone out"} onClick={(e) => e.stopPropagation()}>
      <input
        type="checkbox"
        checked={sent}
        disabled={set.isPending}
        aria-label={compact ? words : undefined}
        onChange={(e) => set.mutate({ meetingId, sent: e.target.checked })}
      />
      {!compact && <span>{words}</span>}
    </label>
  );
}
