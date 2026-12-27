import { Extension } from "@tiptap/react";
import type { Node as PMNode } from "@tiptap/pm/model";
import { Plugin, PluginKey, TextSelection, type EditorState, type Transaction } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";

/** The minutes' numbered tables — decisions, actions, open issues: their rows number themselves on
 *  every edit, an Add button sits under each, and a missing one is made under its heading. The
 *  headings and headers mirror `generate` in `minutes_doc.rs`, in its three label modes. */

export type RowKind = "decisions" | "actions" | "issues";
type Pair = [en: string, vi: string];
type Mode = "en" | "vi" | "en_vi";

export const ROW_KINDS: Record<RowKind, { heading: Pair; head: Pair[]; add: string; id: (n: number) => string }> = {
  decisions: {
    heading: ["Decisions", "Kết luận và quyết định"],
    head: [["#", "STT"], ["Decision", "Nội dung kết luận"], ["Decided by", "Người quyết định"], ["Condition / note", "Điều kiện / ghi chú"]],
    add: "Add a decision",
    id: (n) => `QĐ-${String(n).padStart(2, "0")}`,
  },
  actions: {
    heading: ["Actions", "Phân công công việc tiếp theo"],
    head: [["ID", "Mã"], ["Action", "Nội dung công việc"], ["Owner", "Đầu mối"], ["Due", "Thời hạn"], ["Status", "Trạng thái"]],
    add: "Add an action",
    id: (n) => `CV-${String(n).padStart(2, "0")}`,
  },
  issues: {
    heading: ["Open issues", "Các vấn đề tồn đọng cần làm rõ"],
    head: [["#", "STT"], ["Issue", "Vấn đề"], ["Who can answer", "Người trả lời"], ["By", "Hạn"]],
    add: "Add an issue",
    id: (n) => String(n),
  },
};
const KINDS = Object.keys(ROW_KINDS) as RowKind[];

function kindOf(node: PMNode): RowKind | null {
  const k = node.type.name === "table" ? node.attrs.kind : null;
  return k === "decisions" || k === "actions" || k === "issues" ? k : null;
}

const label = ([en, vi]: Pair, mode: Mode) => (mode === "en" ? en : mode === "vi" ? vi : `${en} · ${vi}`);

/** The first cells that read the wrong number: [the cell's position, the number it should read]. */
export function misnumbered(doc: PMNode): [number, string][] {
  const out: [number, string][] = [];
  doc.forEach((table, at) => {
    const kind = kindOf(table);
    if (!kind) return;
    let n = 0;
    table.forEach((row, rowAt) => {
      const cell = row.firstChild;
      if (!cell || cell.type.name === "tableHeader") return;
      const want = ROW_KINDS[kind].id(++n);
      if (cell.textContent !== want) out.push([at + 1 + rowAt + 1, want]);
    });
  });
  return out;
}

/** The kind's table, else its section's heading (and the labels it is in), else nothing. */
function find(doc: PMNode, kind: RowKind) {
  let table: { pos: number; node: PMNode } | null = null;
  let heading: { pos: number; node: PMNode; mode: Mode } | null = null;
  const [en, vi] = ROW_KINDS[kind].heading;
  doc.forEach((node, pos) => {
    if (!table && kindOf(node) === kind) table = { pos, node };
    if (!heading && node.type.name === "heading" && node.attrs.level === 2) {
      const text = node.textContent;
      const mode: Mode | null = text.includes(en) && text.includes(vi) ? "en_vi" : text.includes(en) ? "en" : text.includes(vi) ? "vi" : null;
      if (mode) heading = { pos, node, mode };
    }
  });
  return { table: table as { pos: number; node: PMNode } | null, heading: heading as { pos: number; node: PMNode; mode: Mode } | null };
}

/** "[None recorded]" under a section's heading: what a made table replaces. */
function placeholderAfter(doc: PMNode, pos: number): PMNode | null {
  const next = doc.nodeAt(pos);
  return next?.type.name === "paragraph" && /^\[[^\]]*\]$/.test(next.textContent.trim()) ? next : null;
}

/** A row added to the kind's table — made under its heading if missing, else at the cursor — with
 *  the cursor in its second cell. `dropEmpty`: the empty line the cursor is on goes (the `/` menu). */
export function addRow(state: EditorState, kind: RowKind, dropEmpty = false): Transaction {
  const s = state.schema;
  const spec = ROW_KINDS[kind];
  const cell = (type: "tableCell" | "tableHeader", text = "") => s.nodes[type].create(null, s.nodes.paragraph.create(null, text ? s.text(text) : null));
  const row = (cols: number) => s.nodes.tableRow.create(null, Array.from({ length: cols }, (_, i) => cell("tableCell", kind === "actions" && i === cols - 1 ? "Open" : "")));
  const { table, heading } = find(state.doc, kind);
  const $at = state.selection.$from;
  const blockPos = $at.depth ? $at.before(1) : $at.pos;
  const block = state.doc.nodeAt(blockPos);
  const emptyLine = block?.type.name === "paragraph" && block.content.size === 0 ? { from: blockPos, to: blockPos + block.nodeSize } : null;
  const tr = state.tr;
  let rowPos: number;
  let drop = dropEmpty ? emptyLine : null;
  if (table) {
    rowPos = table.pos + table.node.nodeSize - 1;
    tr.insert(rowPos, row(table.node.firstChild?.childCount ?? spec.head.length));
  } else {
    const head = s.nodes.tableRow.create(null, spec.head.map((p) => cell("tableHeader", label(p, heading?.mode ?? "en_vi"))));
    const made = s.nodes.table.create({ kind }, [head, row(spec.head.length)]);
    let from: number;
    let to: number;
    if (heading) {
      from = to = heading.pos + heading.node.nodeSize;
      to += placeholderAfter(state.doc, from)?.nodeSize ?? 0;
    } else if (emptyLine) {
      ({ from, to } = emptyLine);
      drop = null;
    } else {
      from = to = blockPos + (block?.nodeSize ?? 0);
    }
    tr.replaceWith(from, to, made);
    rowPos = from + 1 + head.nodeSize;
  }
  const added = tr.doc.nodeAt(rowPos);
  let target = rowPos + 1 + (added?.firstChild?.nodeSize ?? 0) + 2;
  if (drop) {
    const steps = tr.steps.length;
    tr.delete(tr.mapping.map(drop.from), tr.mapping.map(drop.to));
    target = tr.mapping.slice(steps).map(target);
  }
  return tr.setSelection(TextSelection.create(tr.doc, target)).scrollIntoView();
}

/** Where a kind's Add button goes: under its table, else at the end of its heading's placeholder. */
function addButtons(doc: PMNode): DecorationSet {
  const found: Decoration[] = [];
  for (const kind of KINDS) {
    const { table, heading } = find(doc, kind);
    let at: number | null = null;
    if (table) at = table.pos + table.node.nodeSize;
    else if (heading) {
      at = heading.pos + heading.node.nodeSize;
      at += placeholderAfter(doc, at)?.nodeSize ?? 0;
    }
    if (at === null) continue;
    found.push(
      Decoration.widget(
        at,
        (view) => {
          const wrap = document.createElement("div");
          wrap.className = "ndAddRow";
          wrap.contentEditable = "false";
          const button = document.createElement("button");
          button.type = "button";
          button.textContent = `+ ${ROW_KINDS[kind].add}`;
          button.addEventListener("mousedown", (e) => e.preventDefault());
          button.addEventListener("click", () => {
            view.dispatch(addRow(view.state, kind));
            view.focus();
          });
          wrap.append(button);
          return wrap;
        },
        { side: -1, key: `add-${kind}`, ignoreSelection: true, stopEvent: () => true },
      ),
    );
  }
  return DecorationSet.create(doc, found);
}

/** Numbering and the Add buttons, in the canvas only (the print page has neither). */
export const Rows = Extension.create({
  name: "ndRows",
  addProseMirrorPlugins: () => [renumberPlugin(), addPlugin()],
});

export function renumberPlugin() {
  return new Plugin({
    key: new PluginKey("ndRenumber"),
    appendTransaction(trs, _old, state) {
      if (!trs.some((t) => t.docChanged)) return null;
      const wrong = misnumbered(state.doc);
      if (!wrong.length) return null;
      const tr = state.tr;
      for (const [pos, text] of wrong.reverse()) {
        const cell = tr.doc.nodeAt(pos);
        if (cell) tr.replaceWith(pos + 1, pos + cell.nodeSize - 1, state.schema.nodes.paragraph.create(null, state.schema.text(text)));
      }
      return tr;
    },
  });
}

function addPlugin() {
  return new Plugin<DecorationSet>({
    key: new PluginKey("ndAddRow"),
    state: { init: (_, state) => addButtons(state.doc), apply: (tr, set) => (tr.docChanged ? addButtons(tr.doc) : set) },
    props: {
      decorations(state) {
        return this.getState(state);
      },
    },
  });
}
