import { useNavigate } from "@tanstack/react-router";
import {
  quitNewDawn,
  revealSafetyCopy,
  useRunUpgrade,
  useUpgradeStatus,
  useUpgradeSteps,
  type UpgradeReport,
  type UpgradeStatus,
} from "../../kernel/bridge/upgrade";
import welcome from "../onboarding/WelcomePage.module.css";
import styles from "./UpgradePage.module.css";

/** The steps the engine reports, in order (`UpgradeProgress`). */
const STEPS = [
  { id: "safety", label: "A safety copy of your data" },
  { id: "library", label: "Your workspace copied into the library" },
  { id: "entities", label: "Its entity and brand" },
  { id: "people", label: "Who is in which meeting" },
  { id: "checks", label: "Every table checked" },
] as const;

/** 0.13.0's upgrade (plan v6, D-100): the owner starts it, watches it, reads what it did. */
export default function UpgradePage() {
  const status = useUpgradeStatus();
  const run = useRunUpgrade();
  const steps = useUpgradeSteps();
  const navigate = useNavigate();
  const open = () => void navigate({ to: "/", replace: true });
  const base = status.data?.workspaces.find((w) => w.base);

  return (
    <div className={welcome.window}>
      <header className={welcome.strip} data-tauri-drag-region="deep">
        <ol className={welcome.steps}>
          <li className={welcome.current}>One library</li>
        </ol>
      </header>
      <main className={`content-root ${welcome.content}`}>
        <div className={welcome.page}>
          <section className={welcome.intro}>
            <p className="eyebrow">New Dawn 0.13</p>
            <h1 className="pageTitle">New Dawn now keeps everything in one library</h1>
            <p className={welcome.lead}>
              No more workspaces: what you were working on becomes an <strong>entity</strong> that keeps its{" "}
              <strong>brand</strong> — the look of its minutes. Search, Today and Tasks see everything at once. Nothing is deleted — your old data stays
              exactly where it is, and a safety copy is made first.
            </p>
          </section>

          {run.data ? (
            <Done report={run.data} />
          ) : run.isPending || steps.length > 0 ? (
            <Progress steps={steps} failed={run.isError} />
          ) : (
            <Before status={status.data} />
          )}

          {run.error && (
            <div className={styles.failure} role="alert">
              <p className="formError">{run.error.message}</p>
              <p className="fieldHint">Your data is unchanged. You can try again, or quit and keep using the version you had.</p>
            </div>
          )}
          {status.error && (
            <p className="formError" role="alert">
              {status.error.message}
            </p>
          )}

          <footer className={welcome.footer}>
            {!run.data && (
              <button type="button" className="btn btnGhost" disabled={run.isPending} onClick={() => void quitNewDawn()}>
                Quit
              </button>
            )}
            <span className={welcome.spacer} />
            {run.data ? (
              <button type="button" className="btn btnPrimary" autoFocus onClick={open}>
                Open New Dawn
              </button>
            ) : (
              <button
                type="button"
                className="btn btnPrimary"
                autoFocus
                disabled={run.isPending || !base}
                onClick={() => run.mutate()}
              >
                {run.isPending ? "Upgrading…" : run.isError ? "Try again" : "Upgrade now"}
              </button>
            )}
          </footer>
        </div>
      </main>
    </div>
  );
}

function Before({ status }: { status?: UpgradeStatus }) {
  return (
    <section>
      <p className="groupTitle">What happens</p>
      <div className="group">
        {(status?.workspaces ?? []).map((w) => (
          <div key={w.slug} className="groupRow">
            <div className="rowText">
              <p className="rowLabel">{w.name}</p>
              <p className="rowHint">
                {w.meetings} meetings · {w.people} people
                {w.archived ? " · archived" : ""}
              </p>
            </div>
            <div className="rowControl">
              <span className={w.base ? "chip chipPrimary" : "chip"}>
                {w.base ? `Becomes the library · entity “${w.name}”` : "Stays as it is (not imported)"}
              </span>
            </div>
          </div>
        ))}
        {!status && (
          <div className={`groupRow ${styles.ghost}`}>
            <p className="rowHint ghostText">Looking at your workspaces…</p>
          </div>
        )}
      </div>
    </section>
  );
}

function Progress({ steps, failed }: { steps: string[]; failed: boolean }) {
  const reached = (id: string) => steps.includes(id);
  const last = steps[steps.length - 1];
  return (
    <section>
      <p className="groupTitle">Upgrading</p>
      <div className="group">
        {STEPS.map((s, i) => {
          const done = steps.includes("done") || STEPS.slice(i + 1).some((later) => reached(later.id));
          const working = !done && last === s.id;
          return (
            <div key={s.id} className="groupRow">
              <div className="rowText">
                <p className={reached(s.id) ? "rowLabel" : `rowLabel ${styles.waiting}`}>{s.label}</p>
              </div>
              <div className="rowControl">
                <span className="rowHint">{done ? "Done" : working ? (failed ? "Stopped" : "Working…") : ""}</span>
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}

function Done({ report }: { report: UpgradeReport }) {
  const rows = (table: string) => report.tables.find((t) => t.table === table)?.rows ?? 0;
  const counts = [
    [rows("meeting"), "meetings"],
    [rows("person"), "people"],
    [rows("task"), "tasks"],
    [rows("company"), "companies"],
    [rows("transcript_segment"), "transcript lines"],
  ] as const;
  return (
    <section className={styles.done}>
      <p className="groupTitle">Done in {(report.seconds ?? 0) < 1 ? "under a second" : `${Math.round(report.seconds ?? 0)} s`}</p>
      <div className="group">
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">In the library</p>
            <p className="rowHint">
              {counts
                .filter(([n]) => n > 0)
                .map(([n, what]) => `${n.toLocaleString()} ${what}`)
                .join(" · ")}{" "}
              — every one of {report.tables.length} tables checked against your workspace.
            </p>
          </div>
        </div>
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Your entity and brand</p>
            <p className="rowHint">
              {report.workspace}’s meetings and projects carry the entity “{report.entity}”, styled by the brand “{report.brand}”.{" "}
              {report.meeting_people} people found in meetings; their Entities column shows it.
            </p>
          </div>
        </div>
        {report.not_imported.length > 0 && (
          <div className="groupRow">
            <div className="rowText">
              <p className="rowLabel">Left as they were</p>
              <p className="rowHint">{report.not_imported.join(", ")} — not imported; their folders are untouched.</p>
            </div>
          </div>
        )}
        {report.missing_files.length > 0 && (
          <div className="groupRow">
            <div className="rowText">
              <p className="rowLabel">Files that aren’t on disk</p>
              <p className="rowHint">
                {report.missing_files.length} files your meetings point at weren’t there before the upgrade either (the
                upgrade moves nothing).
              </p>
              <details className={styles.files}>
                <summary className="rowHint">Show them</summary>
                <ul>
                  {report.missing_files.map((f) => (
                    <li key={f}>{f}</li>
                  ))}
                </ul>
              </details>
            </div>
          </div>
        )}
        {report.warnings.map((w) => (
          <div key={w} className="groupRow">
            <div className="rowText">
              <p className="rowLabel">Worth a look</p>
              <p className="rowHint">{w}</p>
            </div>
          </div>
        ))}
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Safety copy</p>
            <p className="rowHint">{report.safety_copy}</p>
          </div>
          <div className="rowControl">
            <button type="button" className="btn btnSecondary btnCompact" onClick={() => void revealSafetyCopy(report.safety_copy)}>
              Show in Finder
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
