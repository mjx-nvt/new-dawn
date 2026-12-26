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

function bracketMarks(doc: PMNode): DecorationSet {
  const found: Decoration[] = [];
  doc.descendants((node, pos) => {
    if (!node.isText || !node.text) return;
    for (const m of node.text.matchAll(BRACKETS)) found.push(Decoration.inline(pos + m.index, pos + m.index + m[0].length, { class: "ndMuted" }));
  });
  return DecorationSet.create(doc, found);
}

/** Bracketed fields read muted until filled (colour only: the layout doesn't change). */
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
