import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useBackupNow, useBackupStatus, useChooseBackupFolder } from "../../kernel/bridge/onboarding";
import { formatDateTime } from "../../kernel/format/format";

/** Settings → Storage & backup, first: a daily copy of the settings, the library and its brands
 *  into a folder you choose; Back up now says what it saved and where. */
export default function BackupPanel() {
  const status = useBackupStatus();
  const choose = useChooseBackupFolder();
  const now = useBackupNow();
  const b = status.data;
  const error = choose.error ?? now.error ?? (b?.last_error ? { message: b.last_error } : null);

  return (
    <>
      <p className="groupTitle">Backup</p>
      <div className="group">
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Backup folder</p>
            <p className="rowHint">{b?.folder ?? "Off until you choose a folder."}</p>
          </div>
          <div className="rowControl">
            <button type="button" className="btn btnSecondary btnCompact" disabled={choose.isPending} onClick={() => choose.mutate(false)}>
              {b?.folder ? "Change…" : "Choose…"}
            </button>
            {b?.folder && (
              <button type="button" className="btn btnGhost btnCompact" disabled={choose.isPending} onClick={() => choose.mutate(true)}>
                Turn off
              </button>
            )}
          </div>
        </div>
        <div className="groupRow">
          <div className="rowText">
            <p className="rowLabel">Last backup</p>
            <p className="rowHint">
              {b?.last_at
                ? `${formatDateTime(b.last_at)}${b.last_bytes != null ? ` · ${(b.last_bytes / 1e6).toFixed(1)} MB` : ""} — settings, library and brands`
                : "Not yet captured"}
            </p>
            {now.isSuccess && !now.error && (
              <p className="rowHint" role="status">
                Backed up just now.
              </p>
            )}
          </div>
          <div className="rowControl">
            {b?.last_path && (
              <button type="button" className="btn btnGhost btnCompact" onClick={() => void revealItemInDir(b.last_path!).catch(() => undefined)}>
                Show in Finder
              </button>
            )}
            <button type="button" className="btn btnSecondary btnCompact" disabled={!b?.folder || now.isPending} onClick={() => now.mutate()}>
              {now.isPending ? "Backing up…" : "Back up now"}
            </button>
          </div>
        </div>
      </div>
      <p className="fieldHint" style={{ marginTop: "var(--space-3)" }}>
        Once a day while New Dawn runs; keeps the newest 7. Holds your settings, the library (every meeting, transcript,
        summary, person, task and project) and your brands — not the recordings or exported files, which stay where they
        are.
      </p>
      {error && (
        <p className="formError" role="alert">
          {error.message}
        </p>
      )}
    </>
  );
}
