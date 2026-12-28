import { useState } from "react";
import { useMailbox, useRefreshMailbox, useRemoveMailbox, useSetMailbox } from "../../kernel/bridge/inbox";
import { formatDateTime } from "../../kernel/format/format";
import DangerButton from "../../kernel/shell/DangerButton";
import styles from "./Settings.module.css";

/** Settings → Accounts → New Dawn's mailbox (D-110): a Gmail address made for New Dawn alone and its
 *  app password. You forward what a project needs to it — by hand, or with a rule — and New Dawn
 *  files it: `+identifier` addresses go straight to their project. Read-only; the password stays
 *  in a file on this Mac, out of backups. */
export default function MailboxGroup() {
  const mailbox = useMailbox();
  const refresh = useRefreshMailbox();
  const remove = useRemoveMailbox();
  const m = mailbox.data;
  const [local, domain] = (m?.address ?? "box@gmail.com").split("@");
  return (
    <>
      <p className="groupTitle">New Dawn's mailbox</p>
      <div className="group">
        {m?.address ? (
          <>
            <div className="groupRow">
              <div className="rowText">
                <p className="rowLabel">{m.address}</p>
                {m.problem ? (
                  <p className={`rowHint ${styles.problem}`}>{m.problem}</p>
                ) : (
                  <p className="rowHint">
                    {m.checked_at ? `Read ${formatDateTime(m.checked_at)}` : "Not read yet"} · {m.filed} email{m.filed === 1 ? "" : "s"} filed · every 15 minutes while New Dawn is open
                  </p>
                )}
                {(refresh.error ?? remove.error) && <p className={`rowHint ${styles.problem}`}>{(refresh.error ?? remove.error)?.message}</p>}
              </div>
              <div className="rowControl">
                <button type="button" className="btn btnGhost btnCompact" disabled={refresh.isPending} onClick={() => refresh.mutate()}>
                  {refresh.isPending ? "Reading…" : "Refresh"}
                </button>
                <DangerButton confirm="Remove" label={`Remove ${m.address}`} disabled={remove.isPending} onConfirm={() => remove.mutate()}>
                  Remove
                </DangerButton>
              </div>
            </div>
            <div className="groupRow">
              <div className="rowText">
                <p className="rowLabel">Forwarding</p>
                <p className="rowHint">
                  Forward an email to {m.address} and it waits in Projects → Inbox. Forward to {local}+<em>identifier</em>@{domain} (for example {local}+ctso@{domain}) and it goes straight
                  to that project; each project's Emails tab shows its address. A rule in your mail app can forward a whole conversation. A work Microsoft 365 account may refuse rules that
                  forward outside the company unless its admin allows them; forwarding by hand always works.
                </p>
              </div>
            </div>
          </>
        ) : (
          <SetUp />
        )}
      </div>
    </>
  );
}

function SetUp() {
  const set = useSetMailbox();
  const [address, setAddress] = useState("");
  const [password, setPassword] = useState("");
  const ready = address.trim() && password.trim();
  const submit = () => set.mutate({ address, password }, { onSuccess: () => setPassword("") });
  return (
    <>
      <div className="groupRow">
        <div className="rowText">
          <p className="rowLabel">Set up a mailbox for your projects</p>
          <p className="rowHint">
            Make a new Gmail address for New Dawn alone, turn on 2-Step Verification, then create an app password for it (Google Account → Security → App passwords). New Dawn only reads
            that mailbox — it never sends, deletes or marks anything there. If you forward from a Gmail account, Google first sends a confirmation email to this address: it shows in
            Projects → Inbox.
          </p>
        </div>
      </div>
      <div className="groupRow">
        <div className={styles.addCalendar}>
          <input className="input" type="email" aria-label="The mailbox's Gmail address" placeholder="yourname.newdawn@gmail.com" value={address} onChange={(e) => setAddress(e.target.value)} />
          <input
            className="input"
            type="password"
            aria-label="Its app password"
            placeholder="App password (16 letters)"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && ready && submit()}
          />
          <button type="button" className="btn btnSecondary btnCompact" disabled={!ready || set.isPending} onClick={submit}>
            {set.isPending ? "Signing in…" : "Connect"}
          </button>
        </div>
      </div>
      {set.error && (
        <div className="groupRow">
          <p className={`rowHint ${styles.problem}`} role="alert">
            {set.error.message}
          </p>
        </div>
      )}
    </>
  );
}
