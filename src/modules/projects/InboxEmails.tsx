import { useState } from "react";
import { openSettings } from "../../kernel/bridge/settings";
import { useEmails, useMailbox, useReadEmailFile, useReadMail, useRefreshMailbox, type EmailItem } from "../../kernel/bridge/inbox";
import { formatDateTime } from "../../kernel/format/format";
import { SparkleIcon } from "../../kernel/shell/icons";
import EmailCard from "./EmailCard";
import styles from "./Emails.module.css";

/** Projects → Inbox → Emails (D-056, D-110): what reached New Dawn's mailbox, filed into its project
 *  or waiting here, and the emails you gave New Dawn to read (the one selected in Mail, an .eml).
 *  Read with AI on any of them; Add to project files its conversation. */
export default function InboxEmails() {
  const emails = useEmails();
  const mailbox = useMailbox();
  const refresh = useRefreshMailbox();
  const readMail = useReadMail();
  const readFile = useReadEmailFile();
  const [loose, setLoose] = useState(false);
  const reading = readMail.isPending || readFile.isPending;
  const read = readMail.data ?? readFile.data ?? null;
  const error = readMail.error ?? readFile.error ?? emails.error ?? refresh.error;
  const all = emails.data ?? [];
  const shown = loose ? all.filter((e) => !e.project_id) : all;
  const m = mailbox.data;
  return (
    <>
      <div className={styles.bar}>
        <button type="button" className="btn btnSecondary btnAi" disabled={reading} aria-busy={readMail.isPending || undefined} onClick={() => (readFile.reset(), readMail.mutate())}>
          <SparkleIcon />
          {readMail.isPending ? "Reading…" : "Read the email selected in Mail"}
        </button>
        <button type="button" className="btn btnSecondary btnAi" disabled={reading} aria-busy={readFile.isPending || undefined} onClick={() => (readMail.reset(), readFile.mutate())}>
          <SparkleIcon />
          {readFile.isPending ? "Reading…" : "Open an .eml file…"}
        </button>
        <span className={styles.spacer} />
        {m?.address ? (
          <>
            <span className={m.problem ? styles.note : "fieldHint"}>{m.problem ?? (m.checked_at ? `${m.address} · read ${formatDateTime(m.checked_at)}` : m.address)}</span>
            <button type="button" className="btn btnGhost btnCompact" disabled={refresh.isPending} onClick={() => refresh.mutate()}>
              {refresh.isPending ? "Reading…" : "Refresh"}
            </button>
          </>
        ) : (
          <button type="button" className="btn btnGhost btnCompact" onClick={() => void openSettings("accounts")}>
            Set up New Dawn's mailbox…
          </button>
        )}
      </div>
      <div role="status">{read && <p className={`fieldHint aiMark ${styles.result}`}><SparkleIcon /> {outcome(read)}</p>}</div>
      {error && (
        <p className="formError" role="alert">
          {error.message}
        </p>
      )}

      <section className="section">
        <div className={styles.bar}>
          <div className="segmented" role="group" aria-label="Show">
            <button type="button" aria-pressed={!loose} onClick={() => setLoose(false)}>
              All
            </button>
            <button type="button" aria-pressed={loose} onClick={() => setLoose(true)}>
              Not in a project
            </button>
          </div>
        </div>
        {shown.length ? (
          <ul className={styles.list} role="list">
            {shown.map((e) => (
              <EmailCard key={e.id} email={e} filing />
            ))}
          </ul>
        ) : (
          <div className={styles.list}>
            <p className="ghostText">
              {emails.isPending ? "Loading…" : loose ? "Every email is in a project" : "Not yet captured — forward an email to New Dawn's mailbox, or read one above"}
            </p>
            {[0, 1, 2].map((i) => (
              <div key={i} className={`${styles.slot} ghostCard`} />
            ))}
          </div>
        )}
      </section>
    </>
  );
}

function outcome(e: EmailItem): string {
  const parts = [
    e.tasks ? `${e.tasks} task${e.tasks === 1 ? "" : "s"}` : "",
    e.updates ? `${e.updates} project update${e.updates === 1 ? "" : "s"}` : "",
    e.commitments ? `${e.commitments} commitment${e.commitments === 1 ? "" : "s"}` : "",
  ].filter(Boolean);
  return parts.length ? `“${e.subject || "No subject"}”: ${parts.join(", ")}` : `“${e.subject || "No subject"}”: nothing for you to do`;
}
