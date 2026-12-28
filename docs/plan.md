# Plan v6 — One library: tags, brands, HTML minutes (built as 0.13.0)

_2026-12-26 · **decisions taken the same day (§11)** · the schema sketch in §7 is superseded by the reviewed migrations `0045_tags_brands.sql`, `0046_meeting_person.sql` · detailed per-release plans: `docs/plan-v6-releases.md` · replaces the workspace model (D-001's tenants, D-028/D-040's DOCX templates) · new decisions D-097–D-101 · supersedes `docs/plan-calendar.md`'s "account → workspace" (it becomes "account → tag")_

> **Renamed before release (D-102, 2026-12-27):** what this plan calls a *tag* shipped as an **entity** (table `entity`, Settings → Entities), and N1b removed every workspace slug from the code. The plan keeps its original words.

**The ask (2026-12-26):** New Dawn is one person's work app; splitting companies and projects into workspaces restricts how it's used and makes everything complicated. Remove workspaces entirely — nothing maps to a workspace any more. Replace per-workspace DOCX templates with **Brands** managed like email signatures (several brands: logo, colours, footer, fonts…). The **minutes** become an **editable HTML document, page by page on A4**, with a **brand chosen per minutes**, and that brand follows a **tag on the meeting** that says what company/project it's about. PDF comes from the HTML. **The upgrade migrates the production data — no fresh start.**

---

## 1. Where we start (measured 2026-12-26)

**Workspaces reach everything.**
- **Storage:** `registry.db` holds the workspace rows and the app's settings. Each workspace is `workspaces/<slug>/` with:
  - `workspace.db`, with 108 tables after 44 migrations;
  - `recordings/`, `exports/` and `files/`;
  - `brand/`, which holds `tokens.json`, the logos, `templates/meeting-minutes/<type>.docx` and `agents/*.md`.
- **Commands:** 362 of the 425 Tauri commands take a `slug`. There are about 380 `hub.pool(slug)` calls.
- **UI bridge:** 41 of 52 bridge files are slug-scoped, with about 298 functions and 159 query keys.
- **UI files:** 151 of 213 TS/TSX files mention `slug`, 2,779 times in all.
- **Shell:** the sidebar's workspace switcher, ⌘1–9 to switch workspace, the `/workspace` page with 8 tabs, the `/setup` tenant wizard, the Settings "Workspaces" tab, and the Workspace menu.
- **Recording:** the Start dialog has a workspace picker and switches the current workspace.
- **Background jobs that loop over every workspace:** Today, the lessons sweep, project automations, workflow ticks, embeddings, the speaker scan, storage and retention, the API key lookup, and backup.
- **Search, Tasks and ⌘K** are limited to the current workspace.

**Brands are files per workspace, and documents use little of them.**
- `tokens.json` v2 holds name, logo (primary plus a generated white `on_dark`), slogans EN/VI, colours, font names, and leftover radius/button fields.
- Documents use only:
  - the primary colour, turned into a 6-tint palette;
  - the two font names, which are never embedded (`files` is ignored);
  - the logo;
  - the slogans.
- **There is no footer field.** The DOCX footer is hard-coded as `{{workspace_name}}` plus "Page X / Y".
- The owner's title is stored per workspace in the registry (`owner_title`).

**Minutes are DOCX.**
- The engine is a home-made template filler (`kernel/export/docx.rs`, using `zip` and `quick-xml`). It fills a base DOCX that was derived from the Contoso template; `rebrand.rs` regex-swaps its colours, fonts and logo.
- One `.docx` exists per meeting type.
- PDF is made by driving Word, else LibreOffice, else Pages.
- Exports go to `<ws>/exports/`.
- The Mail draft attaches the DOCX, not the PDF.
- The data rendered is `model::minutes()` built from `SummaryDoc`:
  - facts: title, date/time, type, reference `BB-DDMMYYYY-NN`, minute-taker;
  - sections: summary, next focus, attendees grouped by organisation, discussion, decisions, actions, open issues;
  - bilingual EN/VI labels.

**Meeting types** carry only name, language and is-default in practice; the structure and email columns are never read. Each type points to a DOCX.

**Already in place to build on:**
- **TipTap 3**, used in CRM and Projects through `src/kernel/editor/Editor.tsx`, saving JSON.
- A print path: `print_window`, which opens the Mac print sheet → Save as PDF, used by PM pages.
- `objc2` for WKWebView access.
- The Swift-helper pattern (`translate.swift`, built by `build.rs`).

**The upgrade's hard spots** (from the schema survey):
- **CRM metadata:** `object_meta`/`field_meta` have different random ids in every workspace but the same unique names. Views, filters, sorts and timeline rows point at those ids.
- **Custom CRM objects and fields:** run-time DDL, so table and column sets differ between workspace DBs.
- **One-per-workspace rows:**
  - `workspace_member`, which many owner columns point at;
  - the default meeting type and the default CRM agent;
  - the `setting` keys;
  - `pm_home_widget` and `pm_navigation`.
- **Natural-key clashes:**
  - `pm_project.identifier` (two "WEB" projects);
  - `vocabulary.term`;
  - `email_item.message_id`, `message.message_id`, `message_thread.key`;
  - `blocklist.handle`;
  - `pm_quick_link.url`.
- **The full-text indexes** (`fts_rowid` is per DB), and **absolute paths** in four columns and inside rich-text JSON (`asset://…`).
- **Downgrades:** sqlx refuses a DB that has a migration it doesn't know.

---

## 2. The new model in one page

| Before | After |
|---|---|
| Workspaces (one DB each), a current workspace, a switcher | **One library** (`library.db`): everything in one place, searched together |
| A workspace as the "which company is this" answer | **Tags**: coloured labels ("Contoso", "Majoris", "Personal"), each attached to a brand. **A meeting has one tag.** Projects carry one too; **people show the tags of the meetings they're in**. Filter lists by tag; Today shows everything |
| A brand pack per workspace (files) | **Brands**, app-wide like email signatures: several, one default; logo, colours, fonts, header, footer, your name and title as it appears on documents |
| A meeting in a workspace | A meeting with **one tag**; the tag's **brand** is the minutes' brand (changeable per minutes) |
| Meeting types per workspace, each pointing at a DOCX | **Meeting types**, app-wide: name, language (and later the summary's structure) — no template |
| DOCX minutes (filled template), PDF via Word/LibreOffice/Pages | **Minutes document**: an editable A4 page canvas (TipTap) in the meeting, with a **Brand** picker; **PDF** made by New Dawn itself (WebKit, through a small helper); the email draft attaches the **PDF** |
| Your title per workspace | Your title **per brand** (its signature) |

**What a tag is (D-097):**
- A name and a colour (from an 8-colour tag palette in `tokens.css`, dots only).
- **Its brand**, required: a new tag starts with the default brand.
- An optional default **meeting type**.
- **A meeting has exactly one tag (or none).** The tag decides the minutes' brand and the `[Tag]` in the email subject.
- Several tags may share one brand.
- **People** get a read-only **Tags** column: the tags of the meetings they're in (attendee, involved, or a named voice), plus the tag of the workspace they came from.

Tags replace workspaces as the answer to "what is this about". They don't fence data in; they filter it.

**What a brand is (D-098):** the document's identity, made once and reused:
- name;
- logo (colour and white versions);
- colours: primary (the rest derived) and text;
- fonts: heading and body, picked from bundled document fonts or uploaded;
- header: logo position plus up to two lines, e.g. the slogans;
- footer: a small rich-text block, as in an email signature (organisation, address, website, phone, registration) plus page numbering;
- the signature: your name and title "for this brand";
- document labels: English, Tiếng Việt, or bilingual EN · VI as today;
- the minutes reference prefix (the "BB" in `BB-DDMMYYYY-NN`);
- default classification ("Internal").

---

## 3. What you will see

### 3.1 The shell
- **The sidebar loses its workspace switcher.** The top of the sidebar is New Dawn itself; the modules stay (Today · Meetings · Live · Tasks · Email · Projects · CRM).
- **⌘1–9 go back to the modules.** The Workspace menu and the tenant wizard are removed.
- **⌘K and the toolbar search** search the whole library. The result rows carry their tag chips.

### 3.2 Settings (the Settings window gains what the Workspace page held)
- **General:**
  - your name;
  - *Everyone involved attends*;
  - summary language;
  - "Your title" moves to each brand's signature.
- **Tags:** a list (name, colour, brand, default meeting type) with add, rename, merge two tags, and archive.
- **Brands:** the new editor (§3.5).
- **Meeting types:** app-wide; name, language, default.
- **People**, **Vocabulary**, **Agents** (the guides, one per agent) and **Accounts** (Mail; later the calendars) move here as panes.
- **CRM** and **Projects** data-model settings stay in those modules' own settings rails, now app-wide. **Modules** (Projects and CRM on/off) is app-wide.

### 3.3 Meetings
- **Every meeting shows its tag** as a chip (dot plus name) in the header and in the list. Click it to pick another tag or none.
- **The meetings list** gets a Tag filter: the URL's `?tag=`, several selectable, plus "No tag". Today shows all.
- **New recording and Import audio:** the workspace picker becomes **Tag**. The last-used tag is preselected, and so is the tag's default meeting type.
- **Calendar plan (when it comes):** each account maps to a tag, not to a workspace.

### 3.4 Minutes (the Minutes tab, rebuilt)

```
┌ Minutes ───────────────────────────────────────────────────────────────┐
│ Brand [● Contoso Fintech Hub ▾] Labels [EN · VI ▾]  [Regenerate…] [Export PDF] [Email…] │
│ ┌──────────── A4 page 1 ─────────────┐ ┌──────────── A4 page 2 ────────┐ │
│ │ [logo]      slogan EN / slogan VI   │ │ [logo]                         │ │
│ │ MEETING MINUTES · BIÊN BẢN HỌP      │ │ 3. Discussion …                │ │
│ │ Weekly partner sync                 │ │ …                               │ │
│ │ ┌ Date │ Venue │ Type │ Chair … ┐   │ │ 4. Decisions  ┌QĐ-01│…┐        │ │
│ │ 1. Summary  (editable text)        │ │ 5. Actions     ┌CV-01│…┐        │ │
│ │ 2. Attendees ┌Org│Name│Title┐      │ │                                 │ │
│ │ ─────────── footer · Page 1 / 3 ── │ │ ──────── footer · Page 2 / 3 ── │ │
│ └─────────────────────────────────────┘ └─────────────────────────────────┘ │
└────────────────────────────────────────────────────────────────────────┘
```

- **The canvas is the document.** Pages are A4, 210 × 297 mm at zoom 100 %. The pages show side by side when the panel is wide, and one under the other when it's narrow. A zoom control offers Fit, 75 %, 100 % and 125 %.
- **Edit in place.** Text, headings, lists, tables (add or remove rows), and the facts table (venue, chair, classification…) are all editable. Changes save as you type. "Edited" shows on the tab.
- **Page breaks are computed live.** A block that no longer fits moves to the next page. A table continues on the next page with its header row repeated. You can also force a break ("Page break" in the `/` menu).
- **Brand picker.** It defaults to the meeting tag's brand, else the default brand. Changing it restyles the document at once (logo, colours, fonts, header, footer, labels). It is kept on the minutes only; the tag's brand is changed in Settings → Tags.
- **Regenerate from the summary.** It writes the minutes again from the current summary. Your edits are kept as a version you can restore.
- **Export PDF** writes `<date> <title>.pdf` (Reveal, Open). The PDF matches the canvas page for page, with vector text and embedded fonts.
- **Email…** opens the Mail draft with the **PDF attached** and the email body as today.
- **The output is PDF only** (owner's decision). There is no DOCX export, no print sheet and no rich-text copy. The canvas is the rich-text editor for any change.
- **Earlier DOCX/PDF exports** of a meeting stay listed under "Earlier files" (Open, Reveal).

### 3.5 Brands (Settings → Brands, like Gmail's signatures)
- **The list** on the left shows each brand with its logo thumbnail and name, and a "Default" badge. Actions: New brand, Duplicate, Delete (two-step).
- **The editor** on the right is grouped like System Settings, with a **live A4 preview** of page 1 of a sample minutes beside it:
  - **Identity**
    - Name.
    - Organisation (used in the footer and the email subject when there's no tag).
    - Reference prefix.
  - **Logo**
    - The logo itself.
    - The white version, generated automatically and replaceable.
    - Position: left, centre or right.
    - Size.
  - **Colours**
    - Primary; the palette is derived and shown as swatches.
    - Text.
    - Optional accent.
  - **Fonts**
    - Heading and body, picked from the bundled document fonts. All are OFL, all cover Vietnamese: Be Vietnam Pro, Inter, Noto Sans, Noto Serif, IBM Plex Sans, IBM Plex Serif, Source Serif 4, Playfair Display, plus DM Sans.
    - Or "Add a font file…" (TTF, OTF or WOFF2, stored with the brand).
  - **Header**: line 1 and line 2 (the slogans; Translate EN→VI stays).
  - **Footer**: a small rich-text editor (bold, links, two columns), with placeholders {organisation}, {page}, {pages}, {date}.
  - **Signature**: "Prepared by" name (defaults to yours) and your title for this brand.
  - **Document**
    - Labels: EN, VI, or EN · VI.
    - Default classification.
    - Sections shown: transcript appendix, signature blocks, circulation.

---

## 4. The minutes engine (D-099)

**4.1 Model.** New table `minutes`:
- `meeting_id` (the key);
- `brand_id`;
- `labels` (`en`, `vi` or `en_vi`);
- `doc_json`: TipTap/ProseMirror JSON;
- `source`: `generated` or `edited`;
- `summary_at`: the summary it was built from;
- `created_at`, `updated_at`.

Earlier versions go in `minutes_version` (meeting_id, doc_json, saved_at, reason: regenerated or brand changed), keeping the last 10.

**4.2 Generation** (`modules/meetings/minutes_doc.rs`): `SummaryDoc` → TipTap JSON, the HTML successor of `model::minutes()`.
- **Standard nodes:**
  - headings;
  - paragraphs with marks: bold, italic, link;
  - bullet and ordered lists;
  - tables (TipTap's `table`, already installed).
- **Minutes nodes** (TipTap extensions in `src/modules/meetings/minutes/nodes/`):
  - `docTitle` (eyebrow plus title);
  - `factsTable`: date and time, venue, type, chair, minute-taker, reference, classification. `[ ]` marks fields the AI can't know (chair, venue), as today;
  - `attendeesTable`, grouped by organisation;
  - `decisionsTable` (QĐ-nn), `actionsTable` (CV-nn: item, owner, due, status) and `issuesTable` — numbered automatically;
  - `signatureBlock` (prepared by / approved by);
  - `pageBreak`.
- **Labels** come from a small Rust table of EN/VI label pairs. The bilingual labels already exist in the DOCX and are lifted from it.

**4.3 The canvas** (`MinutesCanvas.tsx`):
- **The editor:** the existing `kernel/editor` TipTap, with the minutes nodes.
- **Brand styling** goes on the canvas element only: CSS custom properties on the `.minutesDoc` root, and `@font-face` for the brand's fonts. Nothing reaches `:root` or the UI. This amends D-033's "no CSS variable is ever set from a pack" to "…except on the document canvas, which is the document".
- **Fonts** load from bundled woff2 files (Fontsource packages, bundled offline) and from the brand's own files through the asset protocol. The CSP's `font-src` gains the asset origin.
- **Pagination**: `minutes/paginate.ts`, one module shared by the canvas and the print page.
  - The canvas measures top-level blocks and table rows, then uses ProseMirror **widget decorations** to push the first block that crosses a page's content bottom down to the next sheet.
  - The sheets, with the header and the footer "Page n / N", are drawn as positioned layers behind and around the flow.
  - Breaks fall between blocks and between table rows; the header row is repeated as a decoration.
  - Re-run on edit, debounced to about 100 ms, and on brand or zoom change.
  - A paragraph taller than a page (very rare in minutes) may cross a page in the editor; the print layout splits it by lines.

**4.4 PDF (`newdawn-pdf` helper):**
- **The print page.** `paginate.ts` also renders a static **print page**: real 210 × 297 mm sheet boxes, each holding its header, its slice of content and its footer, with `@page { size: A4; margin: 0 }` and `break-after: page`.
- **Why sheets.** WebKit has no `@page` margin boxes (running headers and footers), so New Dawn lays the sheets out itself. That also guarantees the PDF matches the canvas.
- **The helper.** A Swift helper, `src-tauri/helpers/pdf.swift`, built by `build.rs` like `newdawn-translate`:
  1. loads the print HTML file in an off-screen `WKWebView`;
  2. waits for `document.fonts.ready` and the paginator's "ready" flag;
  3. calls `createPDF` once per sheet (`WKPDFConfiguration.rect` = that sheet);
  4. joins the pages with PDFKit and writes the file.
- **The spike decides between that and two fallbacks:**
  - `NSPrintOperation` → save to PDF;
  - Chrome's `Page.printToPDF` over the notetaker's CDP pipe (Chrome is already required for the notetaker).
- **Output:** vector text, embedded fonts, about 50–150 KB a page. Export is in `kernel/export/pdf.rs`, which replaces the Word/LibreOffice/Pages chain.

**4.5 Email.** `meetings::mail` attaches the latest **PDF**; it makes one first if the minutes changed since. The subject becomes `[<main tag or brand organisation>] Title — date` instead of `[Workspace]`.

**4.6 Retired.**
- `kernel/export/{docx,rebrand}.rs`, `templates/minutes-base.docx`, `scripts/make_minutes_base.py`.
- The meeting-type DOCX templates, the Word/LibreOffice/Pages chain, MinutesPreview (Quick Look), and the Brand panel's "Minutes template" block.
- The `document_template` table is kept but unused; migrations are append-only.
- The old export files stay on disk and in `document_export`.

---

## 5. The upgrade: from workspaces to one library, losslessly (D-100)

**5.1 Principles.**
- **Nothing is deleted or moved.** Old databases, recordings, files and exports stay exactly where they are.
- **The library is a new file** next to them. Files keep their current absolute paths.
- **A downgrade to 0.12.x still opens the untouched workspace DBs.** They will lack anything done after the upgrade.
- **A safety copy is made first.**
- **The owner sees and starts the upgrade.** It isn't silent.
- **Every number is checked.** A report is written.

**5.2 What the owner sees.** First launch of the new version:

> **New Dawn now keeps everything in one library**
> Your 3 workspaces — Contoso, Majoris, Fabrikam — become tags, and their brands become brands. Nothing is deleted: your old data stays where it is, and a safety copy is made first. [Upgrade now] [Quit]

- **During:** a progress list, one row per workspace and step.
- **After:** "Done — 412 meetings, 1,830 people, 96 tasks… moved". This links to the report. If people may be duplicates across your workspaces, the report says so and opens the review.

**5.3 The safety copy.** `backup-before-library/<timestamp>/` in the data folder, and also the backup folder if set:
- `VACUUM INTO` copies of `registry.db` and each `workspace.db`;
- each `brand/` folder (logos, templates, agent guides).

Recordings and files aren't copied, because nothing touches them.

**5.4 Building the library** (`kernel/upgrade/`). It runs on frozen SQL over `ATTACH`ed files, not through the app's modules, so later code changes can't break it.

**Step 1 — the base.**
- `VACUUM INTO library.db.partial` from the **primary workspace**: the current one, else the one with the most meetings.
- `library.db` therefore continues the **workspace migration history** (0001–0044). New migrations 0045+ add `brand`, `tag` (and `tag_id` on meetings and projects), `meeting_person`, `person_origin`, the `origin_workspace` columns and, in 0.13.1, `minutes`. sqlx stays consistent. sqlx stays consistent.

**Step 2 — schema union.**
- For each other workspace W, every custom object or field that the base lacks is created in the base through the record engine's DDL, so the metadata, tables and columns exist.
- Columns that W has and the base doesn't are added.

**Step 3 — id maps for each W:**
- `object_meta`/`field_meta` by (object name, field name) → the base's ids;
- W's `workspace_member` → the base's;
- duplicate defaults (meeting type, CRM agent) → resolved;
- meeting types: the same (name, language) maps to one type.

**Step 4 — copy rows** table by table:
- order: dependencies first;
- inside one transaction, with `foreign_keys = OFF`;
- through the id maps;
- with the clash rules of §5.5.

FTS rows are not copied. The `transcript_segment`/`summary` inserts run their triggers with `fts_rowid` left null, and `search_index` refills itself at open.

**Step 5 — tags.**
- One tag per workspace: its name, a palette colour, and its brand (step 6).
- Each meeting, PM project and dossier project from that workspace gets `tag_id` = that tag.
- Each person from it gets a `person_origin` row with that tag.
- `meeting_person` is filled for every meeting: summary attendees and involved people matched to People by name and alias, as the CRM's calendar matching does, plus named voices.

**Step 6 — brands.**
- Each workspace's `tokens.json` → a `brand` row. Logos are copied to `library/brands/<id>/`.
- Fonts map by name to the bundled set. An unknown font keeps its name and falls back.
- The slogans become header lines 1 and 2. The footer starts as "{organisation} · Page {page} / {pages}", which is today's.
- The owner's title for that workspace becomes the brand's signature title.
- The current workspace's brand becomes the default brand.

**Step 7 — settings.**
- Registry app-wide settings stay in `registry.db`. That file remains the app's settings file, and its `workspace` table is no longer read.
- Per-workspace settings follow §5.5.

**Step 8 — agent guides.**
- The primary workspace's guides become the guides, in `library/agents/`.
- The other workspaces' guides, if different, are kept in `library/legacy/<slug>/agents/` and listed in the report: "Contoso's Summary guide differed — open to compare".

**Step 9 — check.**
- `PRAGMA integrity_check` and `foreign_key_check`.
- Per table: rows in = rows out − merged duplicates, with each difference explained.
- A sample full-text search finds a known transcript phrase from every workspace.
- Every `audio_path`, export and attachment path still exists.
- Then `library.db.partial` → `library.db`, and `registry.db` gets `setting library_upgraded_at`.

**Step 10 — report.** `library/upgrade-report.json` plus the summary screen: per workspace, per table, the clashes and how each was resolved.

If any step fails, the partial file is deleted, the old app data is untouched, and the error is shown. Quitting and reopening retries.

**5.5 Clash rules.**

| What | Rule |
|---|---|
| `object_meta`/`field_meta` (14 standard objects, every workspace) | Map to the base's by names; W's rows aren't copied |
| W's INDEX views, record page layouts, navigation items | Skipped where the base has the same object's; W's other views copied, ids remapped |
| `workspace_member` | W's owner row → the base's; every `*_member_id`/`owner_id`/`assignee_id`/`author_id` remapped |
| Default meeting type, default CRM agent, default PM state per project | The base's stays default; W's become non-default |
| Meeting types with the same name and language | One type; meetings remapped |
| `pm_project.identifier` ("WEB" twice) | The later one gets the next free identifier ("WEB2"); item keys follow (WEB2-14); listed in the report |
| `vocabulary.term` | One row; notes joined |
| `email_item` / `message` / `message_thread` (same email read in two workspaces) | One row; references remapped |
| `blocklist.handle`, `pm_quick_link.url` | One row |
| `pm_home_widget`, `pm_navigation` (fixed keys) | The base's |
| Workspace `setting` keys | `modules`: on if on anywhere; `mail:*`, `agent_model.*`: the base's; `lessons_read.*`: the latest; `board_seeded:*`: the base's |
| People who are the same human in two workspaces | Merged when they share an email (case-insensitive); the merged person keeps both workspaces' tags in its Tags column. Same name and organisation without an email → listed for **review** (Settings → People → Possible duplicates; the people merge that exists already) |
| Companies with the same domain or name | Same as people |
| Voice prints | Follow their person (merged people keep all prints); the owner's prints (`person_id NULL`) from every workspace are kept |
| `api_key` | All keep working; the API's `/workspaces/{slug}/…` paths keep answering for any old slug (aliases to the library) beside new `/api/v1/…` |

**5.6 Rehearsals before release.**
1. **Unit tests on fixtures.** The tests build two or three workspace DBs with the real migrations and `records::prepare`, with:
   - a custom CRM object and fields;
   - two PM projects both keyed "WEB";
   - the same email read in both workspaces;
   - the same person in both;
   - settings;
   - transcripts.

   Then they run the upgrade and assert every rule above.
2. **Dev data.** `cargo test upgrade_dev_data -- --ignored` copies `…newdawn.dev` to a temp folder, upgrades it and prints the report.
3. **A copy of the production data,** with the owner's go: Settings → Backup → Back up now, then the copy goes into the dev eval folder. The upgrade runs on the copy in development, and the owner reviews the report **before** 0.13.0 is published. The installed app and its data are never touched (D-044).

---

## 6. Code: how the slug leaves without breaking 425 commands (D-101)

**6.1 Day one: a shim.**
- `WorkspaceHub` becomes `Library`: one pool, `library.db`.
- `hub.pool(_slug)` ignores the slug and returns the library pool. `hub.workspace(_slug)` returns the library's synthetic "workspace" (folder = data dir).
- Commands keep their `slug` parameter for now, ignored. The UI passes a constant.
- The data upgrade can therefore ship without touching 362 commands and 298 bridge functions. Everything keeps compiling and working on one pool.

**6.2 What changes for real in the first build:**
- **Content that used the workspace name** uses the meeting's main tag or brand organisation instead:
  - minutes `Sender`;
  - the email subject;
  - summary and naming prompts ("for Contoso").
- **The owner's title** (`profile::owner(hub, slug)`, 19 sites) comes from the minutes' brand, else none.
- **Fan-out loops** become single calls:
  - startup, Today, the lessons sweep, automations, workflow ticks, embeddings, the speaker scan, storage, retention and backup;
  - Search, Tasks and ⌘K become library-wide.
- **`Task.workspace_slug`** in the AI queue and **`workspace_slug`** in events are dropped where a meeting id suffices, kept as an ignored field otherwise.
- **The asset scope** gains `$APPDATA/library/**`; `$APPDATA/workspaces/*/…` stays, because the old files stay there.
- **New files** (recordings, exports, attachments) go to `library/recordings|exports|files/`.

**6.3 The mechanical cleanup**, in later builds, one module per commit and compiler-checked:
- remove `slug` from commands → regenerate `bindings.ts` → remove it from the bridge functions and query keys → callers;
- order: meetings, tasks, people/vocabulary, CRM records/views/layouts/navigation, PM (the biggest, 138 commands), workflows, API, inbox/mailbox, the rest;
- 59 test call sites of `hub.create_workspace("Contoso","test")` → `Library::open_temp()`.

---

## 7. New and changed schema (library migrations 0045+, reviewed by `migration-safety`)

```sql
-- 0045_tags_brands (one migration: tag needs brand)
CREATE TABLE brand (id TEXT PRIMARY KEY, name TEXT NOT NULL, organisation TEXT NOT NULL DEFAULT '', is_default INTEGER NOT NULL DEFAULT 0,
  tokens_json TEXT NOT NULL,   -- logo files, colours, fonts, header lines, footer (TipTap JSON), signature, labels, reference prefix, classification
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL);       -- files in library/brands/<id>/
CREATE UNIQUE INDEX brand_default ON brand(is_default) WHERE is_default = 1;
CREATE TABLE tag (id TEXT PRIMARY KEY, name TEXT NOT NULL, color TEXT NOT NULL,      -- color = tag palette token name
  brand_id TEXT NOT NULL REFERENCES brand(id),                                         -- deleting a brand first moves its tags to the default
  meeting_type_id TEXT REFERENCES meeting_type(id) ON DELETE SET NULL,
  archived INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE UNIQUE INDEX tag_name ON tag(name COLLATE NOCASE) WHERE archived = 0;
ALTER TABLE meeting    ADD COLUMN tag_id TEXT REFERENCES tag(id) ON DELETE SET NULL;  -- exactly one tag (or none)
ALTER TABLE project    ADD COLUMN tag_id TEXT REFERENCES tag(id) ON DELETE SET NULL;
CREATE INDEX meeting_tag ON meeting(tag_id);
-- 0046_meeting_person: who is in which meeting (today only names inside summary JSON + named voices)
CREATE TABLE meeting_person (meeting_id TEXT NOT NULL REFERENCES meeting(id) ON DELETE CASCADE,
  person_id TEXT NOT NULL REFERENCES person(id) ON DELETE CASCADE, role TEXT NOT NULL,   -- 'attendee' | 'involved' | 'voice'
  created_at TEXT NOT NULL, PRIMARY KEY (meeting_id, person_id, role));
CREATE INDEX meeting_person_person ON meeting_person(person_id);
CREATE TABLE person_origin (person_id TEXT NOT NULL REFERENCES person(id) ON DELETE CASCADE,
  tag_id TEXT NOT NULL REFERENCES tag(id) ON DELETE CASCADE, PRIMARY KEY (person_id, tag_id));  -- the workspace(s) a person came from
-- 0047_minutes (0.13.1)
CREATE TABLE minutes (meeting_id TEXT PRIMARY KEY REFERENCES meeting(id) ON DELETE CASCADE, brand_id TEXT REFERENCES brand(id) ON DELETE SET NULL,
  labels TEXT NOT NULL DEFAULT 'en_vi', doc_json TEXT NOT NULL, source TEXT NOT NULL DEFAULT 'generated',
  summary_at TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE TABLE minutes_version (id TEXT PRIMARY KEY, meeting_id TEXT NOT NULL REFERENCES meeting(id) ON DELETE CASCADE,
  doc_json TEXT NOT NULL, reason TEXT NOT NULL, saved_at TEXT NOT NULL);
```

Unchanged: every existing table (append-only). `document_template` and the meeting type's `template_id`, `summary_structure_json`, `email_format_json` remain unused.

---

## 8. Rules and documents that change

- **CLAUDE.md:**
  - the intro: one library, tags, brands, HTML minutes;
  - the Stack lines on SQLite ("`registry.db` + one `library.db`") and on minutes/PDF;
  - **Architecture rule 1**: "Everything data goes through `kernel/library.rs`. No module opens a database file", with no fan-out;
  - Design rules: brand values style only the document canvas;
  - the Key files list.
- **The `newdawn-ui-patterns` skill:**
  - the brand schema becomes the `brand` row;
  - the tag chip spec;
  - the canvas;
  - the 8-colour tag palette tokens.
- **New decisions:**
  - D-097 Tags.
  - D-098 Brands.
  - D-099 HTML minutes and PDF.
  - D-100 The library upgrade.
  - D-101 Slug shim then cleanup.
- **Superseded, kept in DECISIONS.md:**
  - D-001's tenants;
  - D-028 and D-040, the templates and MinutesPreview;
  - parts of D-066, whose Accounts pane becomes app-wide.
- **`docs/plan.md`** → `docs/plan-v5.md`; this file becomes `docs/plan.md` once approved.
- **`docs/document-export.md`** is rewritten for HTML minutes.

---

## 9. Phases

| Build | Scope | Done when |
|---|---|---|
| **Spikes** (dev only, ~1 day) | (a) `newdawn-pdf`: 3-page sample with brand fonts → PDF; check exact A4, vector text, embedded fonts, no blank pages; compare with NSPrintOperation and Chrome. (b) Pagination prototype in TipTap on a real 90-minute meeting's minutes. (c) The upgrade on dev data (majoris + contoso) end to end | PDF route chosen; pagination holds; dev upgrade report clean |
| **0.13.0 One library** | The upgrade (§5) with its screen, copy, report and people review. The slug shim (§6.1). Tags (tables, settings pane, chips and filter on Meetings, Today and ⌘K; tags in the Start and Import dialogs). Brands as data (migrated from packs, Settings → Brands with the current fields). Workspace UI removed (switcher, ⌘1–9, menu, wizard, Workspace page → Settings panes). Content uses tag or brand names. **Minutes stay DOCX for this one build**, rendered with the brand chosen from the main tag, so nothing regresses | Rehearsed on the production copy (§5.6.3) and reviewed by the owner |
| **0.13.1 Minutes in HTML** | Minutes model, generation, canvas with live pagination, brand picker, versions, Export PDF (helper), Print, Copy as rich text, Mail draft with the PDF. Brands editor complete (header, footer rich text, fonts bundled and uploaded, signature, labels, live preview). DOCX engine and templates retired | A real meeting's minutes look right in all three label modes and two brands; PDF equals canvas |
| **0.13.2 Clean slate** | The mechanical slug removal (§6.3) module by module; tag filters on Tasks (via the meeting), Projects, People, CRM companies; "Tidy storage" (optional: move old files into `library/`, rewrite paths, journal) | No `slug` left outside the upgrade code; `check` and tests green |
| **Then** | The calendar plan (accounts → tags) | — |

Version numbers: this is the largest structural change since the start, so I suggest **0.13.0** (your rule is patch bumps unless you call it major — your call).

---

## 10. Risks

| Risk | Effect | Answer |
|---|---|---|
| A clash rule the fixtures didn't foresee | Upgrade stops (nothing lost) | Partial file discarded; report says which table; fixed and retried. Rehearsal on the production copy first |
| Same person in two workspaces not merged | Duplicates in People | Exact-email merge automatic; the rest in the review list; the merge tool exists |
| Different agent guides per workspace | One wins | The others kept and listed for you to merge |
| WebKit PDF quirks (blank pages, slicing) | Bad PDF | Spike decides; fallbacks: NSPrintOperation, Chrome `printToPDF` |
| Pagination edge cases (huge table cell, giant paragraph) | A block overflows a page in the editor | Print splits by lines/rows; the editor shows a soft overflow mark |
| Brand fonts not covering Vietnamese | Wrong glyphs | Bundled set is Vietnamese-complete; an uploaded font is checked for "ạ ế ữ" and warned about |
| 2,779 slug mentions | Long refactor | Shim first; cleanup later, mechanical, compiler-checked, no behaviour change |
| Downgrade wanted after upgrading | — | Old data untouched (0.12.10 opens it as before, without later changes) |

## 11. Decisions (the owner, 2026-12-26)

1. **One tag per meeting, attached to a brand.** The tag's brand is the minutes' default; the minutes may pick another.
2. **People carry the tags of the meetings they're in** (a read-only Tags column), plus their origin workspace's tag. Same-email duplicates across workspaces are merged (keeping both tags); the rest are listed for review.
3. **DOCX goes entirely.** The canvas is the rich-text editor; **output is PDF only**.
4. **Labels:** bilingual EN · VI by default, switchable per brand and per minutes.
5. **Version 0.13.0** for the library (then 0.13.1, 0.13.2).
6. **Rehearsal:** still to arrange. Before 0.13.0 is published, a backup copy of the production data is needed to rehearse the upgrade on. Steps are in `docs/plan-v6-releases.md` §0.
7. **Order:** "whatever is fine". Library and tags first (0.13.0), then HTML minutes and brands (0.13.1). Building the HTML minutes against workspace brand packs first would mean building the brand layer twice.

Each release is planned in detail, step by step, in `docs/plan-v6-releases.md` before it starts.
