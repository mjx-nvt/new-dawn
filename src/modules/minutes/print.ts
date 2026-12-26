import { getHTMLFromFragment, getSchema } from "@tiptap/react";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Brand, Labels } from "../../kernel/bridge/brands";
import { DOC_CSS, brandVars } from "./docStyle";
import { BRACKETS, MINUTES_EXTENSIONS } from "./extensions";
import type { Plan, Slice } from "./paginate";
import Sheet from "./Sheet";

/** The print page (D-099): the minutes on real A4 sheets, cut where the canvas cut them (`plan`),
 *  for the PDF helper. Files (fonts, the logo) are absolute paths, read from disk; nothing else
 *  loads. `window.__ndReady` tells the helper the fonts and pictures are in. */

const BODY = "@@nd-body@@";

function escapeAttr(text: string): string {
  return text.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");
}

/** A file path as a URL the print page loads from disk. */
function fileUrl(path: string): string {
  return `file://${path.split("/").map(encodeURIComponent).join("/")}`;
}

/** Bracketed fields muted, as the canvas shows them. */
function muteBrackets(root: HTMLElement) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const texts: Text[] = [];
  while (walker.nextNode()) texts.push(walker.currentNode as Text);
  for (const text of texts) {
    const value = text.data;
    if (!BRACKETS.test(value)) continue;
    BRACKETS.lastIndex = 0;
    const frag = document.createDocumentFragment();
    let at = 0;
    for (const m of value.matchAll(BRACKETS)) {
      frag.append(value.slice(at, m.index));
      const span = document.createElement("span");
      span.className = "ndMuted";
      span.textContent = m[0];
      frag.append(span);
      at = m.index + m[0].length;
    }
    frag.append(value.slice(at));
    text.replaceWith(frag);
  }
}

/** A block, or the rows/items of it on this sheet (a table's header row repeated). */
function slice(block: Element, s: Slice): string {
  if (s.from === undefined) return block.outerHTML;
  const copy = block.cloneNode(true) as HTMLElement;
  if (copy.tagName === "TABLE") {
    const rows = [...copy.querySelectorAll(":scope > tbody > tr")];
    const header = rows[0]?.querySelector("th") && copy.dataset.kind !== "facts" ? rows[0] : null;
    rows.forEach((row, i) => {
      if ((i < s.from! || i >= s.to!) && row !== header) row.remove();
    });
  } else {
    const items = [...copy.children];
    items.forEach((item, i) => (i < s.from! || i >= s.to!) && item.remove());
    if (copy.tagName === "OL") copy.setAttribute("start", String(Number(copy.getAttribute("start") ?? 1) + s.from));
  }
  return copy.outerHTML;
}

/** The brand's @font-face rules (from `brand_font_css`, absolute paths) as file URLs. */
export function printFontCss(raw: string): string {
  return raw.replace(/url\("([^"]+)"\)/g, (_, path: string) => `url("${fileUrl(path)}")`);
}

export function printHtml({ doc, plan, brand, labels, date, fontCss }: { doc: string; plan: Plan; brand: Brand; labels: Labels; date: string; fontCss: string }): string {
  const schema = getSchema(MINUTES_EXTENSIONS);
  const node = schema.nodeFromJSON(JSON.parse(doc));
  const host = document.createElement("div");
  host.innerHTML = getHTMLFromFragment(node.content, schema);
  muteBrackets(host);
  const blocks = [...host.children];
  const logo = brand.tokens.logo ? fileUrl(`${brand.folder}/${brand.tokens.logo}`) : null;
  const sheets = plan
    .map((slices, i) => {
      const sheet = renderToStaticMarkup(createElement(Sheet, { brand, labels, page: i + 1, pages: plan.length, date, logoSrc: logo, children: BODY }));
      return sheet.replace(BODY, slices.map((s) => (blocks[s.block] ? slice(blocks[s.block], s) : "")).join(""));
    })
    .join("");
  const vars = Object.entries(brandVars(brand))
    .map(([k, v]) => `${k}: ${String(v)}`)
    .join("; ");
  return `<!doctype html><html><head><meta charset="utf-8"><style>@page { size: A4; margin: 0; } html, body { margin: 0; padding: 0; background: #fff; }
${fontCss}
${DOC_CSS}</style></head><body><div class="ndDoc" style="${escapeAttr(vars)}">${sheets}</div>
<script>Promise.all([document.fonts.ready, ...[...document.images].map((i) => i.decode().catch(() => {}))]).then(() => { window.__ndReady = true; });</script></body></html>`;
}
