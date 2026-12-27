import { Table, TableCell, TableHeader, TableRow } from "@tiptap/extension-table";
import { Extension, Node, mergeAttributes, type AnyExtension } from "@tiptap/react";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import type { Node as PMNode } from "@tiptap/pm/model";
import StarterKit from "@tiptap/starter-kit";

/** The minutes' document (D-099): the editor's blocks, the same in the canvas and the print page
 *  (`getHTMLFromFragment` with these extensions), so the PDF is the canvas. */

/** "MEETING MINUTES · BIÊN BẢN CUỘC HỌP" above the title. */
const Eyebrow = Node.create({
  name: "eyebrow",
  group: "block",
  content: "inline*",
  parseHTML: () => [{ tag: "p.ndEyebrow", priority: 60 }],
  renderHTML: ({ HTMLAttributes }) => ["p", mergeAttributes(HTMLAttributes, { class: "ndEyebrow" }), 0],
});

/** What follows starts on a new sheet. */
const PageBreak = Node.create({
  name: "pageBreak",
  group: "block",
  atom: true,
  selectable: true,
  parseHTML: () => [{ tag: "div[data-type='page-break']" }],
  renderHTML: () => ["div", { class: "ndBreak", "data-type": "page-break" }],
});

/** A table's kind (facts, attendees, decisions, actions, issues, circulation, signatures) sets its
 *  column widths; no node view, so the canvas renders the table as the print page does. */
const MinutesTable = Table.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      kind: {
        default: null,
        parseHTML: (el: HTMLElement) => el.getAttribute("data-kind"),
        renderHTML: (attrs: Record<string, unknown>) => (attrs.kind ? { "data-kind": String(attrs.kind) } : {}),
      },
    };
  },
}).configure({ resizable: false, View: null });

export const MINUTES_EXTENSIONS: AnyExtension[] = [
  StarterKit.configure({ heading: { levels: [1, 2, 3] }, trailingNode: false, codeBlock: false, code: false, link: { openOnClick: false, autolink: false } }),
  Eyebrow,
  PageBreak,
  MinutesTable,
  TableRow,
  TableHeader,
  TableCell,
];

/** "[Venue, room — or video link]": a field still to fill. */
export const BRACKETS = /\[[^\]\n]+\]/g;

/** "[ ]": a field left blank, named in the canvas and blank on paper. */
const SOFT = /\[[ \u00a0]*\]/g;

/** A table cell's field: its row's label (the facts table), else its column's header; the English
 *  half of a bilingual one ("Venue · Địa điểm" → "Venue"). */
export function fieldName(doc: PMNode, pos: number): string {
  const $p = doc.resolve(pos);
  for (let d = $p.depth; d > 1; d--) {
    if ($p.node(d).type.name !== "tableCell") continue;
    const row = $p.node(d - 1);
    const head = $p.node(d - 2).firstChild;
    const index = $p.index(d - 1);
    const named = index > 0 && row.firstChild?.type.name === "tableHeader" ? row.firstChild : head && index < head.childCount && head.child(index).type.name === "tableHeader" ? head.child(index) : null;
    return named?.textContent.split(" · ")[0].trim() ?? "";
  }
  return "";
}

function bracketMarks(doc: PMNode): DecorationSet {
  const found: Decoration[] = [];
  doc.descendants((node, pos) => {
    if (!node.isText || !node.text) return;
    for (const m of node.text.matchAll(BRACKETS)) found.push(Decoration.inline(pos + m.index, pos + m.index + m[0].length, { class: "ndMuted" }));
    for (const m of node.text.matchAll(SOFT)) {
      const name = fieldName(doc, pos + m.index);
      if (!name) continue;
      const span = document.createElement("span");
      span.className = "ndSoft";
      span.textContent = name;
      found.push(Decoration.widget(pos + m.index + 1, span, { side: -1, key: `soft-${name}`, ignoreSelection: true }));
    }
  });
  return DecorationSet.create(doc, found);
}

/** Bracketed fields read muted until filled (colour only: the layout doesn't change); a blank one
 *  shows its field's name (Venue, Chair…), which the print page never has. */
export const Brackets = Extension.create({
  name: "ndBrackets",
  addProseMirrorPlugins: () => [
    new Plugin<DecorationSet>({
      key: new PluginKey("ndBrackets"),
      state: { init: (_, state) => bracketMarks(state.doc), apply: (tr, set) => (tr.docChanged ? bracketMarks(tr.doc) : set) },
      props: { decorations(state) { return this.getState(state); } },
    }),
  ],
});
