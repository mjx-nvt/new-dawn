import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useRef, useState } from "react";
import { useAddProjectEmails, useFileEmail, useMailbox, useProjectEmails, useRefreshMailbox, type EmailItem } from "../../kernel/bridge/inbox";
import { useProjects } from "../../kernel/bridge/projects";
import { openSettings } from "../../kernel/bridge/settings";
import MenuButton from "../../kernel/shell/MenuButton";
import { formatWhen } from "../meetings/format";
import EmailCard from "./EmailCard";
import styles from "./Emails.module.css";

/** A project's Emails tab (D-110): its forwarding address (New Dawn's mailbox + its identifier),
 *  .eml files added or dropped, and its conversations — the emails sharing a subject — newest
 *  reply first, each opening its emails oldest first. A done or archived project takes no new
 *  email; what it holds stays, to read. */
export default function ProjectEmails({ projectId, identifier, closed }: { projectId: string; identifier: string; closed: boolean }) {
  const emails = useProjectEmails(projectId);
  const mailbox = useMailbox().data;
  const refresh = useRefreshMailbox();
  const add = useAddProjectEmails(projectId);
  const zone = useRef<HTMLDivElement>(null);
  const [over, setOver] = useState(false);
  const [copied, setCopied] = useState(false);
  const address = mailbox?.address ? mailbox.address.replace("@", `+${identifier.toLowerCase()}@`) : null;

  // .eml files dragged from the Finder onto the tab.
  const addFiles = add.mutate;
  useEffect(() => {
    if (closed) return;
    let unlisten: (() => void) | undefined;
    let gone = false;
    const inside = (x: number, y: number) => {
      const r = zone.current?.getBoundingClientRect();
      return !!r && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
    };
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const p = event.payload;
        if (p.type === "over") setOver(inside(p.position.x, p.position.y));
        else if (p.type === "drop") {
          setOver(false);
          const files = p.paths.filter((f) => f.toLowerCase().endsWith(".eml"));
          if (files.length && inside(p.position.x, p.position.y)) addFiles(files);
        } else setOver(false);
      })
      .then((fn) => {
        if (gone) fn();
        else unlisten = fn;
      });
    return () => {
      gone = true;
      unlisten?.();
    };
  }, [closed, addFiles]);

  const conversations = group(emails.data ?? []);
  const error = add.error ?? refresh.error ?? emails.error;
  return (
    <div ref={zone} className={over ? `section ${styles.drop}` : "section"}>
      <section className="section">
        <h2 className="sectionTitle">Emails</h2>
        <p className="sectionSubtitle">
          {closed ? "Not taking new emails while the project is done or archived — what it holds stays" : "The conversations you bring in — forward them to its address, or add .eml files"}
        </p>
        <div className={styles.bar}>
          {address ? (
            <>
              <span className={styles.address}>{address}</span>
              <button
                type="button"
                className="btn btnGhost btnCompact"
                onClick={() => void navigator.clipboard.writeText(address).then(() => (setCopied(true), setTimeout(() => setCopied(false), 1500)), () => undefined)}
              >
                {copied ? "Copied" : "Copy"}
              </button>
              <button type="button" className="btn btnGhost btnCompact" disabled={refresh.isPending} onClick={() => refresh.mutate()}>
                {refresh.isPending ? "Reading…" : "Refresh"}
              </button>
            </>
          ) : (
            <button type="button" className="btn btnGhost btnCompact" onClick={() => void openSettings("accounts")}>
              Set up New Dawn's mailbox to forward emails here…
            </button>
          )}
          <span className={styles.spacer} />
          {!closed && (
            <button type="button" className="btn btnSecondary" disabled={add.isPending} onClick={() => add.mutate(undefined)}>
              {add.isPending ? "Adding…" : "Add .eml files…"}
            </button>
          )}
        </div>
        <div role="status">{add.data != null && <p className="fieldHint">{add.data === 0 ? "Those emails were here already" : `${add.data} email${add.data === 1 ? "" : "s"} added`}</p>}</div>
        {error && (
          <p className="formError" role="alert">
            {error.message}
          </p>
        )}
        {conversations.length ? (
          <ul className={styles.list} role="list">
            {conversations.map((c) => (
              <Conversation key={c.key} emails={c.emails} projectId={projectId} />
            ))}
          </ul>
        ) : (
          <div className={styles.list}>
            <p className="ghostText">{emails.isPending ? "Loading…" : "Not yet captured — forward a conversation to the address above, or drop .eml files here"}</p>
            {[0, 1, 2].map((i) => (
              <div key={i} className={`${styles.slot} ghostCard`} />
            ))}
          </div>
        )}
      </section>
    </div>
  );
}

/** When it was sent (its Date header), else when New Dawn kept it. */
function sentAt(e: EmailItem): string {
  const d = new Date(e.received_text);
  return Number.isNaN(d.getTime()) ? e.created_at : d.toISOString();
}

/** The emails by conversation (an email without a subject alone), the newest reply first. */
function group(emails: EmailItem[]): { key: string; emails: EmailItem[] }[] {
  const by = new Map<string, EmailItem[]>();
  for (const e of emails) {
    const key = e.thread_key || e.id;
    by.set(key, [...(by.get(key) ?? []), e]);
  }
  const last = (list: EmailItem[]) => sentAt(list[list.length - 1]);
  return [...by.entries()].map(([key, list]) => ({ key, emails: list })).sort((a, b) => last(b.emails).localeCompare(last(a.emails)));
}

function Conversation({ emails, projectId }: { emails: EmailItem[]; projectId: string }) {
  const [open, setOpen] = useState(false);
  const projects = useProjects();
  const file = useFileEmail();
  const first = emails[0];
  const latest = emails[emails.length - 1];
  const unread = emails.filter((e) => !e.read_at).length;
  const people = [...new Set(emails.map((e) => e.sender.replace(/\s*<[^>]*>/, "").trim()).filter(Boolean))];
  const others = (projects.data ?? []).filter((p) => p.id !== projectId && p.status !== "done");
  return (
    <li className={`card ${styles.conversation}`}>
      <div className={styles.conversationHead}>
        <button type="button" className={styles.open} aria-expanded={open} onClick={() => setOpen((o) => !o)}>
          {unread > 0 && <span className={styles.unread} title={`${unread} new`} />}
          <span className={styles.subject}>{first.subject || "No subject"}</span>
        </button>
        <span className={styles.spacer} />
        {unread > 0 && <span className="chip chipPrimary">{unread} new</span>}
        <MenuButton
          label={`More for “${first.subject || "No subject"}”`}
          items={[
            ...others.map((p) => ({ label: `Move to ${p.name}`, onSelect: () => file.mutate({ id: first.id, projectId: p.id }) })),
            { label: "Remove from project", separator: others.length > 0, onSelect: () => file.mutate({ id: first.id, projectId: null }) },
          ]}
        >
          ⋯
        </MenuButton>
      </div>
      <p className="fieldHint">
        {[people.slice(0, 4).join(", ") + (people.length > 4 ? ` +${people.length - 4}` : ""), `${emails.length} email${emails.length === 1 ? "" : "s"}`, `last ${formatWhen(sentAt(latest))}`].join(" · ")}
      </p>
      {file.error && (
        <p className="formError" role="alert">
          {file.error.message}
        </p>
      )}
      {open && (
        <ul className={styles.emails} role="list">
          {emails.map((e) => (
            <EmailCard key={e.id} email={e} />
          ))}
        </ul>
      )}
    </li>
  );
}
