import { EditorContent, Extension, useEditor, type Editor, type Range } from "@tiptap/react";
import { useEffect, useRef, useState } from "react";
import type { Brand } from "../../kernel/bridge/brands";
import { CANVAS_CSS, DOC_CSS, brandVars } from "./docStyle";
import { SlashMenu, type SlashItem } from "../../kernel/editor/pageBlocks";
import { Brackets, MINUTES_EXTENSIONS } from "./extensions";
import { GAP, PITCH, paginationPlugin, repaginate, type Plan } from "./paginate";
import { Rows, addRow, type RowKind } from "./rows";
import Sheet from "./Sheet";
import styles from "./MinutesCanvas.module.css";

const Pagination = Extension.create({ name: "ndPagination", addProseMirrorPlugins: () => [paginationPlugin()] });

const row = (label: string, kind: RowKind): SlashItem => ({
  label,
  run: (e, range) => {
    e.chain().deleteRange(range).run();
    e.view.dispatch(addRow(e.state, kind, true));
  },
});

/** The `/` menu at the start of a line. */
const SLASH: SlashItem[] = [
  ...([1, 2, 3] as const).map((level) => ({ label: `Heading ${level}`, run: (e: Editor, r: Range) => void e.chain().focus().deleteRange(r).setNode("heading", { level }).run() })),
  { label: "Bulleted list", run: (e, r) => void e.chain().focus().deleteRange(r).toggleBulletList().run() },
  { label: "Numbered list", run: (e, r) => void e.chain().focus().deleteRange(r).toggleOrderedList().run() },
  { label: "Table", run: (e, r) => void e.chain().focus().deleteRange(r).insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run() },
  { label: "Page break", run: (e, r) => void e.chain().focus().deleteRange(r).insertContent({ type: "pageBreak" }).run() },
  row("Decision", "decisions"),
  row("Action", "actions"),
  row("Issue", "issues"),
];

interface Props {
  /** The document (the editor's JSON), as stored. */
  doc: string;
  brand: Brand;
  /** The meeting's day, for the footer. */
  date: string;
  /** The brand's @font-face rules, as the window loads them. */
  fontCss: string;
  zoom: number;
  readOnly?: boolean;
  /** The edited document, about a second after typing stops (and when leaving). */
  onChange: (json: string) => void;
  /** The sheets as laid out now (what the PDF prints). */
  onPlan: (plan: Plan) => void;
  onEditor?: (editor: Editor | null) => void;
}

function parse(doc: string): unknown {
  try {
    return JSON.parse(doc);
  } catch {
    return { type: "doc", content: [] };
  }
}

/** The minutes on A4 sheets (D-099): one editor over the brand's sheets — header, footer, page
 *  numbers — laid out by `paginate`, at a zoom. The paper stays white in dark mode. */
export default function MinutesCanvas({ doc, brand, date, fontCss, zoom, readOnly, onChange, onPlan, onEditor }: Props) {
  const [pages, setPages] = useState(1);
  const saved = useRef<string | null>(null);
  // What this editor sent and hasn't heard back: a save's reply is our own text, never a reason to
  // reset it (two saves in flight can answer out of order).
  const sent = useRef(new Set<string>());
  const saveTimer = useRef<number | null>(null);
  const pageTimer = useRef<number | null>(null);
  const last = useRef({ key: "" });
  const zoomRef = useRef(zoom);
  zoomRef.current = zoom;
  const live = useRef<Editor | null>(null);
  const report = useRef(onPlan);
  report.current = onPlan;
  const change = useRef(onChange);
  change.current = onChange;

  const layout = () => {
    if (pageTimer.current) window.clearTimeout(pageTimer.current);
    pageTimer.current = window.setTimeout(() => {
      const e = live.current;
      if (!e || e.isDestroyed) return;
      const plan = repaginate(e.view, zoomRef.current, last.current);
      setPages(plan.length);
      report.current(plan);
    }, 100);
  };
  const flush = (e: Editor) => {
    if (saveTimer.current) window.clearTimeout(saveTimer.current);
    saveTimer.current = null;
    const json = JSON.stringify(e.getJSON());
    if (json === saved.current) return;
    saved.current = json;
    sent.current.add(json);
    change.current(json);
  };

  const editor = useEditor({
    editable: !readOnly,
    extensions: [...MINUTES_EXTENSIONS, Brackets, Rows, Pagination, SlashMenu.configure({ items: () => SLASH, startOfLine: true })],
    content: parse(doc) as object,
    editorProps: { attributes: { class: "ndBody", "aria-label": "Minutes" } },
    onCreate: ({ editor: e }) => {
      saved.current = JSON.stringify(e.getJSON());
    },
    onUpdate: ({ editor: e }) => {
      layout();
      if (saveTimer.current) window.clearTimeout(saveTimer.current);
      saveTimer.current = window.setTimeout(() => flush(e), 900);
    },
    onBlur: ({ editor: e }) => flush(e),
  });

  useEffect(() => onEditor?.(editor), [editor, onEditor]);
  // Whatever changes the text's height — the document arriving, fonts, zoom, typing — lays it out again.
  const flow = useRef<HTMLDivElement>(null);
  useEffect(() => {
    live.current = editor;
    const el = flow.current;
    if (!editor || !el) return;
    const watch = new ResizeObserver(() => layout());
    watch.observe(el);
    return () => watch.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editor]);
  // A new document from outside (made again, restored, another brand): follow it.
  useEffect(() => {
    if (!editor) return;
    let incoming: string;
    try {
      incoming = JSON.stringify(editor.schema.nodeFromJSON(parse(doc)).toJSON());
    } catch {
      return;
    }
    if (sent.current.delete(incoming) || incoming === saved.current) return;
    saved.current = incoming;
    editor.commands.setContent(parse(doc) as object, { emitUpdate: false });
    layout();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editor, doc]);
  useEffect(() => {
    editor?.setEditable(!readOnly);
  }, [editor, readOnly]);
  // Zoom changes the measured rects without changing the text's own height.
  useEffect(() => {
    layout();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [zoom]);
  useEffect(
    () => () => {
      if (pageTimer.current) window.clearTimeout(pageTimer.current);
      if (saveTimer.current && live.current && !live.current.isDestroyed) flush(live.current);
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );

  const height = pages * PITCH - GAP;
  return (
    <div className={styles.stage} style={{ width: `calc(210mm * ${zoom})`, height: height * zoom }}>
      <style>{DOC_CSS + CANVAS_CSS + fontCss}</style>
      <div className={`ndDoc ndCanvas ${styles.paper}`} style={{ ...brandVars(brand), transform: `scale(${zoom})`, height }}>
        {Array.from({ length: pages }, (_, i) => (
          <div key={i} className={styles.sheet} style={{ top: i * PITCH }}>
            <Sheet brand={brand} page={i + 1} pages={pages} date={date}>
              {null}
            </Sheet>
          </div>
        ))}
        <div ref={flow} className={styles.flow}>
          <EditorContent editor={editor} />
        </div>
      </div>
    </div>
  );
}
