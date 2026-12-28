import { Link } from "@tanstack/react-router";
import { useEntities } from "../../kernel/bridge/entities";
import { EntityChip } from "../../kernel/shell/EntityChip";
import type { ReactNode } from "react";
import { useToday, type Today } from "../../kernel/bridge/cockpit";
import StatusChip from "../meetings/StatusChip";
import { currentFormats, formatNumber, formatTime } from "../../kernel/format/format";
import { formatDay } from "../projects/format";
import { dueLabel, isPast } from "../tasks/due";
import styles from "./Today.module.css";
import PageHeader from "../../kernel/shell/PageHeader";
import UpcomingMeetings from "../meetings/UpcomingMeetings";
import { FinishSetup } from "../onboarding/Readiness";
import { useMinutesToSend } from "../../kernel/bridge/meetings";
import MinutesSentTick from "../meetings/MinutesSentTick";
import { formatWhen } from "../meetings/format";

type Meeting = Today["meetings"][number];

/** Today (D-057): what needs you — the next meetings from your calendars (D-104), tasks due, your work items due and the cycles ending (D-085),
 *  projects whose milestone is near, proposals waiting for you (Intake's requests and the Inbox
 *  too), commitments to follow up and this week's meetings. It only reads; each row opens its
 *  page. */
export default function TodayPage() {
  const today = useToday();
  const entities = useEntities();
  const entityOf = (id: string | null) => entities.data?.find((t) => t.id === id);
  const d = today.data;
  const tasks = d?.tasks ?? [];
  const projects = d?.projects ?? [];
  // The Projects module's (D-085): your work items due within a week, the cycles ending.
  const work = d?.work.due ?? [];
  const cycles = d?.work.cycles ?? [];
  // The ones to come first (soonest first), then those past their date (latest first), as the
  // engine sends them (D-072).
  const opportunities = d?.opportunities ?? [];
  const commitments = d?.commitments ?? [];
  const meetings = d?.meetings ?? [];
  const waiting = d && d.waiting.updates + d.waiting.commitments + d.waiting.email_tasks + d.waiting.emails + d.waiting.crm + d.work.requests + d.work.unread > 0 ? [d] : [];
  const toSend = useMinutesToSend();
  const unsent = toSend.data ?? [];
  const week = { monday: "Monday to Sunday", sunday: "Sunday to Saturday", saturday: "Saturday to Friday" }[currentFormats().weekStart];
  const more = d ? d.open_commitments - d.commitments.length : 0;
  // A section's line when it has nothing: only once the page was read.
  const empty = (none: string) => (today.isSuccess ? none : today.isError ? "Couldn't be read" : "Loading…");

  return (
    <div className="page">
      <PageHeader eyebrow={longDay(today.data?.day)} title="Today" />
      <p className={`fieldHint ${styles.lead}`}>
        What needs you: what's due, what's near and what waits for your decision.
      </p>
      {today.error && (
        <p className="formError" role="alert">
          {today.error?.message}
        </p>
      )}

      <FinishSetup />

      <UpcomingMeetings soon />

      <Section title="Due today" subtitle="Open tasks due today or earlier" empty={empty("Nothing due today")} count={tasks.length}>
        {tasks.map((t) => (
          <Link key={t.id} to="/tasks" className={styles.row}>
            <Row title={t.owner ? `${t.owner}: ${t.title}` : t.title} meta={t.meeting ? t.meeting.title : t.reason}>
              <span className={t.due_on && isPast(t.due_on) ? `${styles.side} ${styles.late}` : styles.side}>{t.due_on ? dueLabel(t.due_on) : ""}</span>
            </Row>
          </Link>
        ))}
      </Section>

      <Section title="Minutes to send" subtitle="Summarised in the last 30 days — tick each once its minutes have gone out" empty={toSend.isSuccess ? "All minutes sent" : toSend.isError ? "Couldn't be read" : "Loading…"} count={unsent.length}>
        {unsent.map((m) => (
          <div key={m.id} className={styles.row}>
            <MinutesSentTick meetingId={m.id} sentAt={m.minutes_sent_at} compact />
            <Link to="/meetings/$meetingId" params={{ meetingId: m.id }} search={{ tab: "minutes" }} className={styles.rowLink}>
              <Row title={m.title} meta={[formatWhen(m.held_on), entityOf(m.entity_id)?.name].filter(Boolean).join(" · ")}>
                <span className={styles.side}>Open the minutes</span>
              </Row>
            </Link>
          </div>
        ))}
      </Section>

      <Section title="Waiting for you" subtitle="Proposals to apply or dismiss, Intake's requests, the Inbox's unread" empty={empty("Nothing waiting for you")} count={waiting.length}>
        {waiting.map((d) => (
          <div key="waiting" className={styles.waiting}>
            {d.waiting.updates > 0 && (
              <Link to="/projects" className={styles.link}>
                {plural(d.waiting.updates, "project update")}
              </Link>
            )}
            {d.waiting.commitments > 0 && (
              <Link to="/crm" search={{ tab: "commitments" }} className={styles.link}>
                {plural(d.waiting.commitments, "commitment")}
              </Link>
            )}
            {d.waiting.emails > 0 && (
              <Link to="/projects/inbox" search={{}} className={styles.link}>
                {plural(d.waiting.emails, "new email")}
              </Link>
            )}
            {d.waiting.email_tasks > 0 && (
              <Link to="/projects/inbox" search={{}} className={styles.link}>
                {plural(d.waiting.email_tasks, "task from an email", "tasks from emails")}
              </Link>
            )}
            {d.work.requests > 0 && (
              <Link to="/projects" className={styles.link}>
                {plural(d.work.requests, "request")} in Intake
              </Link>
            )}
            {d.work.unread > 0 && (
              <Link to="/projects/inbox" search={{ tab: "notices" }} className={styles.link}>
                {d.work.unread} unread in Inbox
              </Link>
            )}
            {d.waiting.crm > 0 && (
              <Link to="/crm" search={{ tab: "waiting" }} className={styles.link}>
                {plural(d.waiting.crm, "CRM proposal")}
              </Link>
            )}
          </div>
        ))}
      </Section>

      <Section title="Your work items" subtitle="Open work items assigned to you, due within a week or overdue" empty={empty("No work item of yours due this week")} count={work.length}>
        {work.map((w) => (
          <Link key={w.id} to="/projects/$projectId/items/$itemId" params={{ projectId: w.project_id, itemId: w.id }} className={styles.row}>
            <Row title={`${w.key} ${w.name}`} meta={`${w.project_name} · ${w.state_name}`}>
              <span className={isPast(w.target_date) ? `${styles.side} ${styles.late}` : styles.side}>{milestoneWhen(w.target_date)}</span>
            </Row>
          </Link>
        ))}
      </Section>

      <Section title="Cycles ending" subtitle="Cycles running that end within a week" empty={empty("No cycle ends this week")} count={cycles.length}>
        {cycles.map((c) => (
          <Link key={c.id} to="/projects/$projectId" params={{ projectId: c.project_id }} search={{ tab: "cycles", cycle: c.id }} className={styles.row}>
            <Row title={c.name} meta={`${c.project_name} · ${c.done} of ${Math.max(c.items - c.cancelled, 0)} done`}>
              <span className={styles.side}>{`Ends ${dueLabel(c.end_date).replace(/^(Today|Tomorrow)$/, (w) => w.toLowerCase())}`}</span>
            </Row>
          </Link>
        ))}
      </Section>

      <Section title="Projects to watch" subtitle="Active projects whose next milestone is due within a week" empty={empty("No milestone due this week")} count={projects.length}>
        {projects.map((p) => (
          <Link key={p.id} to="/projects/$projectId" params={{ projectId: p.id }} className={styles.row}>
            <Row title={p.name} meta={`${p.next_milestone || "Next milestone"}${p.waiting > 0 ? ` · ${plural(p.waiting, "update")} waiting` : ""}`}>
              <span className={p.milestone_due && isPast(p.milestone_due) ? `${styles.side} ${styles.late}` : styles.side}>{p.milestone_due ? milestoneWhen(p.milestone_due) : ""}</span>
            </Row>
          </Link>
        ))}
      </Section>

      <Section title="Opportunities to close" subtitle="Not won yet, closing in the next 30 days — or past their date in the last 90" empty={empty("No opportunity closing in the next 30 days")} count={opportunities.length}>
        {opportunities.map((o) => (
          <Link key={o.id} to="/crm/$object/$recordId" params={{ object: "opportunities", recordId: o.id }} className={styles.row}>
            <Row title={o.name} meta={[o.company, o.stage_label, o.amount != null ? `${formatNumber(o.amount)} ${o.currency}`.trim() : ""].filter(Boolean).join(" · ")}>
              <span className={isPast(o.close_date) ? `${styles.side} ${styles.late}` : styles.side}>{isPast(o.close_date) ? `Overdue since ${formatDay(o.close_date)}` : `Closes ${dueLabel(o.close_date).replace(/^(Today|Tomorrow)$/, (w) => w.toLowerCase())}`}</span>
            </Row>
          </Link>
        ))}
      </Section>

      <Section title="Commitments to follow up" subtitle="What others promised you, and you confirmed" empty={empty("No open commitments")} count={commitments.length}>
        {commitments.map((c) => {
          const row = (
            <Row title={`${c.person_name} · ${c.what}`} meta={c.email_item_id ? `From the email “${c.email_subject || "No subject"}”` : c.meeting_title ? `From ${c.meeting_title}` : ""}>
              <span className={styles.side}>{c.due_text ? `By ${c.due_text}` : ""}</span>
            </Row>
          );
          return c.person_id ? (
            <Link key={c.id} to="/crm/$object/$recordId" params={{ object: "people", recordId: c.person_id }} className={styles.row}>
              {row}
            </Link>
          ) : (
            <Link key={c.id} to="/crm" search={{ tab: "commitments" }} className={styles.row}>
              {row}
            </Link>
          );
        })}
        {more > 0 && (
          <p className={`fieldHint ${styles.more}`}>
            {plural(more, "more open commitment")} in <Link to="/crm" search={{ tab: "commitments" }}>CRM</Link>
          </p>
        )}
      </Section>

      <Section title="This week's meetings" subtitle={week} empty={empty("No meetings this week")} count={meetings.length}>
        {meetings.map((m) => (
          <Link key={m.id} to="/meetings/$meetingId" params={{ meetingId: m.id }} search={{ tab: "summary" }} className={styles.row}>
            <Row title={m.title} meta={meetingWhen(m)}>
              <span className={styles.side}>
                {(() => {
                  const entity = entityOf(m.entity_id);
                  return entity && <EntityChip entity={entity} />;
                })()}
                {m.status !== "summarised" && <StatusChip status={m.status} />}
              </span>
            </Row>
          </Link>
        ))}
      </Section>
    </div>
  );
}

/** A section: its rows in one card, or a line and ghost rows when there are none. */
function Section({ title, subtitle, empty, count, children }: { title: string; subtitle: string; empty: string; count: number; children: ReactNode }) {
  return (
    <section className="section">
      <h2 className="sectionTitle">{title}</h2>
      <p className="sectionSubtitle">{subtitle}</p>
      {count > 0 ? (
        <div className={styles.list}>{children}</div>
      ) : (
        <div className={styles.empty}>
          <p className="ghostText">{empty}</p>
          {[0, 1].map((i) => (
            <div key={i} className={`${styles.slot} ghostCard`} />
          ))}
        </div>
      )}
    </section>
  );
}

/** A row's body: its title, a meta line and, on the right, a date or a chip. The caller's <Link>
 *  opens its page. */
function Row({ title, meta, children }: { title: string; meta: string; children: ReactNode }) {
  return (
    <>
      <span className={styles.main}>
        <span className={styles.title}>{title}</span>
        {meta && <span className={styles.metaLine}>{meta}</span>}
      </span>
      {children}
    </>
  );
}

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** "Saturday 31 October" for the Mac's day (YYYY-MM-DD). */
function longDay(day: string | undefined): string {
  if (!day) return "Today";
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d).toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long" });
}

/** A milestone's day: "Today", "Tomorrow", "Fri", "3 Nov" — or, past, "Overdue since 28 Oct". */
function milestoneWhen(day: string): string {
  return isPast(day) ? `Overdue since ${formatDay(day)}` : dueLabel(day);
}

/** "Thu 29 Oct · 09:38" in the Mac's time. */
function meetingWhen(m: Meeting): string {
  const at = new Date(m.held_on);
  return `${at.toLocaleDateString("en-GB", { timeZone: currentFormats().timeZone || undefined, weekday: "short", day: "numeric", month: "short" })} · ${formatTime(at)}`;
}

