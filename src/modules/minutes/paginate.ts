import type { Node as PMNode } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";

/** The minutes' pagination (D-099). One editor holds the whole document; this decides which sheet
 *  each block — or, for a table or a list that doesn't fit, each row or item — goes on. The canvas
 *  shows it with spacers (a table's header row repeated on the next sheet); the print page lays the
 *  same slices on real sheets, so the PDF breaks where the canvas does. Heights are measured without
 *  the spacers, so a pass doesn't feed the next one. */

const MM = 96 / 25.4;
/** An A4 sheet and its writing area (DOC_CSS's `.ndSheet` padding), in CSS px. */
export const SHEET = { height: 297 * MM, top: 34 * MM, bottom: (297 - 26) * MM };
/** The space between sheets in the canvas. */
export const GAP = 24;
export const PITCH = SHEET.height + GAP;

/** On a sheet: a whole block, or the rows/items [from, to) of a split one. */
export interface Slice {
  block: number;
  from?: number;
  to?: number;
}
export type Plan = Slice[][];

interface Box {
  h: number;
  mt: number;
  mb: number;
  /** A table's rows or a list's items: their tops (from the block's top) and heights. */
  parts?: { top: number; h: number }[];
  /** A table's header row, repeated on the next sheet. */
  header?: number;
  /** A page break: what follows starts a new sheet. */
  breaks?: boolean;
  /** A heading: stays on the sheet of what follows it. */
  keep?: boolean;
}

/** Where the canvas needs a spacer: before block `block` (or its part `part`), from sheet `from`
 *  at `landing` (sheet-relative, where it would start) to the top of sheet `from + 1`. */
interface Break {
  block: number;
  part?: number;
  from: number;
  landing: number;
  header: number;
}

function splittable(node: PMNode): boolean {
  return (node.type.name === "table" && node.attrs.kind !== "signatures") || node.type.name === "bulletList" || node.type.name === "orderedList";
}

/** The blocks' heights and margins, from the canvas (`scale`: its zoom). */
function measure(view: EditorView, scale: number): Box[] {
  const boxes: Box[] = [];
  view.state.doc.forEach((node, offset) => {
    const dom = view.nodeDOM(offset);
    if (!(dom instanceof HTMLElement)) {
      boxes.push({ h: 0, mt: 0, mb: 0 });
      return;
    }
    const style = getComputedStyle(dom);
    const rect = dom.getBoundingClientRect();
    const box: Box = { h: rect.height / scale, mt: parseFloat(style.marginTop) || 0, mb: parseFloat(style.marginBottom) || 0 };
    if (node.type.name === "pageBreak") box.breaks = true;
    if (node.type.name === "heading" || node.type.name === "eyebrow") box.keep = true;
    if (splittable(node)) {
      const kids = (node.type.name === "table" ? [...dom.querySelectorAll(":scope > tbody > tr")] : [...dom.children]) as HTMLElement[];
      let added = 0;
      const parts: { top: number; h: number }[] = [];
      for (const kid of kids) {
        const r = kid.getBoundingClientRect();
        if (kid.dataset.nd) added += r.height / scale;
        else parts.push({ top: (r.top - rect.top) / scale - added, h: r.height / scale });
      }
      box.h -= added;
      box.parts = parts;
      if (node.type.name === "table" && node.attrs.kind !== "facts" && node.firstChild?.firstChild?.type.name === "tableHeader") box.header = parts[0]?.h ?? 0;
    }
    boxes.push(box);
  });
  return boxes;
}

/** The sheets: blocks in order, a block that doesn't fit moved to the next sheet, a table or list
 *  split between rows or items. A block taller than a sheet stays whole (it overflows). */
export function layout(boxes: Box[]): { plan: Plan; breaks: Break[] } {
  const room = SHEET.bottom - SHEET.top;
  const fits = (top: number, h: number) => top + h <= room + 0.5;
  const plan: Plan = [[]];
  const breaks: Break[] = [];
  let y = 0;
  let prevMb = 0;
  let first = true;
  let forced = false;
  const sheet = () => plan[plan.length - 1];
  const next = () => {
    plan.push([]);
    y = 0;
    prevMb = 0;
    first = true;
  };
  boxes.forEach((b, i) => {
    let start = first ? 0 : y + Math.max(prevMb, b.mt);
    const moveWhole = () => {
      breaks.push({ block: i, from: plan.length - 1, landing: y + prevMb + b.mt, header: 0 });
      next();
      start = 0;
    };
    if (forced && !first) moveWhole();
    forced = false;
    if (b.breaks) {
      sheet().push({ block: i });
      y = start;
      prevMb = 0;
      first = false;
      forced = true;
      return;
    }
    const parts = b.parts ?? [];
    // A heading (and the headings right after it) goes where the first line of what follows goes.
    if (b.keep && !first && fits(start, b.h)) {
      let need = start + b.h;
      let mb = b.mb;
      for (let j = i + 1; j < boxes.length; j++) {
        const n = boxes[j];
        if (n.breaks) break;
        const lead = n.parts?.[n.header ? 1 : 0];
        need += Math.max(mb, n.mt) + (n.keep || !lead ? n.h : lead.top + lead.h);
        mb = n.mb;
        if (!n.keep) break;
      }
      if (!fits(need, 0) && need - start <= room) moveWhole();
    }
    if (fits(start, b.h) || parts.length < 2) {
      if (!fits(start, b.h) && !first) moveWhole();
      sheet().push({ block: i });
      y = start + b.h;
      prevMb = b.mb;
      first = false;
      return;
    }
    // A table or a list that doesn't fit: as many rows/items here as fit, the rest on the next sheets.
    const header = b.header ?? 0;
    const firstBody = b.header ? 1 : 0;
    const lead = parts[firstBody] ?? parts[0];
    if (!fits(start + lead.top, lead.h) && !first) moveWhole();
    let origin = start;
    let shift = 0;
    let from = 0;
    let segFirst = firstBody;
    for (let k = firstBody; k < parts.length; k++) {
      const top = origin + parts[k].top - shift;
      if (k > segFirst && !fits(top, parts[k].h)) {
        sheet().push({ block: i, from, to: k });
        breaks.push({ block: i, part: k, from: plan.length - 1, landing: top, header });
        next();
        from = k;
        segFirst = k;
        origin = 0;
        shift = parts[k].top - header;
      }
    }
    sheet().push(from === 0 ? { block: i } : { block: i, from, to: parts.length });
    y = origin + b.h - shift;
    prevMb = b.mb;
    first = false;
  });
  return { plan, breaks };
}

// ---- the canvas -------------------------------------------------------------------------------

export const paginationKey = new PluginKey<DecorationSet>("ndPagination");

/** Holds the spacers; `repaginate` sets them. */
export function paginationPlugin(): Plugin<DecorationSet> {
  return new Plugin<DecorationSet>({
    key: paginationKey,
    state: {
      init: () => DecorationSet.empty,
      apply: (tr, set) => (tr.getMeta(paginationKey) as DecorationSet | undefined) ?? set.map(tr.mapping, tr.doc),
    },
    props: {
      decorations(state) {
        return paginationKey.getState(state);
      },
    },
  });
}

function spacer(tag: "div" | "tr", height: number, cols: number): HTMLElement {
  const el = document.createElement(tag);
  el.dataset.nd = "push";
  el.contentEditable = "false";
  if (tag === "tr") {
    el.className = "ndPushRow";
    const td = el.appendChild(document.createElement("td"));
    td.colSpan = cols;
    td.style.height = `${height}px`;
  } else {
    el.style.height = `${height}px`;
  }
  return el;
}

function decorations(view: EditorView, breaks: Break[]): DecorationSet {
  const doc = view.state.doc;
  const starts: number[] = [];
  doc.forEach((_, offset) => starts.push(offset));
  const found: Decoration[] = [];
  for (const br of breaks) {
    const fromTop = br.from * PITCH + SHEET.top;
    const toTop = (br.from + 1) * PITCH + SHEET.top;
    const pos = starts[br.block];
    const node = doc.child(br.block);
    if (br.part === undefined) {
      const height = toTop - (fromTop + br.landing);
      found.push(Decoration.widget(pos, () => spacer("div", height, 0), { key: `b${br.block}-${height.toFixed(1)}`, side: -1 }));
      continue;
    }
    let at = pos + 1;
    for (let k = 0; k < br.part; k++) at += node.child(k).nodeSize;
    const total = toTop + br.header - (fromTop + br.landing);
    if (node.type.name === "table") {
      const cols = node.firstChild?.childCount ?? 1;
      found.push(Decoration.widget(at, () => spacer("tr", total - br.header, cols), { key: `r${br.block}.${br.part}-${total.toFixed(1)}`, side: -2 }));
      if (br.header) {
        found.push(
          Decoration.widget(
            at,
            (v) => {
              const head = v.nodeDOM(pos + 1);
              const clone = head instanceof HTMLElement ? (head.cloneNode(true) as HTMLElement) : document.createElement("tr");
              clone.dataset.nd = "header";
              clone.contentEditable = "false";
              return clone;
            },
            { key: `h${br.block}.${br.part}`, side: -1 },
          ),
        );
      }
    } else {
      found.push(Decoration.widget(at, () => spacer("div", total, 0), { key: `i${br.block}.${br.part}-${total.toFixed(1)}`, side: -1 }));
    }
  }
  return DecorationSet.create(doc, found);
}

/** Measures the canvas, lays out the sheets and sets the spacers (only when they change). */
export function repaginate(view: EditorView, scale: number, last: { key: string }): Plan {
  const { plan, breaks } = layout(measure(view, scale));
  const key = JSON.stringify(breaks.map((b) => [b.block, b.part, b.from, Math.round(b.landing * 2), Math.round(b.header * 2)]));
  if (key !== last.key) {
    last.key = key;
    view.dispatch(view.state.tr.setMeta(paginationKey, decorations(view, breaks)).setMeta("addToHistory", false));
  }
  return plan;
}
