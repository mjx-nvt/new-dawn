# Plan 0.13.1 — Entity owns its brand; the rest of plan v6 built fully

_2026-12-27 · for the owner to confirm before anything is built. Follows `docs/plan-v6-releases.md` (0.13.0, released) and closes what it left smaller or unbuilt._

**The ask (2026-12-27):**
- "Entity and Brand should be one … brand contains all the brand assets of an entity, so let's merge. Entity is the parent, and the brand should be one of the settings inside the entity, to add brand assets if needed."
- "'Planned but not built, or built smaller' should be built fully."

---

## 1. Decisions to confirm

Each has my recommendation. Say which to change.

| # | Question | Recommendation |
|---|---|---|
| D1 | Can two entities share one brand? | **No.** Each entity has its own brand settings. To reuse a look, its Brand section has **Copy brand from…** (copies the logo, colours, fonts, header, footer and signature). Where two entities share a brand today, each gets its own copy, so nothing changes on paper. |
| D2 | Must every entity have a brand? | **No, it's optional.** A new entity starts with an empty Brand section. Its minutes print in a plain New Dawn look: no logo, Be Vietnam Pro, and the entity's name as the organisation. Filling in the Brand section is enough to use it. |
| D3 | What styles a meeting with no entity, and where does your title come from outside a meeting? | **One entity is your Default** (shown with a "Default" chip, changed in its page). Today's default brand's entity becomes it, which on your data is Fabrikam. Without any entity, the plain look and the title in Settings → General apply. |
| D4 | A brand that no entity uses today (for example a test brand)? | **It becomes an entity of its own**, named after it, so no logo or font file is lost. Archive it if you don't need it. |
| D5 | The Minutes tab's **Brand** picker (another look for one meeting's minutes)? | **Keep it, as "Styled as":** the meeting's entity by default, or any other entity that has a brand, for this meeting only. |
| D6 | Where do you edit? | **Settings → Entities** lists them (dot, name, logo, meetings). **Edit** opens the entity's page in the main window: its settings on the left and the live first page on the right. **Settings → Brands and the Brands page go.** |

---

## 2. What you get

- **One list, Entities.** Each entity holds its name, colour and default meeting type, whether it's your Default, and a **Brand** section: logo, colours (primary, text, **accent**), fonts, header, a **rich-text footer** with page numbers, signature, labels, classification and reference prefix.
- **Entities everywhere:**
  - ⌘K shows a meeting's entity and lets you open an entity;
  - a project's page shows and sets its entity;
  - every entity picker has **New entity…**.
- **Fonts:**
  - eight bundled document fonts that cover Vietnamese;
  - any font you upload or pick from this Mac is checked for Vietnamese letters, and you're told which are missing.
- **Minutes that edit like minutes:**
  - decisions, actions and issues renumber themselves (QĐ-01…, CV-01…);
  - an **Add** button sits under each of those tables;
  - empty `[ ]` fields read "Venue", "Chair"… until filled;
  - a **/** menu inserts a heading, list, table, page break, decision, action or issue.
- **Projects:** work items carry their project's entity: an **Entity** property in every view, grouping by entity, and an **Entity is** filter, in a project and across projects.
- **The upgrade checks free disk space** before it starts.

---

## 3. Work packages, in build order

One commit per package. Each is green on clippy `-D warnings`, the tests, tsc and the localhost check.

**P1. An entity owns its brand (data and backend).** Size M.
- **Migration 0050** (append-only, reviewed by `migration-safety` before it runs): `entity.is_default` with a one-default unique index. The `brand` table stays as each entity's brand settings, one row per entity. Nothing is dropped.
- **At open, once (idempotent, in Rust because files are copied):**
  - each brand no entity uses becomes an entity (D4);
  - a brand shared by several entities is copied for each extra entity, with its folder (D1);
  - the default moves from the brand to its entity (D3).
- **Rules from then on:**
  - creating an entity creates its empty brand (D2);
  - a brand can't be deleted on its own (it goes with its entity's archive);
  - the "set brand" field of an entity goes.
- **Which look a meeting's minutes take:** "Styled as" if set → the meeting's entity → the Default entity → the plain look. Your title in summaries and emails follows the same chain.
- **The upgrade** (from 0.12.x) makes its entity the Default.
- **Tests:**
  - a shared brand becomes two, with files;
  - an unused brand becomes an entity;
  - the default moves;
  - the look chain;
  - the step runs twice without change;
  - a 0.13.0 library and a 0.12.x upgrade both end with one brand per entity.

**P2. The entity page and the panes (UI).** Size L.
- **`/entities?id=`** (replaces `/brands`):
  - **left**, the groups: *Entity* (name, colour, default meeting type, Default, Merge into…, Archive), then *Brand*: Organisation as printed (empty = the name), Logo, Colours, Fonts, Header, Footer, Signature, Document (labels, classification, reference prefix), and **Copy brand from…**;
  - **right**, the live A4 first page.
- **Settings → Entities:** the list, **Add**, **Edit** (opens the page), and ⋯ (Merge into…, Archive). The archived ones are folded below. The Brands pane goes.
- **Welcome:** "Your brand" becomes **"Your entity"**: a name, a logo and a colour. It becomes your Default.
- **Minutes tab:** Brand ▾ becomes **Styled as ▾** (D5).

**P3. Entities everywhere.** Size S.
- ⌘K meeting results carry the entity chip. ⌘K also finds entities ("Contoso" opens its page).
- **The project page header** shows the entity chip, which opens the picker.
- **New entity…** in every picker: type a name, it gets the next free colour and is set at once.

**P4. The Brand section in full.** Size M.
- **Accent colour:** table header rows and the title's rule. Empty = a tint of the primary, which is what prints today.
- **Footer:**
  - left and right blocks, each rich text (bold, italic, link);
  - placeholders as chips: `{organisation}` `{date}` `{page}` `{pages}`;
  - today's plain footers convert as they are, and the page number moves into the right block as "Page {page} / {pages}", so nothing moves on paper;
  - placeholders are filled per sheet, the same in the canvas and the PDF.
- **Fonts:**
  - **added:** Noto Sans, IBM Plex Sans, IBM Plex Serif and Source Serif 4, with Latin, Latin Extended and Vietnamese, 400/600/700 and italic, bundled like today's four (OFL, no download);
  - **kept:** Be Vietnam Pro, Inter, Noto Serif and Playfair Display;
  - any font that fails the Vietnamese test below is left out and named in LAST_BUILD.
- **Vietnamese check:**
  - picking a Mac font or uploading one (TTF, OTF or WOFF2) tests "Tiếng Việt ạ ế ữ ỗ đ";
  - missing letters get a warning naming them and the font they will print in instead;
  - a font that passes says so.

**P5. Minutes that edit like minutes.** Size M.
- **Numbering:** decisions, actions and issues renumber on every edit (QĐ-nn, CV-nn, and the issues' own prefix). Rows added, moved or deleted keep the numbers in order.
- **Adding rows:**
  - **Add a decision / action / issue** under each of those tables;
  - Tab in the last cell adds a row (already works);
  - a missing table is created under its heading.
- **Soft fields:** an empty `[ ]` shows its field's name (Venue, Chair, Reference…) in muted italics. It prints as `[ ]`, as today.
- **The / menu**, at the start of an empty line:
  - Heading 1–3, Bulleted list, Numbered list, Table, Page break;
  - Decision, Action, Issue (each adds a row to its table).
- **Checks:**
  - the renumbering logic in a node script beside `check-paginate.ts`;
  - generation tests for the three label modes;
  - a PDF of edited minutes still matches the canvas.

**P6. Project work items carry their project's entity.** Size M.
- **Entity** in the display properties of List, Board, Spreadsheet, Calendar, Gantt and Timeline (a chip, read from the project, not stored on the item).
- **Group by Entity**, and the filter **Entity is / is not / none**.
- Saved views keep these like any other property.
- **Where:** a project's views, All views, Your work, Archives and Analytics' breakdowns.

**P7. The upgrade checks free space.** Size S.
- Before the safety copy it needs about (the databases × 3 + the brand folder) free. If that's short, it stops with: "Not enough free space: the upgrade needs about N MB; M MB are free." Nothing changes.
- **Test:** a stubbed low-space volume refuses, with that message.

**P8. Documents.** Size S.
- **CLAUDE.md:** the intro ("each entity holds its brand") and the design rule on brands.
- **D-103:** Entity owns its brand; it supersedes D-098's separate list and D-097's "attached brand".
- **Updated:** `docs/document-export.md`, the UI skill, LAST_BUILD and the version (0.13.1).

---

## 4. Acceptance — 0.13.1

**Automated**
- [ ] clippy, all tests (with P1's, P5's and P7's), tsc, localhost and paginate checks, and the renumbering check.
- [ ] `migration-safety` on 0050; `architect-reviewer` on the release diff, with its must-fix items fixed.

**Your data, on copies (nothing written to your backup folder, fixed in be89549)**
- [ ] Your production backup, upgraded the 0.12.10 way: one entity "Fabrikam" that is the Default, with its brand, and every table's rows equal.
- [ ] A library made by 0.13.0 (the dev data, which is what you'll have if you've installed 0.13.0) through 0050: one brand per entity, the default kept, no file lost.
- [ ] **The dev app opened on the upgraded production copy** (left open in 0.13.0): every meeting opens with its transcript, summary, voices, minutes and earlier exports; CRM views and search work.

**In the dev app**
- [ ] A fresh install (empty data folder): no upgrade screen; Welcome's "Your entity" makes the Default.
- [ ] The entity page:
  - edits restyle the live page;
  - Copy brand from… works;
  - the accent shows on table headers;
  - the footer shows "Page 2 / 5" on the second of five sheets, in the canvas and the PDF.
- [ ] Each of the eight fonts prints a Vietnamese line in the PDF; an uploaded Latin-only font warns.
- [ ] Minutes:
  - adding a decision by button and by "/" renumbers;
  - soft fields read as names;
  - the PDF equals the canvas.
- [ ] Projects: the Entity property, group and filter, in a project and in All views.
- [ ] ⌘K shows entities. A project's header sets its entity. "New entity…" from a picker works.
- [ ] Light, dark and Reduce Transparency, if the window capture works. If it doesn't, I'll say so again.

**For you, after the release:** Email… with the PDF, the notetaker into an entity, and two entities' brands on real meetings.

**If you've already installed 0.13.0:** updating converts it at the first launch (0050 and P1's step). This is lossless and rehearsed on the dev data first.
