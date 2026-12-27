// The minutes' numbered tables (D-099, 0.13.1): renumbering, adding rows, a missing table made
// under its heading, and the blank fields' names. node --experimental-strip-types scripts/check-rows.ts
import assert from "node:assert/strict";
import { getSchema } from "@tiptap/react";
import { EditorState, TextSelection } from "@tiptap/pm/state";
import { MINUTES_EXTENSIONS, fieldName } from "../src/modules/minutes/extensions.ts";
import { addRow, renumberPlugin } from "../src/modules/minutes/rows.ts";

const schema = getSchema(MINUTES_EXTENSIONS);
const p = (t = "") => ({ type: "paragraph", content: t ? [{ type: "text", text: t }] : [] });
const c = (t: string, head = false) => ({ type: head ? "tableHeader" : "tableCell", content: [p(t)] });
const r = (...cells: object[]) => ({ type: "tableRow", content: cells });
const h2 = (t: string) => ({ type: "heading", attrs: { level: 2 }, content: [{ type: "text", text: t }] });
const doc = (...content: object[]) => schema.nodeFromJSON({ type: "doc", content });
const state = (d: ReturnType<typeof doc>) => EditorState.create({ schema, doc: d, plugins: [renumberPlugin()] });
const apply = (s: EditorState, tr: ReturnType<EditorState["tr"]["insertText"]>) => s.applyTransaction(tr).state;
const ids = (s: EditorState, kind: string) => {
  const out: string[] = [];
  s.doc.forEach((n) => n.attrs.kind === kind && n.forEach((row) => row.firstChild?.type.name === "tableCell" && out.push(row.firstChild.textContent)));
  return out;
};

const facts = { type: "table", attrs: { kind: "facts" }, content: [r(c("Venue · Địa điểm", true), c("[ ]")), r(c("Chair", true), c("[ ]"))] };
const decisions = { type: "table", attrs: { kind: "decisions" }, content: [r(c("#", true), c("Decision", true)), r(c("QĐ-01"), c("Go")), r(c("QĐ-02"), c("Wait")), r(c("QĐ-03"), c("Stop"))] };
const issues = { type: "table", attrs: { kind: "issues" }, content: [r(c("#", true), c("Issue", true)), r(c("1"), c("Budget?"))] };
let s = state(doc(facts, h2("4. Decisions"), decisions, h2("5. Phân công công việc tiếp theo"), p("[Không có]"), h2("6. Open issues"), issues, p()));

// Deleting the first decision renumbers the rest.
let firstRow = -1;
s.doc.descendants((n, pos) => {
  if (firstRow < 0 && n.type.name === "tableRow" && n.firstChild?.textContent === "QĐ-01") firstRow = pos;
});
s = apply(s, s.tr.delete(firstRow, firstRow + s.doc.nodeAt(firstRow)!.nodeSize));
assert.deepEqual(ids(s, "decisions"), ["QĐ-01", "QĐ-02"]);

// A typed number is put back.
const second = s.doc.resolve(firstRow + 3);
s = apply(s, s.tr.insertText("x", second.pos));
assert.deepEqual(ids(s, "decisions"), ["QĐ-01", "QĐ-02"]);

// Add: a row at the end, numbered, the cursor in its second cell.
s = apply(s, addRow(s, "decisions"));
assert.deepEqual(ids(s, "decisions"), ["QĐ-01", "QĐ-02", "QĐ-03"]);
assert.equal(s.selection.$from.node(-1).type.name, "tableCell");
assert.equal(s.selection.$from.index(-2), 1, "the second cell");
s = apply(s, addRow(s, "issues"));
assert.deepEqual(ids(s, "issues"), ["1", "2"]);

// A missing table is made under its heading, in its labels, replacing "[Không có]".
s = apply(s, addRow(s, "actions"));
assert.deepEqual(ids(s, "actions"), ["CV-01"]);
const made = s.doc.toJSON().content as { type: string; attrs?: { kind?: string }; content?: { content: { content: { content?: { text: string }[] }[] }[] }[] }[];
const at = made.findIndex((n) => n.attrs?.kind === "actions");
assert.equal(made[at - 1].type, "heading");
assert.equal(made[at + 1].type, "heading", "the placeholder went");
assert.equal(made[at].content?.[0].content[1].content[0].content?.[0].text, "Nội dung công việc");
assert.equal(made[at].content?.[1].content[4].content[0].content?.[0].text, "Open");

// From the / menu on an empty line elsewhere: the line goes.
const empty = s.doc.content.size - 1;
s = s.apply(s.tr.setSelection(TextSelection.create(s.doc, empty)));
const blocks = s.doc.childCount;
s = apply(s, addRow(s, "decisions", true));
assert.equal(s.doc.childCount, blocks - 1);
assert.deepEqual(ids(s, "decisions"), ["QĐ-01", "QĐ-02", "QĐ-03", "QĐ-04"]);

// Blank fields are named by their row's label, the English half.
const names: string[] = [];
s.doc.descendants((n, pos) => {
  if (n.isText && n.text === "[ ]") names.push(fieldName(s.doc, pos));
});
assert.deepEqual(names, ["Venue", "Chair"]);
console.log("rows: ok");
