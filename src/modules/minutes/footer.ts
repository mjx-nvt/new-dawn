import type { JSONContent } from "@tiptap/react";

/** A brand's footer (D-103): two blocks, each lines of a small markup — `**bold**`, `*italic*`,
 *  `***both***`, `[text](url)` and the placeholders below, `\` escaping a mark — kept as text in the
 *  brand, edited as rich text, filled per sheet the same in the canvas and the PDF. */
export const FOOTER_FIELDS = ["organisation", "date", "page", "pages"] as const;
export type FooterField = (typeof FOOTER_FIELDS)[number];

export type FooterRun = { text: string; bold?: boolean; italic?: boolean; href?: string } | { field: FooterField };

const TOKEN =
  /\\([\\*[\]{}])|\*\*\*((?:\\.|[^*\\])+)\*\*\*|\*\*((?:\\.|[^*\\])+)\*\*|\*((?:\\.|[^*\\])+)\*|\[((?:\\.|[^\]\\])+)\]\(([^)\s]+)\)|\{(organisation|date|page|pages)\}/g;
const unescape = (s: string) => s.replace(/\\(.)/g, "$1");
const escape = (s: string) => s.replace(/[\\*[\]{}]/g, "\\$&");

/** The footer block's lines, each its runs. */
export function footerLines(markup: string): FooterRun[][] {
  return markup.split("\n").map((line) => {
    const runs: FooterRun[] = [];
    const plain = (text: string) => text && runs.push({ text });
    let last = 0;
    for (const m of line.matchAll(TOKEN)) {
      plain(line.slice(last, m.index));
      last = m.index + m[0].length;
      if (m[1] !== undefined) plain(m[1]);
      else if (m[2] !== undefined) runs.push({ text: unescape(m[2]), bold: true, italic: true });
      else if (m[3] !== undefined) runs.push({ text: unescape(m[3]), bold: true });
      else if (m[4] !== undefined) runs.push({ text: unescape(m[4]), italic: true });
      else if (m[5] !== undefined) runs.push({ text: unescape(m[5]), href: m[6] });
      else runs.push({ field: m[7] as FooterField });
    }
    plain(line.slice(last));
    return runs;
  });
}

/** The markup as the footer editor's document: a paragraph a line, the placeholders as chips. */
export function footerDoc(markup: string): JSONContent {
  return {
    type: "doc",
    content: footerLines(markup).map((runs) => {
      const content = runs.flatMap((r): JSONContent[] => {
        if ("field" in r) return [{ type: "footerField", attrs: { name: r.field } }];
        const marks = [...(r.bold ? [{ type: "bold" }] : []), ...(r.italic ? [{ type: "italic" }] : []), ...(r.href ? [{ type: "link", attrs: { href: r.href } }] : [])];
        return [{ type: "text", text: r.text, ...(marks.length ? { marks } : {}) }];
      });
      return { type: "paragraph", ...(content.length ? { content } : {}) };
    }),
  };
}

/** The footer editor's document as markup (a link keeps its text only, without bold or italic). */
export function footerMarkup(doc: JSONContent): string {
  return (doc.content ?? [])
    .map((p) =>
      (p.content ?? [])
        .map((n) => {
          if (n.type === "footerField") return `{${String(n.attrs?.name)}}`;
          const text = escape(n.text ?? "");
          const marks = new Set((n.marks ?? []).map((m) => m.type));
          const href = n.marks?.find((m) => m.type === "link")?.attrs?.href;
          if (typeof href === "string" && href) return `[${text}](${href.replace(/[\s)]/g, encodeURIComponent)})`;
          if (marks.has("bold") && marks.has("italic")) return `***${text}***`;
          if (marks.has("bold")) return `**${text}**`;
          if (marks.has("italic")) return `*${text}*`;
          return text;
        })
        .join(""),
    )
    .join("\n");
}
