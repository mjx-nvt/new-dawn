# Plan v6 — release by release (0.13.0 · 0.13.1 · 0.13.2)

_2026-12-26 · the detailed build plan behind `docs/plan.md` (plan v6) (the what and why, with the owner's decisions in §11). Each release is a list of work packages in build order. Each package has its goal, what changes (files), the details that matter, its tests, and when it is done. Nothing is published before its release's acceptance list passes; 0.13.0 also needs the rehearsal on a copy of the production data (§0)._

> **Renamed before release (D-102, 2026-12-27):** what this plan calls a *tag* shipped as an **entity** (table `entity`, Settings → Entities), and N1b removed every workspace slug from the code. The plan keeps its original words.

---

## 0. Before and around every release

**0.1 The rehearsal copy (needed before 0.13.0 is published; not before work starts)**
1. In your installed New Dawn: **Settings → Backup**. Choose a folder (for example `Desktop/NewDawn-copy`) and click **Back up now**. That writes `registry.db`, every `workspace.db` and each workspace's `brand/` folder. Recordings and files aren't included and aren't needed.
2. Tell me the folder.
3. I copy it into the development data's `eval/rehearsal/` and run the upgrade on that copy. I never open your live data folder, and the installed app is never touched (D-044).
4. You read the upgrade report (counts, clashes, people to review) and say go. Only then is 0.13.0 published. You update your installed app yourself, and the upgrade runs on your real data with its own safety copy.

**0.2 How the work is done**
- All work is on `dev-own-data`, **one commit per work package**, each one compiling with its tests green (`cargo clippy -D warnings`, `cargo test`, `pnpm tsc --noEmit`, the localhost check).
- New migrations are reviewed by the `migration-safety` agent before they first run. The `architect-reviewer` agent reviews each release's diff before its release commit.
- Version bumps, tag and publish happen only at the end of a release (release flow as usual).
- There's no TypeScript test runner in the project, and none is added. UI work is checked with `tsc`, the dev app (light, dark, Reduce Transparency) and the manual script in each release's acceptance list.
- Progress is reported per work package: what's done, what's next, anything I need from you.

**0.3 Sizes.** S ≈ a short session, M ≈ a working session, L ≈ several sessions. They're rough, to show the shape of the work, not a schedule.

**0.4 What the rehearsal copy showed (2026-12-26).**
- The backup at `~/Documents/New Dawn Backup/New Dawn 2026-12-26` is complete and intact:
  - `registry.db`;
  - one workspace, **Fabrikam** (`workspace.db` at migration 0044, `integrity_check` ok), holding 10 meetings, 14 people, 23 tasks and 5 companies, with no PM projects and no custom CRM objects;
  - its brand ("Default": the Fabrikam logo, #253C48, Palatino/Arial, the slogans) and two meeting-type DOCX templates.
- The copy's own settings record a successful backup 4 minutes earlier, with no error.
- **The backup works.** What looks like a failure:
  - "Back up now" gives no confirmation; only the Last backup time changes;
  - the backup is small (8 MB) because recordings and exports aren't included;
  - backup errors are never written to the log.

  Fix: package **O** below.
- **Simplifications that follow (2026-12-26):**
  - **One brand in 0.13.0.** Your current brand pack stays exactly as it is (the Brand pane moves to Settings). A `brand` row mirrors it, so tags have a brand to point to. **Several brands arrive with 0.13.1**, where brand rows become the source and DOCX goes. **G (the DOCX bridge) is dropped**, and F shrinks to the mirror row plus the moved pane.
  - **No `origin_workspace` columns.** With one workspace, the tag carries the origin: meetings, projects, and people through `person_origin`.
  - **No "Possible duplicates" review in 0.13.0.** There are no cross-workspace duplicates; the existing people merge stays.
  - **The old database is never migrated.** The upgrade copies it through a read-only connection (`VACUUM INTO`), and only the copy gets 0045+, so 0.12.x can still open the original.
  - **Your title** (the workspace's `owner_title`) becomes an app setting in 0.13.0 (Settings → General). It moves into each brand's signature in 0.13.1.
- **Production has one workspace**, so the several-workspace merge (A6–A8's clash machinery) never runs on the owner's data. **0.13.0 builds the one-workspace upgrade completely.** If a Mac has several workspaces (only the development data does), the current one becomes the library and the others stay untouched in their folders, listed in the report ("not imported"). Merging them is built only if ever needed. This removes the riskiest part of A.

**0.5 One release (the owner, 2026-12-26): "implement all the planned releases at once."**

0.13.0, 0.13.1 and 0.13.2 are built together and published as **one 0.13.0**. The stop-gaps that only existed to let 0.13.0 ship before the HTML minutes are dropped:
- the single brand mirror (§0.4) becomes real brands at once: the upgrade turns the brand pack into a `brand` row with its files in `library/brands/<id>/`;
- "minutes stay DOCX for one release" goes: DOCX is retired in the same release.

Build order, one commit per package:

| Step | Package | Plan reference |
|---|---|---|
| 1 | One pool instead of fan-outs | D |
| 2 | Tags (and `meeting_person` kept up to date) | E |
| 3 | Backup that says what it did | O |
| 4 | PDF and pagination spikes | M1 |
| 5 | Brands as data: the upgrade converts the pack; Brands pane | M2 + F |
| 6 | Minutes model and generation | M3 |
| 7 | Minutes nodes | M4 |
| 8 | Canvas and pagination | M5 |
| 9 | Print page, helper, export | M6 |
| 10 | Email with the PDF | M7 |
| 11 | DOCX retired | M8 |
| 12 | Words that said "workspace" | H |
| 13 | People: Tags column | I |
| 14 | Workspace UI goes | J |
| 15 | API compatibility | K |
| 16 | The slug leaves | N1 |
| 17 | Tags on more lists | N2 |
| 18 | Tidy storage | N3 |
| 19 | Remove old workspace data | N4 |
| 20 | Documents | L + M9 + N5 |

Then all three acceptance lists (§1.3, §2.3, §3.2), the architect review, and the owner's go before publishing.

**0.6 The four "missing" recordings (2026-12-26).** They were never deleted. On 22 Dec at 10:00:42 they were moved by a Finder drag into the project folder (`test recording/` and `recording.m4a`, git-excluded), when recordings were being gathered for the speakers tests; that's why every source folder gained a `.DS_Store` at that second. With the owner's go they were copied back (byte-identical) into their meetings' folders; all 10 production meetings find their recordings again. No app code was involved.

---

## 1. Release 0.13.0 — One library

**1.1 What you get.**
- **The upgrade.** On the first launch, an upgrade screen turns your workspaces into one library. It makes a safety copy first, then shows a report.
- **No workspaces in the UI:**
  - no switcher;
  - ⌘1–9 open the modules;
  - the Workspace menu, the tenant wizard and the Workspace page are gone; their parts become Settings panes;
  - search, Tasks and ⌘K cover everything.
- **Tags:**
  - one per meeting, each attached to a brand;
  - on the meeting page, the meetings list (with a filter), Today, ⌘K, and the New recording and Import dialogs;
  - also on PM projects and dossier projects.
- **People:** a read-only **Tags** column in CRM → People, and a **Possible duplicates** review.
- **Brands** become app-wide data in **Settings → Brands**, with the fields documents use today plus each brand's signature: your name and title.
- **Minutes stay DOCX in this release.** They take the meeting tag's brand, so nothing you use today regresses.

**1.2 Not in 0.13.0:**
- HTML minutes and the full brand editor (0.13.1);
- removing the `slug` plumbing (0.13.2);
- tag filters on Tasks, CRM companies and the rest (0.13.2);
- moving old files (never automatically).

### Work packages, in build order

**A. The upgrade engine** (`src-tauri/src/kernel/upgrade/`). Pure Rust, no UI; most of the release's risk lives here, so it comes first. Size L.

| # | Step | Details | Tests |
|---|---|---|---|
| A1 | **Table rules** (`rules.rs`) | One entry per table of the final workspace schema (108) and per known custom-object pattern. Each says: copy as is · copy with these column maps (`workspace_member` ids, `object_meta`/`field_meta` ids, `meeting_type` id, person id after a merge) · skip (rebuilt or seeded: `search_index`, FTS shadow tables, the 14 standard `object_meta` rows and their `field_meta`) · dedupe by key, keeping the first and mapping later ids onto it (`message.message_id`, `email_item.message_id`, `message_thread.key`, `blocklist.handle`, `pm_quick_link.url`, `vocabulary.term`) · rename on clash (`pm_project.identifier`) · keep the base's only (`pm_home_widget`, `pm_navigation`, workspace `setting` per key rule). Tables are ordered so parents come before children | **Completeness:** every table in a freshly migrated DB has exactly one rule, so a table added later can't be forgotten |
| A2 | **Fixtures** (tests only) | Build 2–3 workspace DBs with the real migrations and `records::prepare`, filled with: meetings with transcripts, summaries, speakers and voice prints; people, one person in both workspaces with the same email and one with the same name but no email; a custom CRM object with its own fields and a custom field on `person`; views, filters and sorts on standard objects; two PM projects both keyed `WEB` with items, comments, cycles and attachments; the same email read in both; vocabulary overlaps; settings in both; workflows with runs; API keys | Used by every test below |
| A3 | **Detection and safety copy** (`detect.rs`, `copy.rs`) | Upgrade needed = `registry.workspace` has rows and there is no `library.db` and no `setting library_upgraded_at`. Safety copy to `backup-before-library/<stamp>/`: `VACUUM INTO` of `registry.db` and each `workspace.db`, and a copy of each `brand/` folder. Repeat it into the backup folder if one is set. Check free disk space first (sum of DB sizes × 3); stop with a clear message if short | The copy opens; a too-small-disk stub refuses with the message |
| A4 | **Base and history** | Base = `current_workspace`, else the most meetings. `VACUUM INTO library.db.partial`. Then the library migrations 0045–0046 run on it (§A5); the history 0001–0044 is the base's own | `library.db.partial` passes `integrity_check`; sqlx sees 0001–0047 applied |
| A5 | **New migrations** (`migrations/workspace/0045_tags_brands.sql`, `0046_meeting_person.sql`; reviewed 2026-12-26: timestamps with defaults, `idx_` names, `pm_project` takes its project's tag) | As in plan-v6 §7. They stay in the workspace set, which is now the library's. **Reviewed by `migration-safety` before first run** | Migrate an empty and a full fixture; FKs hold |
| A6 | **Schema union** | For each other workspace W (`ATTACH … AS w`): W's custom objects and fields missing from the base are created through `records::ddl` (metadata, table and columns), so the record engine knows them. Columns present in W's standard tables but missing in the base are added. A custom object with the same name in both is treated as one object: union of fields; type conflicts reported, W's value kept as text | A custom object only in W ends up with all its rows queryable by the record engine |
| A7 | **Id maps** | `object_meta` by `name_singular`; `field_meta` by (object, name); `workspace_member` W → base; `meeting_type` by (name, language), else copied as non-default; `crm_agent` default → non-default; person ids after the email merge (A9) | Map tests per kind |
| A8 | **Row copy** | One transaction per W, `PRAGMA foreign_keys = OFF` while copying, then `foreign_key_check` (must be empty) and back on. `INSERT INTO main.t (cols) SELECT mapped cols FROM w.t` in rule order. `transcript_segment` and `summary` go in with `fts_rowid` left null, so their triggers fill `transcript_fts` and `summary_fts`. Rich-text JSON and file paths are copied unchanged: files stay where they are | Row counts per table = base + Σ W − deduped; a transcript phrase from each W is found by full-text search; `WEB` and `WEB2` both open with their items (`WEB2-14`); the shared email exists once, linked to both workspaces' records |
| A9 | **Tags, brands, people** | **Brands:** a `brand` row per workspace from its `tokens.json`. Logos copied into `library/brands/<id>/logo/`. Fonts kept by name. Slogans → header lines. The signature title is the registry's `owner_title` for that workspace. The current workspace's brand is the default. **Tags:** one per workspace (name, the next palette colour, its brand); `meeting.tag_id` and `project.tag_id` (a PM project is its project) filled by origin; `person_origin` rows filled. **People:** persons from different workspaces with the same email (case-insensitive) are merged with `people::merge` (FKs, voice prints and origins follow); same folded name with no email → a `possible_duplicate` list (setting or table, decided in A9) for the review UI. **`meeting_person`:** backfilled for every meeting from summary attendees and involved people (the CRM calendar's name/alias matching) and from named voices. **`origin_workspace`** is set on every row that has the column | Two same-email people → one person with two origins; same name with no email → listed, not merged; each meeting's tag = its workspace |
| A10 | **Settings and guides** | Workspace `setting` merge: `modules` on if on anywhere; `mail:*` and `agent_model.*` the base's; `lessons_read.*` the latest; `board_seeded:*` the base's. Agent guides: the base's `brand/agents/*` → `library/agents/`; others that differ → `library/legacy/<slug>/agents/`, listed in the report | — |
| A11 | **Checks and report** | `integrity_check`; `foreign_key_check`; per-table counts with every difference explained; the full-text sample; every `meeting.audio_path`, `document_export` path and `attachment.full_path` that existed before still exists. Report `library/upgrade-report.json`: per W and per table, the clashes and their resolutions, people merged, people to review, guides that differed, missing files (expected in the rehearsal, where recordings aren't copied) | The report of the fixture upgrade matches the expected JSON |
| A12 | **Commit, failure, retry** | Rename `library.db.partial` → `library.db`, then set `registry` setting `library_upgraded_at`. Any failure deletes the partial file and leaves everything else as it was; the next launch offers the upgrade again. The upgrade can't run twice: library present ⇒ skip | Kill the upgrade halfway (test hook) → no library, old data intact, rerun succeeds |
| A13 | **Dev-data dry run** | `cargo test upgrade_dev_data -- --ignored`: copies `…newdawn.dev` to a temp folder, upgrades it and prints the report | Clean report on majoris + contoso |

**B. The library kernel and the slug shim** (`kernel/library.rs`, `hub.rs`, `registry.rs`, `lib.rs`, `storage.rs`, `backup.rs`, `tauri.conf.json`). Size M.
- **`Library`** opens `library.db` with the same `open_pool` (WAL, foreign keys, migrations) and runs `records::prepare` once.
- **The `WorkspaceHub` API stays as a thin shim for this release:**
  - `pool(_)` returns the library pool;
  - `workspace(_)`, `current_workspace()` and `list()` return one synthetic "library" workspace with `folder_path = <data>/library`;
  - `create_workspace` and `delete_workspace` are removed from use (tests keep a helper).
- **Fresh install** (no workspaces, no library): create `library.db`, migrations 0001–0046, a **Default** brand from the bundled `brands/default`, no tags.
- **Folders:** `library/{recordings,exports,files,brands,agents,legacy}`. New recordings, exports and attachments are written there.
- **Old paths stay valid.** The checks that used to require a workspace's own folder accept `library/…` or any `workspaces/*/…` subfolder of the same kind:
  - `records/files.rs` `path_of`;
  - the export path checks in `meetings/minutes.rs`;
  - the PM attachment folder: `library/files/pm/<item>/`, else the old workspace's.
- **Asset scope:** `$APPDATA/library/**` is added and `$APPDATA/workspaces/*/…` kept (`tauri.conf.json`, debug scope in `lib.rs`).
- **Backup** snapshots `registry.db`, `library.db`, `library/brands` and `library/agents`.
- **Startup gate.** If an upgrade is needed, only the upgrade window opens:
  - no background jobs (lessons, automations, workflows, embeddings, speakers, retention);
  - no API, tray Record disabled.

  After success, startup continues in place.
- **Tests:** the 59 `hub.create_workspace("Contoso","test")` call sites switch to `Library::open_temp()`. This is mechanical and compiler-led.

**C. The upgrade screen** (`src/modules/upgrade/UpgradePage.tsx`; commands `upgrade_status`, `run_upgrade`, `upgrade_report`; event `UpgradeProgress`). Size M.
- **Before:**
  - the title "New Dawn now keeps everything in one library";
  - your workspaces listed as they will become tags (colour dot, name, brand logo);
  - the counts per workspace (meetings, people, projects);
  - "Nothing is deleted. Your old data stays where it is; a safety copy is made first.";
  - buttons **Upgrade now** (primary) and **Quit**.
- **During:** one row per step and workspace (safety copy · Contoso · Majoris · checks) with progress. It can't be cancelled midway; quitting during it is safe (A12).
- **After:**
  - the totals;
  - "Possible duplicates: 7 — review now or later";
  - "Guides that differed: Summary (Majoris) — compare";
  - "Show the full report" (opens the JSON's human view);
  - **Open New Dawn**.
- **Failure:** the message, "Your data is unchanged", **Try again** and **Quit**, plus Reveal the log.

**D. One pool instead of fan-outs.** Size S. These become single calls:
- startup recovery (`lib.rs:701–719`);
- Today (`cockpit.rs`);
- the lessons sweep, project automations, workflow ticks, the embeddings sweep and the background speaker scan;
- the storage report and retention;
- the API key lookup and the API docs;
- `workspace_of` (webhooks), which returns the library.

The Today rows lose `via(slug)` (no switching). Search, Tasks and ⌘K work on everything through the shim.

**E. Tags** (`modules/tags.rs`, `commands/tags.rs`, `src/kernel/bridge/tags.ts`, `src/kernel/shell/TagChip.tsx`, `src/modules/workspace-settings/TagsPanel.tsx`). Size M.
- **Backend:**
  - list (with meeting counts), create, rename, recolour, set brand, set default meeting type, archive/unarchive;
  - **merge** A into B: `tag_id` moves, A is archived;
  - set the tag of a meeting, PM project or dossier project;
  - the meetings list query takes `tags[]` and `none`;
  - `meeting_person` is maintained when attendees, involved people or named voices change. Those code paths are `review.rs` (attendee edits), `speakers.rs` (naming) and `summarise.rs` (new summaries).
- **Tokens:** `--tag-1…8` in `tokens.css`, light and dark, chosen to read as 8 px dots on `--surface`. Recorded in the `newdawn-ui-patterns` skill.
- **`TagChip`** is a neutral `.chip` with a dot and the name; **`TagPicker`** is a menu of tags (dot, name, brand), plus "No tag" and "New tag…".
- **Where tags show:**
  - the meeting header (chip → picker);
  - the meetings list (a Tag column and a Tag filter in the control row, URL `?tag=`);
  - Today's meeting rows;
  - ⌘K meeting results;
  - PM project header and list;
  - dossier project header.
- **New recording and Import audio:** the Workspace field becomes **Tag**. It preselects the last-used tag; picking a tag preselects its default meeting type. The notetaker path passes the tag through `StartRequest.tag_id`.
- **Settings → Tags** pane (System Settings shape): rows show dot, name, brand and N meetings, with a ⋯ menu (Rename, Colour, Brand, Default meeting type, Merge into…, Archive), plus **New tag**. The empty state uses ghost rows.

**F. Brands as data** (`kernel/brand/{tokens,logo}.rs` → brand-row based; `commands/brand.rs`; `BrandPanel.tsx` → `src/modules/workspace-settings/BrandsPanel.tsx`). Size M.
- **Storage:** a brand row plus `library/brands/<id>/` (logos). `tokens_json` keeps the v2 shape, plus `signature {name, title}`, `organisation`, `reference_prefix`, `labels`.
- **The existing logo functions** (upload, white version, `header_png`) work on a brand id.
- **Settings → Brands, 0.13.0 subset:**
  - a list (logo, name, Default);
  - New, Duplicate, Set as default;
  - Delete: two-step, and refused while tags use the brand ("move its 3 tags first");
  - the fields as today: logo, white logo, primary colour, heading and body font names, slogans EN/VI with Translate;
  - **plus** Organisation, Signature name and title, and Reference prefix.
- **`BrandChanged`** carries the brand id.
- The workspace badge goes. The sidebar's top shows New Dawn itself.

**G. DOCX bridge for one release** (`modules/meetings/template.rs`, `minutes.rs`, `kernel/export/model.rs`). Size S.
- **Which template a meeting's minutes use:**
  1. the brand's origin workspace's per-type template, at its old path (files didn't move), matched through the meeting type map;
  2. else that workspace's default type template;
  3. else a template generated for the brand: `rebrand` of `minutes-base.docx` into `library/brands/<id>/minutes.docx`.
- **Brand order:** the meeting's tag's brand, else the default brand.
- `Sender.workspace` → the brand's organisation (or name); `minute_taker` → the brand signature.
- Exports go to `library/exports/`.
- Meeting types: the panel keeps "Open in Word" and "Update from brand" for this release, with the brand chosen explicitly.
- The whole bridge is deleted in 0.13.1.

**H. Words that said "workspace"** (`meetings/email.rs`, `summary.rs`, `summarise.rs`, `review.rs`, `corrections.rs`, `profile.rs`). Size S.
- The email subject becomes `[<tag name>] Title — date`, else `[<brand organisation>]`, else no prefix.
- Summary and naming prompts say "a meeting about <tag name> (<brand organisation>)" where they said "in workspace X".
- `profile::owner(hub, slug)` (19 sites) → `profile::owner_for(brand)`: name from settings, title from the brand's signature.

**I. People: Tags column and duplicates** (`modules/people.rs`, `kernel/records/standard.rs`, the CRM person view, `src/modules/workspace-settings/PeoplePanel.tsx`). Size M.
- **A new standard field `tags` on `person`:**
  - type `Array`, system, read-only, holding tag ids;
  - rendered as `TagChip`s by a small custom cell for this field;
  - added by a `records::prepare` step, so every library gets it.
- **`people::refresh_tags(pool, person_ids)`** sets it to the distinct tags of the person's meetings (through `meeting_person`) ∪ their `person_origin`. It runs:
  - after the triggers of E;
  - when a meeting's tag changes;
  - after a merge;
  - in full once after the upgrade, and nightly as a consistency sweep.
- **The CRM People view gets the column** (the INDEX view of `person` gains a `view_field` for `tags`). Filter: "Tags contains".
- **Settings → People → Possible duplicates:** pairs with their tags, meetings and emails; **Merge** (existing `people::merge`, keeping the most-used person) or **Not the same** (remembered). A badge shows on the pane while any remain.

**J. The workspace UI goes** (`Sidebar.tsx`, `WorkspaceSwitcher.tsx`, `WorkspaceRail.tsx`, `useWorkspaceShortcuts.ts`, `AppLayout.tsx`, `Toolbar.tsx`, `CommandMenu.tsx`, `router.tsx`, `menu.rs`, `SettingsPage.tsx`, `WorkspacePage.tsx`, `tenant-setup/`, `onboarding/WelcomePage.tsx`, `MeetingFields.tsx`, `StartRecordingDialog.tsx`, `LivePage.tsx`, `useStopAndOpen.ts`, `ImportAudioSheet`). Size M.
- **Removed:**
  - the switcher, ⌘1–9 workspace switching (→ modules), the Workspace menu;
  - `/setup` and the tenant wizard;
  - the Settings "Workspaces" tab;
  - every `switchWorkspace` call (start, stop, import, Today).
- **`useCurrentWorkspace`** returns the constant library workspace for the shim. Its 36 users keep working; 0.13.2 removes it.
- **`/workspace` page → Settings panes:**
  - Overview → gone (the title lives in brands);
  - Brand → Brands; Meeting types → Meeting types (app-wide);
  - People → People (plus Possible duplicates); Vocabulary → Vocabulary; Agents → Agents (one guide per agent).
  - The CRM and Projects data-model tabs → each module's own settings rail.
  - Old links to `/workspace?tab=…` redirect to the pane.
- **Welcome:** the "Workspace" step becomes **"Your brand"** (optional): name, logo, colour, plus "Add a tag for it". It reuses the Brands and Tags panes.
- **Accounts pane** (D-066's mail settings): now app-wide; the "this workspace's" sentence goes.

**K. Local API compatibility** (`modules/api/{rest,plane,keys,docs,webhooks}.rs`). Size S.
- Every key works on the library.
- `/api/v1/workspaces/{any slug}/…` answers as before, as an alias.
- `/webhooks/workflows/{any}/{workflow}` likewise.
- Webhook payloads keep a constant `workspace_id` (the library's id).
- The docs page shows one base URL.

**O. Backup that says what it did** (`kernel/backup.rs`, `BackupPanel.tsx`). Size S.
- **"Back up now" confirms.** "Backed up at 22:55 · 7.6 MB — settings, library, brands" with **Show in Finder**. While it runs: "Backing up…".
- **Errors are specific.** A folder macOS protects (Documents, Desktop, iCloud Drive) refusing access says so, with the Privacy & Security → Files and Folders link. Otherwise the full error.
- **Every run is logged:** start, size, duration, error.
- **The backup holds** `registry.db`, `library.db`, `library/brands`, `library/agents` (and, before the upgrade, the workspace DBs as today). The hint states what's included and not (recordings, exports).
- **Tests:** a backup into a temp folder holds a library that opens; an unwritable folder gives the specific message.

**L. Documents and rules.** Size S.
- **CLAUDE.md:**
  - the intro;
  - the Stack lines on the database ("`registry.db` for app settings + `library.db`");
  - **rule 1** → `kernel/library.rs`, no fan-out;
  - the Key files list.
- **Decisions:**
  - D-097 Tags (one per meeting; brand attached; people derive theirs);
  - D-098 Brands as data (the 0.13.0 subset);
  - D-100 The library upgrade;
  - D-101 The slug shim;
  - D-001's tenants, D-066's per-workspace accounts and D-028's templates marked as superseded where they are.
- **The skill:** tag tokens, `TagChip`, the Brands and Tags panes.
- **LAST_BUILD.**
- `docs/plan.md` → `docs/plan-v5.md`, and `plan-v6.md` → `docs/plan.md`.

### 1.3 Acceptance — 0.13.0

**Automated**
- [ ] A1 completeness; A2–A12 fixture tests; A13 dev dry run clean.
- [ ] `cargo clippy -D warnings`; `cargo test` (all existing tests on `Library::open_temp()`); `pnpm tsc --noEmit`; localhost check.
- [ ] `migration-safety` on 0045–0046 (done 2026-12-26, changes applied); `architect-reviewer` on the release diff, with must-fix items fixed.

**Rehearsal** (§0.1)
- [ ] The upgrade on the copy of the production data: report reviewed with you. Counts explained, duplicates sensible, `WEB2`-style renames acceptable, guides that differed noted.
- [ ] After the upgrade on the copy (dev app on that copy):
  - [ ] every meeting opens: transcript, summary, voices, earlier exports;
  - [ ] CRM views, kanban and filters work on every object (custom ones included);
  - [ ] PM projects and items open with the right keys;
  - [ ] workflows list and run;
  - [ ] search finds content from every former workspace.

**Manual, in the dev app** (light, dark, Reduce Transparency)
- [ ] Fresh install: no upgrade screen; Default brand; welcome's "Your brand" step works.
- [ ] Upgrade screen: before, during, after, and failure (forced by a test switch).
- [ ] Record a meeting with a tag. The tag shows in the header, the list and Today; the filter works; the tag's default meeting type is preselected.
- [ ] The notetaker from a link records into the chosen tag.
- [ ] DOCX minutes for meetings of each former workspace look exactly as before, and a new meeting uses the tag's brand.
- [ ] Settings → Tags, Brands, Meeting types, People (with Possible duplicates), Vocabulary, Agents, Accounts.
- [ ] CRM → People shows Tags; "Tags contains" filters.
- [ ] ⌘1–9 open the modules; no workspace word left anywhere in the UI (grep the UI strings for "workspace").
- [ ] The API answers on an old `/workspaces/<slug>/` path with an old key.
- [ ] Backup now: the copy contains `library.db`.

**1.4 Rollback.**
- Your old databases and files are untouched, so reinstalling 0.12.10 opens them as they were before the upgrade. Anything done after the upgrade isn't in them.
- The safety copy is also kept in `backup-before-library/`.

---

## 2. Release 0.13.1 — Minutes in HTML, brands like signatures

**2.1 What you get.**
- **The Minutes tab is an editable A4 page canvas.** It has live page breaks, the brand's header and footer on every page, and bilingual EN · VI labels (or EN, or VI).
- **A Brand picker:** the tag's brand by default; changing it restyles at once.
- **Regenerate from the summary**, with your edits kept as a version.
- **Export PDF:** New Dawn makes it itself, page for page as on screen. **Email…** attaches the PDF.
- **Settings → Brands is the full editor:**
  - logo position and size;
  - colours;
  - fonts, bundled or uploaded;
  - header lines;
  - a rich-text footer;
  - signature, labels, classification and reference prefix;
  - all with a live A4 preview.
- **DOCX, the templates, and the Word/LibreOffice/Pages chain are gone.**

**2.2 Not in 0.13.1:** templates per meeting type (one minutes layout, styled by the brand); co-editing; other document types.

### Work packages, in build order

**M1. Spikes (dev only) and the decision on the PDF route.** Size M.
- **(a) `newdawn-pdf` prototype.** A 3-page fixture with a Vietnamese-heavy text, a brand font from a file, a table across two pages, and header and footer on every sheet. Compare:
  1. `WKWebView.createPDF` per sheet rect, then PDFKit join and **scale to A4 (595.28 × 841.89 pt)**;
  2. `NSPrintOperation` → save to PDF;
  3. Chrome `Page.printToPDF` over the notetaker's CDP pipe.
- **Pass criteria:**
  - exact A4;
  - vector text that can be selected and searched;
  - fonts embedded (the PDF lists `FontFile2`/`FontFile3`);
  - no blank pages;
  - identical across 5 runs;
  - under 3 s for 10 pages.
- **The choice:** the first route that passes. **(1)** is preferred (no Chrome needed). Recorded in D-099.
- **(b) Pagination prototype.** TipTap plus decorations on the minutes of a real 90-minute meeting from the dev data, 8–12 pages. Pass criteria:
  - stable breaks after edits;
  - a table split with its header repeated;
  - re-pagination under 100 ms per edit at 10 pages.

**M2. Brands v3** (`kernel/brand/tokens.rs` schema 3, `BrandsPanel.tsx` → `src/modules/brands/BrandEditor.tsx`, `src/modules/minutes/fonts.ts`). Size L.
- **New fields in `tokens_json`:**
  - `logo.position` (left, centre, right) and `logo.height_mm`;
  - `colors.text` and `colors.accent`;
  - `fonts.{heading,body}` = `{ bundled: "be-vietnam-pro" }` or `{ file: "fonts/x.woff2", family }`;
  - `header.lines[2]`;
  - `footer` (TipTap JSON with placeholders `{organisation} {page} {pages} {date}`);
  - `signature.{name,title}`;
  - `labels` (`en_vi`, `en` or `vi`);
  - `classification`; `reference_prefix`.
- A 0.13.0 brand is read with defaults filled in. Nothing is lost: the v2 keys are kept.
- **Bundled document fonts**, OFL, woff2, Latin + Vietnamese subsets, through Fontsource packages so nothing is fetched:
  - Be Vietnam Pro, Inter, Noto Sans, Noto Serif;
  - IBM Plex Sans, IBM Plex Serif, Source Serif 4, Playfair Display;
  - DM Sans (already there).

  They are used only inside the document canvas and the print page; **the UI typeface stays DM Sans** (D-004 unchanged).
- **Uploaded fonts:** TTF, OTF or WOFF2, stored in `library/brands/<id>/fonts/`. They're checked for "Tiếng Việt ạ ế ữ ỗ đ" coverage by rendering in the canvas, with a warning if a glyph falls back.
- **CSP:** `font-src` gains the asset origin.
- **The editor**, like Gmail's signatures:
  - the brand list on the left;
  - System-Settings groups in the middle: Identity, Logo, Colours, Fonts, Header, Footer, Signature, Document;
  - a **live A4 preview** of a sample minutes' first page on the right (the M5 canvas, read-only, sample doc);
  - the footer edited with a small TipTap (bold, italic, link, two columns, the placeholders as chips).

**M3. The minutes model and generation** (`migrations/workspace/0047_minutes.sql`, `modules/meetings/minutes_doc.rs`, `modules/meetings/labels.rs`, commands `get_minutes`, `save_minutes`, `regenerate_minutes`, `set_minutes_brand`, `set_minutes_labels`, `minutes_versions`, `restore_minutes_version`). Size L.
- **Tables** as in plan-v6 §7, reviewed by `migration-safety`.
- **Generation:** `SummaryDoc` → TipTap JSON, in the same order as today's minutes. The sections:
  - the title block;
  - the facts table: date and time, venue `[ ]`, type, chair `[ ]`, minute-taker (the brand signature), reference (`<prefix>-DDMMYYYY-NN`), classification;
  - 1 Summary and next focus; 2 Attendees, grouped by organisation; 3 Discussion; 4 Decisions (QĐ-nn); 5 Actions (CV-nn: item, owner, due, status); 6 Open issues; 7 Circulation;
  - the signature blocks;
  - the transcript appendix when chosen.
- **Labels:** an EN/VI table lifted from the current base DOCX's bilingual labels, so the wording stays what you know.
- **Lazy creation:** the first `get_minutes` of a meeting builds and stores it (`source = generated`).
- **When the summary changes:**
  - `generated` minutes rebuild by themselves;
  - `edited` ones show "The summary changed — Regenerate" and are never overwritten silently.
- **Regenerate and brand/label changes** save a `minutes_version` first; the last 10 are kept. "Versions…" lists them with Restore.
- **Tests:**
  - a fixed `SummaryDoc` → expected JSON in all three label modes;
  - numbering;
  - `[ ]` marks for unknown fields;
  - regenerate keeps a version;
  - an edited document isn't overwritten.

**M4. The minutes nodes** (`src/modules/minutes/nodes/*.ts`, extensions of the existing `kernel/editor`). Size M.
- `docTitle`, `factsTable`, `attendeesTable`, `decisionsTable`, `actionsTable`, `issuesTable`, `signatureBlock`, `pageBreak`, plus the standard headings, paragraphs, lists and tables.
- Numbered tables renumber themselves; adding a row is a button under the table and Tab in the last cell.
- `[ ]` placeholders show as soft fields ("Venue") until filled.
- The `/` menu: Heading, List, Table, Page break, Decision, Action, Issue.

**M5. The canvas and pagination** (`src/modules/minutes/MinutesCanvas.tsx`, `paginate.ts`, `MinutesTab.tsx` rebuilt). Size L.
- **The document root `.minutesDoc`** carries the brand's CSS custom properties and `@font-face` rules (scoped there only, per the D-033 amendment).
- **Sheets:** 210 × 297 mm at zoom 100 %, with the header (logo, lines) and footer ("Page n / N" and the footer content) drawn as layers.
- **Zoom:** Fit, 75 %, 100 %, 125 % (remembered per Mac). Sheets sit side by side when the panel is wide.
- **`paginate.ts`** measures top-level blocks and table rows, then adds widget decorations that push the first overflowing block, or row, to the next sheet. A table's header row is repeated as a decoration. It re-runs debounced (about 100 ms) and on brand, labels or zoom change, settling within 3 passes. A block taller than a sheet keeps going in the editor with a soft overflow mark; the print page splits it by lines.
- **Toolbar:** Brand ▾ · Labels ▾ · Versions… · Regenerate… · **Export PDF** (primary) · Email….
- **Autosave** about 800 ms after typing stops; "Saved" or "Edited".
- **"Earlier files"** under the canvas lists the old DOCX and PDF exports (Open, Reveal).

**M6. The print page and PDF** (`src/modules/minutes/print.ts`, `src-tauri/helpers/pdf.swift`, `build.rs`, `tauri.conf.json` `externalBin`, `kernel/export/pdf.rs` rewritten, command `export_minutes_pdf`). Size L.
1. TS builds a self-contained print HTML: the document's HTML (TipTap `generateHTML` with the same extensions), the brand CSS, the font files by relative path, and `paginate.ts`'s print mode, which lays out real sheet boxes and sets `window.__ndReady` when done.
2. Rust writes it with the fonts to `library/exports/.print/<meeting>/`, runs the helper (timeout, killed on drop, like `newdawn-translate`), and moves the PDF to `library/exports/<yyyy-mm-dd> <title>.pdf`, adding a `document_export` row.
3. The helper is the M1 winner.
4. Errors: "Couldn't make the PDF" plus the reason; the minutes are unaffected.
5. **Tests (ignored, need the helper):**
   - the fixture minutes → N pages, each 595.28 × 841.89 pt;
   - text extractable (`PDFDocument.string` contains a Vietnamese line);
   - fonts embedded;
   - same page count as the canvas reports.

**M7. Email with the PDF** (`modules/meetings/mail.rs`, `summarise.rs`). Size S.
- Email… makes or refreshes the PDF if the minutes changed since the last one, then opens the Mail draft with the **PDF attached**.
- Subject `[Tag] Title — date`; body as today.

**M8. DOCX retired.** Size M.
- **Deleted:**
  - `kernel/export/{docx,rebrand}.rs`, `modules/meetings/template.rs`;
  - `templates/minutes-base.docx`, `scripts/make_minutes_base.py`;
  - the Word/LibreOffice/Pages chain in `pdf.rs`;
  - `MinutesPreview` (Quick Look);
  - the meeting types' template actions (`commands/templates.rs` shrinks to name, language and default), the 0.13.0 DOCX bridge, and their tests.
- **Kept:** the DB columns (append-only) and the old export files on disk, still listed.
- Meeting types become name + language + default.

**M9. Documents and rules.** Size S.
- `docs/document-export.md` rewritten.
- D-098 completed (brands v3); D-099 (HTML minutes, the pagination approach, the PDF route).
- **CLAUDE.md:**
  - the Stack line on minutes and PDF;
  - the design rule "brand values style only the document canvas";
  - Key files.
- The skill: canvas, brand editor.
- LAST_BUILD.

### 2.3 Acceptance — 0.13.1
- [ ] M1 pass criteria met and recorded.
- [ ] Fixture and real meetings in **EN · VI, EN and VI**, with **two different brands** (different logo, colours, fonts, footer): the canvas looks right in light and dark UI (the document itself stays white paper); a 12-page minutes paginates with a table split across pages.
- [ ] **The PDF equals the canvas:** same page count, same breaks, A4, fonts embedded, text selectable.
- [ ] Edit, then the summary changes → banner, no overwrite → Regenerate keeps a version → Restore works.
- [ ] Email… → Mail draft with the PDF attached and the subject `[Tag] …`.
- [ ] An upgraded meeting that had DOCX exports shows them under Earlier files.
- [ ] No DOCX code, file or UI left (`grep -ri docx src src-tauri/src` shows only migrations and the earlier-files list).
- [ ] Brand editor: an uploaded font with Vietnamese passes; a Latin-only font warns; delete is refused while tags use the brand.
- [ ] Automated: M3 and M6 tests, clippy, tests, tsc, localhost; `migration-safety` on 0047; `architect-reviewer`.

---

## 3. Release 0.13.2 — Clean slate

**3.1 What you get.**
- Tag filters on **Tasks** (by meeting tag, plus a tag on tasks not from meetings), **PM projects**, **CRM People** (already in 0.13.0) and **CRM Companies** (derived from their people).
- An optional **Tidy storage**.
- An optional **Remove old workspace data**.
- The code no longer carries workspaces, so later features are simpler to build.

### Work packages

**N1. The slug leaves, module by module.** Size L, mechanical.
- **For each module:**
  1. remove `slug` from its commands;
  2. `cargo test export_bindings`;
  3. fix the bridge functions and query keys that `tsc` flags;
  4. fix the callers;
  5. clippy, tests and tsc green;
  6. commit.
- **Order, by size:** meetings (15) · summary (12) · minutes and speakers · tasks (6) · people and vocabulary · CRM records, views, layouts, navigation, datamodel, dashboards, files and transfer (~60) · **PM (138)** · workflows (15) · assistant and crm_agent · agents · API (8) · inbox and mailbox · projects · models, storage and switches · brand · the rest.
- **Then:**
  - `WorkspaceHub` and its shim are removed;
  - `useCurrentWorkspace` and `kernel/bridge/workspaces.ts` are deleted;
  - `workspace_slug` leaves events and the AI queue.
- **Done when** a grep finds `slug` (in the workspace sense) only in `kernel/upgrade/`.

**N2. Tags on more lists.** Size M.
- **Tasks:**
  - a task from a meeting shows that meeting's tag;
  - a new `task.tag_id` for others (migration 0048, reviewed — with People's and Companies' `tags`);
  - a filter.
- **PM projects:** a filter on the projects list, and items inherit their project's tag in views.
- **CRM Companies:** a derived `tags` field like people's (the union of their people's tags).

**N3. Tidy storage (optional, in Settings → Storage).**
- Moves the old `workspaces/<slug>/{recordings,files,exports}` into `library/…` and rewrites `meeting.audio_path`, `document_export` paths, `attachment.full_path` and the `asset://` URLs inside rich-text JSON.
- Each move is journaled (`library/moves.json`), so a stop halfway resumes or reverses.
- It runs only when you click it, after showing what moves and how much.

**N4. Remove old workspace data (optional).**
- Shown no sooner than 30 days after the upgrade.
- First keeps a restorable copy outside the Trash (your standing rule), then moves the old `workspace.db` files and the emptied folders to the Trash.

**N5. Documents.** CLAUDE.md (no shim left); D-101 closed; LAST_BUILD. The calendar plan is unblocked: its accounts map to tags.

### 3.2 Acceptance — 0.13.2
- [ ] No workspace slug outside `kernel/upgrade/`; all tests rewritten; clippy, tests, tsc, localhost green.
- [ ] Every screen used in the 0.13.0 manual script still works (rerun it).
- [ ] Tag filters on Tasks, Projects, People and Companies.
- [ ] Tidy storage on the dev data: every recording plays, every attachment opens, every image in rich text shows; a forced stop resumes.
- [ ] `migration-safety` on 0049; `architect-reviewer`.

---

## 4. Risks per release, and what's watched

| Release | Risk | Watch / answer |
|---|---|---|
| 0.13.0 | A table or column the rules miss (custom objects made at run time) | A1 completeness test; the schema union step; the rehearsal on your copy |
| 0.13.0 | Something still assumes a workspace folder (path checks) | Path checks accept `library/…` and the old folders (B); manual script opens files from every former workspace |
| 0.13.0 | A people merge losing someone's meeting links | `people::merge` moves `meeting_person` and `person_origin` rows (review finding, fixed in A) |
| 0.13.1 | WebKit PDF route fails the criteria | M1 picks among three routes before anything depends on it |
| 0.13.1 | Pagination jitter while typing | Debounce, ≤ 3 passes, measured in M1(b); the print page re-paginates independently in the helper |
| 0.13.1 | Fonts missing Vietnamese glyphs | Bundled set covers it; uploads are checked |
| 0.13.2 | A long mechanical refactor breaks a corner | One module per commit, compiler-led, the 0.13.0 manual script rerun at the end |
