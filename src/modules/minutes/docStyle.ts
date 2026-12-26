import type { CSSProperties } from "react";
import type { Brand, FontChoice, Labels } from "../../kernel/bridge/brands";

/** The minutes' paper (D-099): A4 sheets in a brand's colours and fonts, the same in the canvas, the
 *  brand preview and the PDF. Every rule sits under `.ndDoc`, so nothing reaches the app's own UI;
 *  the brand's values come in as `--doc-*` properties on that element only (the D-033 rule: brand
 *  values style the document, never the UI). */
export const DOC_CSS = `
.ndDoc { -webkit-print-color-adjust: exact; print-color-adjust: exact; color: var(--doc-text); font-family: var(--doc-body), -apple-system, sans-serif; }
.ndDoc * { box-sizing: border-box; }
.ndSheet { position: relative; width: 210mm; height: 297mm; padding: 34mm 19mm 26mm; background: #fff; overflow: hidden; break-after: page; }
.ndSheet:last-child { break-after: auto; }
.ndHeader { position: absolute; top: 9mm; left: 19mm; right: 19mm; display: flex; align-items: center; gap: 5mm; padding-bottom: 3mm; border-bottom: 0.6pt solid var(--doc-tint88); }
.ndHeader[data-logo="right"] { flex-direction: row-reverse; }
.ndHeader[data-logo="center"] { flex-direction: column; gap: 2mm; text-align: center; }
.ndLogo { display: block; height: var(--doc-logo-h); max-width: 70mm; object-fit: contain; }
.ndOrg { font-family: var(--doc-heading), serif; font-weight: 700; font-size: 13pt; color: var(--doc-deep); }
.ndLines { flex: 1; display: flex; flex-direction: column; gap: 0.6mm; font-size: 8pt; line-height: 1.35; color: var(--doc-deep); text-align: right; }
.ndHeader[data-logo="right"] .ndLines { text-align: left; }
.ndHeader[data-logo="center"] .ndLines { text-align: center; }
.ndFooter { position: absolute; bottom: 9mm; left: 19mm; right: 19mm; display: flex; gap: 6mm; padding-top: 2mm; border-top: 0.6pt solid var(--doc-tint88); font-size: 7pt; line-height: 1.4; color: #5B6470; white-space: pre-line; }
.ndFooter > :first-child { flex: 1; }
.ndPage { margin-left: auto; white-space: nowrap; color: var(--doc-deep); }
.ndBody { font-size: 10pt; line-height: 1.5; }
.ndBody p { margin: 0 0 2.5mm; }
.ndBody ul, .ndBody ol { margin: 0 0 2.5mm; padding-left: 6mm; }
.ndBody li { margin: 0 0 1mm; }
.ndEyebrow { margin: 0 0 1.5mm; font-size: 7.5pt; font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; color: var(--doc-accent); }
.ndBody h1 { margin: 0 0 4mm; font-family: var(--doc-heading), serif; font-size: 20pt; line-height: 1.2; font-weight: 700; color: var(--doc-deep); }
.ndBody h2 { margin: 6mm 0 2.5mm; padding-bottom: 1mm; border-bottom: 0.6pt solid var(--doc-tint88); font-family: var(--doc-heading), serif; font-size: 12.5pt; font-weight: 700; color: var(--doc-deep); }
.ndBody h3 { margin: 4mm 0 1.5mm; font-family: var(--doc-heading), serif; font-size: 10.5pt; font-weight: 700; color: var(--doc-deep); }
.ndBody table { width: 100%; margin: 0 0 3mm; border-collapse: collapse; font-size: 8.8pt; line-height: 1.4; }
.ndBody th, .ndBody td { padding: 1.4mm 2mm; border: 0.5pt solid var(--doc-tint88); text-align: left; vertical-align: top; }
.ndBody thead th { background: var(--doc-deep); color: #fff; font-weight: 600; }
.ndBody tbody tr:nth-child(even) td { background: var(--doc-tint97); }
.ndBody .ndFacts th { width: 30%; background: var(--doc-tint93); color: var(--doc-deep); font-weight: 600; }
.ndBody .ndMuted { color: #8A93A0; font-style: italic; }
.ndBody .ndSign { display: flex; gap: 10mm; margin-top: 8mm; }
.ndBody .ndSign > div { flex: 1; text-align: center; }
.ndBody .ndSign .ndSignLine { height: 18mm; }
`;

function family(font: FontChoice): string {
  return `"${font.family.replace(/"/g, "")}"`;
}

/** The brand's values as the document's custom properties (set on `.ndDoc` only). */
export function brandVars(brand: Brand): CSSProperties {
  const t = brand.tokens;
  return {
    "--doc-text": t.text,
    "--doc-accent": brand.palette.accent,
    "--doc-deep": brand.palette.deep,
    "--doc-tint97": brand.palette.tint97,
    "--doc-tint93": brand.palette.tint93,
    "--doc-tint88": brand.palette.tint88,
    "--doc-tint78": brand.palette.tint78,
    "--doc-heading": family(t.heading_font),
    "--doc-body": family(t.body_font),
    "--doc-logo-h": `${t.logo_height_mm ?? 14}mm`,
  } as CSSProperties;
}

/** "Trang 2 / 5 · Page 2 / 5", in the document's labels. */
export function pageLabel(labels: Labels, page: number, pages: number): string {
  const en = `Page ${page} / ${pages}`;
  const vi = `Trang ${page} / ${pages}`;
  return labels === "en" ? en : labels === "vi" ? vi : `${vi} · ${en}`;
}

/** A footer block with its placeholders filled. */
export function fillFooter(text: string, brand: Brand, date: string): string {
  return text.replace(/\{organisation\}/g, brand.organisation || brand.name).replace(/\{date\}/g, date);
}
