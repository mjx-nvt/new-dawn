import { useState } from "react";
import {
  useAddCalendar,
  useCalendarAccounts,
  useRemoveCalendar,
  useReplaceCalendarLink,
  useSetCalendarEntities,
  type CalendarAccount,
  type CalendarProvider,
} from "../../kernel/bridge/calendar";
import { useEntities, type Entity } from "../../kernel/bridge/entities";
import { formatDateTime } from "../../kernel/format/format";
import DangerButton from "../../kernel/shell/DangerButton";
import styles from "./Settings.module.css";

const PROVIDER: Record<CalendarProvider, string> = { google: "Google", outlook: "Outlook" };
const STEPS: Record<CalendarProvider, string> = {
  google: "Google Calendar on the web → Settings → your calendar → Integrate calendar → copy the Secret address in iCal format.",
  outlook: "Outlook on the web → Settings → Calendar → Shared calendars → Publish a calendar: your calendar, Can view all details → Publish → copy the ICS link.",
};

/** Settings → Accounts → Calendars (D-104): each account's private calendar link — read when New
 *  Dawn's window loads, when the Mac wakes and on Refresh — and the entities its meetings may use. */
export default function CalendarsGroup() {
  const accounts = useCalendarAccounts();
  const entities = useEntities();
  const list = accounts.data ?? [];
  return (
    <>
      <p className="groupTitle">Calendars</p>
      <div className="group">
        {list.map((a) => (
          <AccountRow key={a.id} account={a} entities={entities.data ?? []} />
        ))}
        {accounts.isSuccess && list.length === 0 && (
          <div className="groupRow">
            <span className="ghostText">No calendar connected</span>
          </div>
        )}
        <AddCalendar />
      </div>
    </>
  );
}

function AccountRow({ account, entities }: { account: CalendarAccount; entities: Entity[] }) {
  const setEntities = useSetCalendarEntities();
  const replace = useReplaceCalendarLink();
  const remove = useRemoveCalendar();
  const [replacing, setReplacing] = useState(false);
  const [link, setLink] = useState("");
  const toggle = (id: string) => {
    const next = account.entity_ids.includes(id) ? account.entity_ids.filter((e) => e !== id) : [...account.entity_ids, id];
    setEntities.mutate({ id: account.id, entityIds: next });
  };
  const error = setEntities.error ?? replace.error ?? remove.error;
  return (
    <>
      <div className="groupRow">
        <div className="rowText">
          <p className="rowLabel">
            {account.email} <span className="chip">{PROVIDER[account.provider as CalendarProvider] ?? account.provider}</span>
          </p>
          {account.problem ? (
            <p className={`rowHint ${styles.problem}`}>{account.problem}</p>
          ) : (
            <p className="rowHint">
              {account.checked_at ? `Read ${formatDateTime(account.checked_at)}` : "Not read yet"} · {account.upcoming} upcoming with a link
            </p>
          )}
          <div className={styles.entityChoice} role="group" aria-label={`Entities for ${account.email}`}>
            {entities.map((e) => {
              const on = account.entity_ids.includes(e.id);
              return (
                <button key={e.id} type="button" className={`chip ${on ? "chipPrimary" : styles.chipOff}`} aria-pressed={on} disabled={setEntities.isPending} onClick={() => toggle(e.id)}>
                  {e.name}
                </button>
              );
            })}
            <span className="fieldHint">{account.entity_ids.length ? "Its meetings use these entities." : "None picked: its meetings may use any entity."}</span>
          </div>
          {error && <p className={`rowHint ${styles.problem}`}>{error.message}</p>}
        </div>
        <div className="rowControl">
          <button type="button" className="btn btnGhost btnCompact" onClick={() => setReplacing((r) => !r)}>
            Replace link…
          </button>
          <DangerButton confirm="Disconnect" label={`Remove ${account.email}`} disabled={remove.isPending} onConfirm={() => remove.mutate(account.id)}>
            Remove
          </DangerButton>
        </div>
      </div>
      {replacing && (
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">New link for {account.email}</p>
            <p className="rowHint">{STEPS[account.provider as CalendarProvider]}</p>
          </div>
          <div className="rowControl">
            <input className={`input ${styles.rowInput}`} type="password" aria-label="New calendar link" placeholder="The new link" value={link} onChange={(e) => setLink(e.target.value)} />
            <button
              type="button"
              className="btn btnSecondary btnCompact"
              disabled={!link.trim() || replace.isPending}
              onClick={() =>
                replace.mutate(
                  { id: account.id, link },
                  {
                    onSuccess: () => {
                      setLink("");
                      setReplacing(false);
                    },
                  },
                )
              }
            >
              {replace.isPending ? "Reading…" : "Save"}
            </button>
          </div>
        </div>
      )}
    </>
  );
}

function AddCalendar() {
  const add = useAddCalendar();
  const [provider, setProvider] = useState<CalendarProvider>("google");
  const [email, setEmail] = useState("");
  const [link, setLink] = useState("");
  const submit = () =>
    add.mutate(
      { provider, email, link },
      {
        onSuccess: () => {
          setEmail("");
          setLink("");
        },
      },
    );
  return (
    <>
      <div className="groupRow">
        <div className="rowText">
          <p className="rowLabel">Add a calendar</p>
          <p className="rowHint">
            Its private link, read-only: New Dawn lists its meetings with a Meet, Teams or Zoom link. No sign-in; the link stays on this Mac, out of backups. {STEPS[provider]}
          </p>
        </div>
        <div className="rowControl">
          <div className="segmented" role="group" aria-label="Provider">
            {(["google", "outlook"] as const).map((p) => (
              <button key={p} type="button" aria-pressed={provider === p} onClick={() => setProvider(p)}>
                {PROVIDER[p]}
              </button>
            ))}
          </div>
        </div>
      </div>
      <div className="groupRow">
        <div className={styles.addCalendar}>
          <input className="input" type="email" aria-label="The account's email" placeholder="you@example.com" value={email} onChange={(e) => setEmail(e.target.value)} />
          <input
            className="input"
            type="password"
            aria-label={`${PROVIDER[provider]} calendar link`}
            placeholder={provider === "google" ? "Secret address in iCal format" : "ICS link"}
            value={link}
            onChange={(e) => setLink(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && email.trim() && link.trim() && submit()}
          />
          <button type="button" className="btn btnSecondary btnCompact" disabled={!email.trim() || !link.trim() || add.isPending} onClick={submit}>
            {add.isPending ? "Reading…" : "Add"}
          </button>
        </div>
      </div>
      {(add.error || add.isSuccess) && (
        <div className="groupRow">
          {add.error ? (
            <p className={`rowHint ${styles.problem}`} role="alert">
              {add.error.message}
            </p>
          ) : (
            <p className="rowHint">Added {add.data?.email}: {add.data?.upcoming} upcoming meetings with a link.</p>
          )}
        </div>
      )}
    </>
  );
}
