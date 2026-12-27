# New Dawn — The minutes document (A4 canvas → PDF)

_Rewritten 2026-12-27 for 0.13.0 (D-099); 0.13.1 (D-103) added the look chain, the footer fields, the numbered tables and the `/` menu. The DOCX design this file used to describe (templates per workspace, a Word/LibreOffice/Pages converter chain: D-006, D-023, D-024, D-028, D-040) is gone. The history is in `DECISIONS.md` and git._

## 1. What it does

A summarised meeting has **minutes**: a document made from the summary, shown on real A4 sheets in its look — the minutes' **Styled as** if set, else the brand of the meeting's entity, else the Default entity's, else the plain look (D-103). You can edit it in place, and **Export PDF** prints exactly what you see. **Email…** attaches the newest PDF.

## 2. The document

- **Storage** (`minutes`, `minutes_version`, migration 0047):
  - one row per meeting: `doc_json` (TipTap JSON), the brand, the labels (EN·VI / EN / VI), and whether it was edited;
  - up to 10 earlier versions, each with its brand and labels.
- **Made from the summary** (`modules/meetings/minutes_doc.rs`):
  - the old template's sections and their bilingual words;
  - the facts table;
  - the attendees by organisation;
  - the discussion, decisions, actions, open issues, circulation and signatures;
  - the brand's reference prefix, classification and signature name and title;
  - `[ ]` for each field still to fill (venue, chair…): the canvas names it in muted italics, the paper leaves it blank.
- **Following the summary:**
  - minutes you haven't edited follow it;
  - edited minutes are kept, and say when the summary has moved on;
  - **Regenerate** saves a version first;
  - changing the labels or restoring a version saves one too.
- **Blocks** (`src/modules/minutes/extensions.ts`):
  - TipTap's own blocks;
  - tables with a `kind` (facts, attendees, decisions, actions, issues, circulation, signatures), where signatures are a two-cell table without a header;
  - an eyebrow node;
  - a page-break node.
- **Numbered tables** (`rows.ts`): decisions (QĐ-01…), actions (CV-01…) and open issues (1, 2…) renumber on every edit; an **Add** button sits under each (canvas only), and a missing one is made under its heading in the labels the heading is in. Their headings and headers mirror `generate`.
- **The `/` menu**, at the start of a line: Heading 1–3, Bulleted list, Numbered list, Table, Page break, Decision, Action, Issue.

## 3. The canvas (`src/modules/minutes/`)

- **`MinutesCanvas.tsx`** is one editor over the brand's sheets (`Sheet.tsx`: the header lines and logo, the footer left and right). The footer is the brand's markup (`footer.ts`: lines, `**bold**`, `*italic*`, `[text](url)`, and the fields `{organisation}` `{date}` `{page}` `{pages}`, filled per sheet); the page number is text in the right block ("Page {page} / {pages}…", put there once for older brands).
- **Zoom, Styled as, labels and versions** sit in its bar, with a formatting bar for the text.
- **`docStyle.ts`** is the paper, the same in the canvas, the entity page's first page and the print. Tables' header rows and the h2 rule take the brand's accent colour (`--doc-table`, `--doc-rule`). The brand's colours and fonts are CSS variables scoped to `.ndDoc`, never `:root` (the UI stays Majoris, D-033). Fonts load as `@font-face` rules from New Dawn's bundled fonts (`resources/fonts`), the Mac's own, or a file kept with the brand.
- **`paginate.ts` → `layout()`** measures each block's boxes and fills the sheets:
  - a table splits between rows, with its header row repeated on the next sheet;
  - a list splits between items;
  - a heading or eyebrow moves with the start of what follows it;
  - a page-break node starts a new sheet.
  - The result is a plan of where each sheet starts, drawn in the canvas as spacers. The text itself is never cut.
- **Re-layout:** a `ResizeObserver` on the text lays it out again whenever its height changes (an edit, a font arriving, a zoom).
- **Checks:** `node --experimental-strip-types scripts/check-paginate.ts` ("paginate ok"), `scripts/check-rows.ts` ("rows: ok": renumbering, adding, a missing table, field names) and `scripts/check-footer.ts` ("footer: ok").

## 4. The PDF

1. **`print.ts`** writes a print page: the same paper, and the same plan laid onto real 210 × 297 mm sheets with zero margins. It goes into a work folder, with the page's CSP set by New Dawn.
2. **`newdawn-pdf <in.html> <out.pdf>`** (`src-tauri/helpers/pdf.swift`, built by `build.rs`, bundled):
   - it loads the page in an off-screen `WKWebView`, which may open file URLs only;
   - it waits for `window.__ndReady` (fonts and pictures in);
   - it prints with WebKit's `NSPrintOperation` to a file, at A4 (595.28 × 841.89 pt);
   - it prints `ok <pages>`.
3. **`modules/meetings/minutes.rs`** runs the helper through `kernel/export/pdf.rs`, which takes no AI queue turn. It saves the PDF to `library/exports/<yyyy-mm-dd> <title>.pdf` (never over an existing file), records a `document_export` row and removes the work folder (`exports/.print/<id>`).

The route was chosen in the M1 spike: exact A4, vector text that can be selected and searched, fonts embedded, no blank pages, identical over 5 runs, 10 pages in about 0.5 s. Two routes were not taken: `WKWebView.createPDF` per sheet joined with PDFKit (it had to be scaled to A4), and Chrome's `printToPDF` (it needs Chrome).

## 5. Mail

**Email…** on the Summary tab:
- opens a Mail draft with the executive summary;
- attaches the newest PDF made since the minutes last changed (an older one isn't attached);
- uses the subject "[Entity] Title — date".

## 6. Not built

- Templates per meeting type: there is one minutes layout, styled by the brand.
- Co-editing.
- Other document types (dossiers and briefs will reuse the paper and the helper).
