import { Link } from "@tanstack/react-router";
import { useState } from "react";
import { useAddEmailTask, useDismissEmailTask, useEmailText, useFileEmail, useForgetEmail, useReadEmailWithAi, type EmailItem, type EmailTask } from "../../kernel/bridge/inbox";
import { useProjects } from "../../kernel/bridge/projects";
import DangerButton from "../../kernel/shell/DangerButton";
import { SparkleIcon } from "../../kernel/shell/icons";
import { formatWhen } from "../meetings/format";
import styles from "./Emails.module.css";

const SOURCE = { mail: "from Mail", eml: "from a file", mailbox: "from New Dawn's mailbox" } as const;

/** One email (D-056, D-110): its subject opens its text (and marks it read); who, when, where from;
 *  why it waits in the Inbox when it was meant for a project; what the Email reading agent made of
 *  it — or Read with AI; its proposed tasks; Forget. `filing` adds the project select (the Inbox). */
export default function EmailCard({ email: e, filing = false }: { email: EmailItem; filing?: boolean }) {
  const [open, setOpen] = useState(false);
  const forget = useForgetEmail();
  const readAi = useReadEmailWithAi();
  const error = forget.error ?? readAi.error;
  return (
    <li className={`card ${styles.row}`}>
      <div className={styles.main}>
        <button type="button" className={styles.open} aria-expanded={open} onClick={() => setOpen((o) => !o)}>
          {!e.read_at && <span className={styles.unread} title="Unread" />}
          {!e.read_at && <span className="srOnly">Unread: </span>}
          <span className={styles.subject}>{e.subject || "No subject"}</span>
        </button>
        <p className="fieldHint">
          {[e.sender, e.received_text || null, e.forwarded_by ? `forwarded by ${e.forwarded_by}` : null, SOURCE[e.source], `kept ${formatWhen(e.created_at)}`].filter(Boolean).join(" · ")}
        </p>
        {e.note && <p className={styles.note}>{e.note}</p>}
        {open && <EmailText id={e.id} />}
        {e.agent_at && <Results email={e} />}
        {e.proposed.length > 0 && (
          <ul className={styles.proposals} role="list">
            {e.proposed.map((t) => (
              <Proposal key={t.id} task={t} />
            ))}
          </ul>
        )}
        {error && (
          <p className="formError" role="alert">
            {error.message}
          </p>
        )}
      </div>
      <div className={styles.rowActions}>
        {!e.agent_at && (
          <button type="button" className="btn btnSecondary btnCompact btnAi" disabled={readAi.isPending} aria-busy={readAi.isPending || undefined} onClick={() => readAi.mutate(e.id)}>
            <SparkleIcon />
            {readAi.isPending ? "Reading…" : "Read with AI"}
          </button>
        )}
        {filing && <FileSelect email={e} />}
        <DangerButton confirm="Forget this email?" label={`Forget “${e.subject || "No subject"}”`} disabled={forget.isPending} onConfirm={() => forget.mutate(e.id)}>
          Forget
        </DangerButton>
      </div>
    </li>
  );
}

function EmailText({ id }: { id: string }) {
  const text = useEmailText(id);
  return <div className={styles.text}>{text.data ?? (text.isError ? text.error.message : "Reading…")}</div>;
}

/** What the agent proposed from it, with links to where each kind waits. */
function Results({ email: e }: { email: EmailItem }) {
  return (
    <p className={`fieldHint aiMark ${styles.links}`}>
      <SparkleIcon />
      {e.tasks + e.updates + e.commitments === 0 ? (
        "Nothing for you to do"
      ) : (
        <>
          {e.tasks > 0 && (
            <span>
              {e.tasks} task{e.tasks === 1 ? "" : "s"}
            </span>
          )}
          {e.updates > 0 && (
            <Link to="/projects" search={{}} className={styles.link}>
              {e.updates} project update{e.updates === 1 ? "" : "s"}
            </Link>
          )}
          {e.commitments > 0 && (
            <Link to="/crm" search={{ tab: "commitments" }} className={styles.link}>
              {e.commitments} commitment{e.commitments === 1 ? "" : "s"}
            </Link>
          )}
        </>
      )}
    </p>
  );
}

/** Its conversation's project: filing one email files the conversation, and its later emails follow. */
function FileSelect({ email: e }: { email: EmailItem }) {
  const projects = useProjects();
  const file = useFileEmail();
  const listed = (projects.data ?? []).filter((p) => p.status !== "done" || p.id === e.project_id);
  return (
    <>
      <select className="input" aria-label={`Project for “${e.subject || "No subject"}”`} value={e.project_id ?? ""} disabled={file.isPending} onChange={(ev) => file.mutate({ id: e.id, projectId: ev.target.value || null })}>
        <option value="">Not in a project</option>
        {e.project_id && !listed.some((p) => p.id === e.project_id) && <option value={e.project_id}>{e.project_name ?? "An archived project"}</option>}
        {listed.map((p) => (
          <option key={p.id} value={p.id}>
            {p.name}
          </option>
        ))}
      </select>
      {file.error && (
        <p className="formError" role="alert">
          {file.error.message}
        </p>
      )}
    </>
  );
}

/** A task the email asks of you: Add to Tasks or Dismiss (experts propose, you decide, D-054). */
function Proposal({ task: t }: { task: EmailTask }) {
  const add = useAddEmailTask();
  const dismiss = useDismissEmailTask();
  const busy = add.isPending || dismiss.isPending;
  const error = add.error ?? dismiss.error;
  return (
    <li className={styles.proposal}>
      <div className={styles.proposalText}>
        <p className={styles.item}>
          {t.item}
          {t.due_text && <span className={styles.due}> · {t.due_text}</span>}
        </p>
        {t.evidence && <p className={styles.evidence}>“{t.evidence}”</p>}
        {error && (
          <p className="formError" role="alert">
            {error.message}
          </p>
        )}
      </div>
      {t.status === "added" ? (
        <Link to="/tasks" className={`fieldHint ${styles.link}`}>
          In Tasks
        </Link>
      ) : (
        <div className={styles.proposalActions}>
          <button type="button" className="btn btnSecondary btnCompact" disabled={busy} aria-label={`Add to Tasks: ${t.item}`} onClick={() => add.mutate(t.id)}>
            Add to Tasks
          </button>
          <button type="button" className="btn btnGhost btnCompact" disabled={busy} aria-label={`Dismiss: ${t.item}`} onClick={() => dismiss.mutate(t.id)}>
            Dismiss
          </button>
        </div>
      )}
    </li>
  );
}
