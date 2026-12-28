import type { Editor } from "@tiptap/react";
import { useEffect, useRef, useState } from "react";
import MenuButton from "../../kernel/shell/MenuButton";
import type { Meeting } from "../../kernel/bridge/meetings";
import { brandFontCssRaw, useBrandFontCss, type Labels } from "../../kernel/bridge/brands";
import { useEntities } from "../../kernel/bridge/entities";
import {
  openMinutesFile,
  useDeleteExport,
  useExportMinutesPdf,
  useMinutes,
  useMinutesExports,
  useMinutesVersions,
  useRegenerateMinutes,
  useRestoreMinutes,
  useSaveMinutes,
  useSetMinutesBrand,
  type MinutesExport,
  type MinutesFile,
} from "../../kernel/bridge/minutes";
import { useOpenInMail, useSummary } from "../../kernel/bridge/summary";
import DangerButton from "../../kernel/shell/DangerButton";
import MinutesCanvas from "../minutes/MinutesCanvas";
import type { Plan } from "../minutes/paginate";
import { printFontCss, printHtml } from "../minutes/print";
import { formatWhen } from "./format";
import styles from "./MinutesTab.module.css";

const LABELS: [Labels, string][] = [
  ["en_vi", "English · Tiếng Việt"],
  ["en", "English"],
  ["vi", "Tiếng Việt"],
];
const ZOOMS: [string, string][] = [
  ["fit", "Fit width"],
  ["0.75", "75 %"],
  ["1", "100 %"],
  ["1.25", "125 %"],
];
const ZOOM_KEY = "newdawn.minutesZoom";

function baseName(path: string | null | undefined): string {
  return path?.split("/").pop() ?? "";
}

/** "27/12/2026": the meeting's local day, for the footer. */
function dayOf(meeting: Meeting): string {
  return new Date(meeting.held_on).toLocaleDateString("en-GB");
}

/** Minutes (D-099): the document made from the summary, edited on A4 sheets in its brand. */
export default function MinutesTab({ meeting }: { meeting: Meeting }) {
  const summary = useSummary(meeting.id);
  const hasSummary = !!summary.data;
  const minutes = useMinutes(meeting.id, hasSummary);
  const entities = useEntities(true);
  const fonts = useBrandFontCss(minutes.data?.brand.id);
  const save = useSaveMinutes(meeting.id);
  const regenerate = useRegenerateMinutes(meeting.id);
  const setBrand = useSetMinutesBrand(meeting.id);
  const restore = useRestoreMinutes(meeting.id);
  const versions = useMinutesVersions(meeting.id, (minutes.data?.versions ?? 0) > 0);
  const [editor, setEditor] = useState<Editor | null>(null);
  const [zoomChoice, setZoomChoice] = useState(() => localStorage.getItem(ZOOM_KEY) ?? "fit");
  const [width, setWidth] = useState(900);
  const box = useRef<HTMLDivElement>(null);
  const plan = useRef<Plan>([]);
  const exportPdf = useExportMinutesPdf(meeting.id);
  const exports = useMinutesExports(meeting.id);
  const mail = useOpenInMail();
  const [mailNote, setMailNote] = useState<string | null>(null);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const watch = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
    watch.observe(el);
    return () => watch.disconnect();
  }, [minutes.data === undefined]);
  const zoom = zoomChoice === "fit" ? Math.max(0.5, Math.min(1.25, (width - 32) / ((210 * 96) / 25.4))) : Number(zoomChoice);
  const m = minutes.data;
  const busy = regenerate.isPending || setBrand.isPending || restore.isPending;
  const error = minutes.error ?? save.error ?? regenerate.error ?? setBrand.error ?? restore.error ?? exportPdf.error ?? mail.error;

  /** The PDF of what the canvas shows now (the open edit included), cut where it cuts. */
  const makePdf = async () => {
    if (!m || !editor) throw new Error("The minutes aren't open yet");
    await new Promise((done) => window.setTimeout(done, 150)); // the last layout pass after an edit
    const fontCss = printFontCss(await brandFontCssRaw(m.brand.id));
    const html = printHtml({ doc: JSON.stringify(editor.getJSON()), plan: plan.current, brand: m.brand, date: dayOf(meeting), fontCss });
    return exportPdf.mutateAsync({ html, fileName: null });
  };
  /** Mail with the PDF: a new one when the minutes changed since the newest. */
  const email = async () => {
    setMailNote(null);
    const newest = exports.data?.find((e) => e.pdf_path);
    if (!newest || !m || newest.created_at < m.updated_at || save.isPending) await makePdf();
    const attached = await mail.mutateAsync({ meetingId: meeting.id });
    if (!attached) setMailNote("Mail opened without the PDF — export it again and retry.");
  };

  if (!hasSummary) {
    return (
      <section className="section">
        <p className="ghostText">Write the summary first — the minutes are made from it.</p>
        <div className={`${styles.ghostSheet} ghostCard`} />
      </section>
    );
  }

  const tool = (label: string, text: string, active: boolean, run: (e: Editor) => void) => (
    <button
      type="button"
      className={styles.tool}
      aria-label={label}
      title={label}
      aria-pressed={active}
      disabled={!editor}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => editor && run(editor)}
    >
      {text}
    </button>
  );
  const inTable = !!editor?.isActive("table");

  return (
    <section className="section">
      <div className={styles.bar}>
        <label className={styles.pick}>
          <span className="fieldLabel">Styled as</span>
          <select
            className="input"
            value={m?.brand_id ?? ""}
            disabled={!m || busy}
            onChange={(e) => setBrand.mutate(e.target.value || null)}
          >
            <option value="">{m && !m.brand_id ? `The meeting's — ${m.brand.name || "plain"}` : "The meeting's"}</option>
            {entities.data
              ?.filter((e) => !e.archived || e.brand_id === m?.brand_id)
              .map((e) => (
                <option key={e.id} value={e.brand_id}>
                  {e.name}
                </option>
              ))}
          </select>
        </label>
        <label className={styles.pick}>
          <span className="fieldLabel">Labels</span>
          <select className="input" value={m?.labels ?? "en_vi"} disabled={!m || busy} onChange={(e) => regenerate.mutate(e.target.value as Labels)}>
            {LABELS.map(([value, text]) => (
              <option key={value} value={value}>
                {text}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.pick}>
          <span className="fieldLabel">Zoom</span>
          <select
            className="input"
            value={zoomChoice}
            onChange={(e) => {
              setZoomChoice(e.target.value);
              localStorage.setItem(ZOOM_KEY, e.target.value);
            }}
          >
            {ZOOMS.map(([value, text]) => (
              <option key={value} value={value}>
                {text}
              </option>
            ))}
          </select>
        </label>
        <span className={styles.status} aria-live="polite">
          {save.isPending ? "Saving…" : busy ? "Updating…" : m?.edited ? "Edited · saved" : m ? "Made from the summary" : ""}
        </span>
        <button type="button" className="btn btnSecondary btnCompact" disabled={!m || exportPdf.isPending || mail.isPending} onClick={() => void email().catch(() => {})}>
          {mail.isPending ? "Opening Mail…" : "Email…"}
        </button>
        <button type="button" className="btn btnPrimary btnCompact" disabled={!m || !editor || exportPdf.isPending} onClick={() => void makePdf().catch(() => {})}>
          {exportPdf.isPending ? "Making the PDF…" : "Export PDF"}
        </button>
        <MenuButton
          label="Versions"
          className="btn btnSecondary btnCompact"
          items={[
            { label: "Make again from the summary", onSelect: () => regenerate.mutate(null), disabled: !m || busy },
            ...(versions.data ?? []).map((v, i) => ({
              label: `Restore · ${formatWhen(v.created_at)} (${v.reason})`,
              onSelect: () => restore.mutate(v.id),
              disabled: busy,
              separator: i === 0,
            })),
          ]}
        >
          Versions{m && m.versions > 0 ? ` (${m.versions})` : ""}
        </MenuButton>
      </div>

      {m?.replaced && (
        <div className={styles.banner} role="status">
          <span>The summary was written again, so these minutes follow it.</span>
          <span className="fieldHint">Your edits are in Versions.</span>
          {versions.data?.[0] && (
            <button type="button" className="btn btnSecondary btnCompact" disabled={busy} onClick={() => restore.mutate(versions.data[0].id)}>
              Restore my edits
            </button>
          )}
        </div>
      )}
      {m?.stale && (
        <div className={styles.banner} role="status">
          <span>The summary changed since you edited these minutes.</span>
          <button type="button" className="btn btnSecondary btnCompact" disabled={busy} onClick={() => regenerate.mutate(null)}>
            Make them again
          </button>
          <span className="fieldHint">Your edits stay under Versions.</span>
        </div>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error.message}
        </p>
      )}
      {mailNote && <p className="fieldHint">{mailNote}</p>}

      <div className={styles.format} role="toolbar" aria-label="Formatting">
        {tool("Bold", "B", !!editor?.isActive("bold"), (e) => e.chain().focus().toggleBold().run())}
        {tool("Italic", "I", !!editor?.isActive("italic"), (e) => e.chain().focus().toggleItalic().run())}
        <span className={styles.gap} />
        {tool("Heading", "H2", !!editor?.isActive("heading", { level: 2 }), (e) => e.chain().focus().toggleHeading({ level: 2 }).run())}
        {tool("Subheading", "H3", !!editor?.isActive("heading", { level: 3 }), (e) => e.chain().focus().toggleHeading({ level: 3 }).run())}
        {tool("Bulleted list", "•", !!editor?.isActive("bulletList"), (e) => e.chain().focus().toggleBulletList().run())}
        {tool("Numbered list", "1.", !!editor?.isActive("orderedList"), (e) => e.chain().focus().toggleOrderedList().run())}
        <span className={styles.gap} />
        {tool("Add a row below", "+ Row", false, (e) => e.chain().focus().addRowAfter().run())}
        {tool("Delete this row", "− Row", false, (e) => e.chain().focus().deleteRow().run())}
        {tool("Insert a table", "⊞", inTable, (e) => e.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run())}
        {tool("Page break", "⤓ Page", false, (e) => e.chain().focus().insertContent({ type: "pageBreak" }).run())}
      </div>

      <div ref={box} className={styles.canvas}>
        {m ? (
          <MinutesCanvas
            doc={m.doc}
            brand={m.brand}
            date={dayOf(meeting)}
            fontCss={fonts.data ?? ""}
            zoom={zoom}
            // A summary being written replaces generated minutes when it lands: no typing meanwhile.
            readOnly={meeting.status === "summarising"}
            onChange={(json) => save.mutate(json)}
            onPlan={(p) => (plan.current = p)}
            onEditor={setEditor}
          />
        ) : (
          <div className={`${styles.ghostSheet} ghostCard`} />
        )}
      </div>

      <Files meetingId={meeting.id} />
    </section>
  );
}

/** The minutes' files, newest first: PDFs, and Word documents exported before 0.13.0. */
function Files({ meetingId }: { meetingId: string }) {
  const exports = useMinutesExports(meetingId);
  const remove = useDeleteExport(meetingId);
  const [openError, setOpenError] = useState<string | null>(null);
  const open = (item: MinutesExport, file: MinutesFile, reveal: boolean) => {
    setOpenError(null);
    openMinutesFile(item.id, file, reveal).catch((err: Error) => setOpenError(err.message));
  };
  const error = openError ?? remove.error?.message;
  return (
    <div className={styles.block}>
      <h2 className="sectionTitle">Files</h2>
      <p className="sectionSubtitle">Newest first · saved in the exports folder</p>
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      {exports.data?.length ? (
        exports.data.map((item) => {
          const file: MinutesFile = item.pdf_path ? "pdf" : "docx";
          return (
            <div key={item.id} className={`card ${styles.row}`}>
              <div className={styles.rowText}>
                <p className={styles.rowName}>{baseName(item.pdf_path ?? item.docx_path)}</p>
                <p className={styles.rowMeta}>
                  {formatWhen(item.created_at)}
                  {item.pdf_path && <span className="chip chipPrimary">PDF</span>}
                  {item.docx_path && <span className="chip">DOCX</span>}
                </p>
              </div>
              <div className={styles.rowActions}>
                <button type="button" className="btn btnSecondary btnCompact" onClick={() => open(item, file, false)}>
                  Open
                </button>
                <button type="button" className="btn btnGhost btnCompact" onClick={() => open(item, file, true)}>
                  Show in Finder
                </button>
                <DangerButton confirm="Move to Trash?" onConfirm={() => remove.mutate(item.id)} disabled={remove.isPending} title="Moves the file to the Trash">
                  Delete
                </DangerButton>
              </div>
            </div>
          );
        })
      ) : (
        <>
          <p className="ghostText">Not yet captured</p>
          <div className={`${styles.slot} ghostCard`} />
          <div className={`${styles.slot} ghostCard`} />
        </>
      )}
    </div>
  );
}
