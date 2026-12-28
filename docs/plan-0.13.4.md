# Plan 0.13.4 — Templates: one shape for the summary and the minutes

_2026-12-28 · confirmed ("go", D1–D8 as recommended; D3: existing types become Standard with signatures). Meeting content stays in the dev data folder `eval/`, as in 0.13.3._

**Status: built and released as 0.13.4 (D-106).** Acceptance below; the two targets not met are explained in D-106.

**The ask (2026-12-28):**
- Learn every summary template from Meetily's latest version.
- Make the templates shorter: today's summary is long and detailed.
- The summary and the minutes use the same template, and stay aligned each time the summary is regenerated (rework the minutes for it).

---

## 1. Where we start (measured on the 9 eval meetings, 0.13.3's 4B pipeline)

- **The summary has 5 fixed sections. It averages 622 words:**
  - Overview: 3–5 sentences, 53 words.
  - Key points: up to 8, 105 words.
  - Decisions: 60 words.
  - Action items: 30 on average, up to 43; 242 words.
  - Open questions: up to 10, 64 words.
- **The minutes have a different fixed shape:**
  - An 8-row facts table. Its "Agenda" row repeats the topic titles.
  - 1 Summary, 2 Attendees, 3 Discussion, 4 Decisions, 5 Actions, 6 Open issues, 7 Circulation and filing, then two signatures.
  - **Key points appear only in the summary, and the discussion topics only in the minutes**, so the two disagree. The topics are another 98 words.
- **Meeting types** have a name, a language and a default. The type's `summary_structure_json` and `email_format_json` columns have existed since migration 0001 but are unused.
- **Regenerating today:**
  - Minutes made from the summary follow it.
  - Minutes you edited stay behind, with a "The summary changed" banner.
  - A Re-run reads the whole transcript again: about 4–5 min, even when only your notes changed.
- **To-dos are the bulk, and no filter shortens them safely.** The blind judge found 0.72 of named-owner to-dos real, 0.70 of Unassigned ones, and 0.73 of dated ones. A rule that hides some would lose real tasks at the same rate it drops noise.

## 2. What Meetily does (v0.5.1, 17 Dec 2026)

Its templates have not changed since v0.4.1. The 0.5.x releases changed only logging, Linux support and recording.

- **A template is**: a name, a description, and sections. Each section has a `title`, an `instruction`, a `format` (paragraph, list or string) and, optionally, table columns.
- **Six built-in templates:**

  | Template | Sections |
  |---|---|
  | Standard Meeting Notes | Summary · Key Decisions · Action Items · Discussion Highlights |
  | Daily Standup | Date · Attendees · Yesterday · Today · Blockers · Notes |
  | Retrospective | Sprint · Attendance · Start / Stop / Continue Doing · Action Items · Notes & Votes |
  | Client / Sales Meeting | Metadata · Attendees · Client Goals · Agreed Deliverables · Commercial Terms · Risks & Concerns · Next Steps |
  | Project Sync | Date & Time · Attendees · Milestones · Progress · Risks · Decisions · Action Items · Related Documents |
  | Psychiatric Session (SOAP) | 11 clinical sections |

- **How a template is filled:** one model call fills it from the transcript as Markdown. Long transcripts are first summarised in chunks. There are no length limits and nothing checks the answer against the transcript.
- **Choosing a template:** a dropdown beside Generate. The choice isn't remembered.
  - Regenerating replaces the summary and loses your edits.
  - Custom templates are JSON files dropped into a folder.
  - A template editor and PDF/DOCX export are in their paid edition only.
- **License: MIT.** We can adapt the section sets if we keep their notice in `THIRD_PARTY_NOTICES.md`.

**What we take:**
- The template idea: ordered sections, each with a title, a one-line instruction and a format.
- Their section sets, made shorter.

**What we don't take:**
- **Filling it in one call.** That is how the 4B invented facts and deadlines in D-045.
- **The model filling meeting facts.** Their Date, Attendees, Sprint and Metadata sections become our facts table, filled from the meeting itself.
- **The forgotten choice and the lost edits.**
- **The psychiatric template.** It's clinical and needs medical safeguards, and it isn't your work.

## 3. The design

### 3.1 One template, two views

- A template is an ordered list of sections. The **Summary tab** shows them as the summary. The **Minutes** show the same sections, in the same order and with the same titles, on A4 pages.
- Only the presentation differs. Lists in the summary become tables in the minutes for to-dos, decisions and questions.
- **The document's own parts frame the sections.** These are the title block, the facts table (date and time, venue, chair, minute-taker, reference no., meeting type), the attendees table and, if the template asks, circulation and signatures. They come from the meeting and its brand, never from the model.

### 3.2 A section

| Field | What it is |
|---|---|
| `kind` | What fills it. The kinds:<br>• `overview`: paragraph<br>• `discussion`: topics, each with 1–2 points<br>• `decisions`<br>• `actions`: to-dos with owner, due date and time; waiting items marked<br>• `done`: work said to be finished<br>• `questions`: still open<br>• `custom` |
| `title`, `title_vi` | The English title, and the Vietnamese one for Vietnamese or bilingual minutes. **Translate** fills the Vietnamese, as on the Brand page. |
| `max` | Sentences for an overview, topics for a discussion, items for the others. Empty means all. |
| `instruction` | Custom sections only. One line, at most 160 characters: what to look for, e.g. "Pricing, payment terms and contract points discussed". |
| `as` | Custom sections only: paragraph or list. |

- A template also has two switches: **signatures** and **circulation** (on or off).
- It is stored on the meeting type, in its existing `summary_structure_json` column, so **no migration** is needed. An empty value means Standard.

### 3.3 How it is filled: the model still reads and the code still checks

- **The windows don't change.** Reading the windows (items and points, D-105) doesn't depend on the template.
- **Five kinds are picked by the code, not the model:** decisions, actions, done, questions and the attendees. They come from the checked items, in the order said, cut to `max`. (`done` items are found today but dropped; they're kept from now on.)
- **The compose call gets the template:**
  - how many overview sentences and discussion topics to write;
  - one answer field per custom section, with its title and instruction.

  It answers from the checked notes, decisions and to-dos only. Every sentence gets the existing grounding check: a name, number or date not in the notes is dropped. A custom section with nothing to say reads "Not discussed."
- **More than 3 custom sections are split over two compose calls**, so the 4B's answer stays short.
- **Fast rewrites.**
  - After a summary, its windows are kept beside the recording (`windows.json`, a few KB, deleted with the meeting).
  - **Switching template** or **Re-run with my notes** then reruns only the compose step: about 20–40 s instead of 4–5 min. (Your notes only ever reach the compose step.)
  - A full **Re-run** still reads the whole transcript.

### 3.4 Shorter

**Standard, the new default.** It replaces today's 5 summary sections and the minutes' different 7.

| # | Section (summary = minutes) | Now | Then |
|---|---|---|---|
| 1 | Summary | 3–5 sentences | **2–3 sentences** |
| 2 | Decisions | all | all, one line each |
| 3 | Action items | all checked to-dos | all checked to-dos (unchanged) |
| 4 | Open questions | all (up to 10) | **at most 5** |
| 5 | Discussion | Key points ≤ 8 in the summary + topics ≤ 8 × 3 in the minutes only | **≤ 5 topics × 1–2 points, in both** |

- **New compose rule: each fact appears once.** The summary and the discussion don't repeat a decision or a to-do; those have their own sections.
- **Expected length:** about 620 → about 400 words, roughly −35 %; about −55 % without the to-dos. The to-dos stay as they are until their precision rises (D-105).
- **The minutes get shorter too:**
  - The facts table goes from 8 rows to 6. Agenda goes (it repeated the discussion titles), and Classification shows only when the brand sets one.
  - Circulation is off unless the template turns it on.
  - Target: a 1-hour meeting's minutes on **2 A4 pages plus the to-do table**.

### 3.5 The built-in templates (adapted from Meetily, shortened)

| Template | Sections (the summary and the minutes) | Compared with Meetily |
|---|---|---|
| **Standard** | Summary · Decisions · Action items · Open questions · Discussion | Their 4 sections, plus Open questions |
| **Formal minutes (Biên bản)** | Summary · Discussion · Decisions · Actions · Open issues, with circulation and signatures | Today's minutes, kept for formal meetings |
| **Daily standup** | Done (`done`) · Next (`actions`) · Blockers (custom list, ≤ 5) | 6 → 3: Date and Attendees go to the facts table; Notes dropped |
| **Project sync** | Progress (overview, 2–3 sentences) · Milestones & status (custom list) · Risks (custom list, ≤ 5) · Decisions · Action items | 8 → 5: date and attendees go to the facts table; Related documents dropped |
| **Client meeting** | Summary · Client goals (custom) · Commercial terms (custom list) · Concerns (custom list, ≤ 5) · Next steps (`actions`) | 7 → 5: Metadata and Attendees go to the facts table; Agreed deliverables and Next steps merged |
| **Retrospective** | Went well (custom list) · To change (custom list) · To try (custom list) · Action items | 7 → 4: Sprint and attendance go to the facts table; Notes & votes dropped |

Each template has English and Vietnamese titles.

### 3.6 Choosing a template

- **A meeting type has one.** Go to Settings → Meeting types; each row shows "Template: Standard ▾" and an **Edit sections** button. A new type starts from a built-in you pick.
- **A meeting uses its type's template.** The meeting page's type select is the switch. Changing it asks "Rewrite the summary as Client meeting?" (about 30 s); the minutes follow. Because the template is the type, the choice is remembered (unlike Meetily).
- **Edit sections**, one row per section:
  - the title, the Vietnamese title (with Translate), the kind, the max, and the instruction for a custom section;
  - add, remove, move up or down;
  - **Reset to the built-in**;
  - a line with the expected length ("about 300–450 words").
- An entity that picks a meeting type for its meetings (as today) gets that template too.

### 3.7 Always aligned

- **The rule:** the minutes are always made from the current summary, in the current template.
- **When the summary is rewritten, the minutes are remade at once.** A rewrite is a Re-run, Re-run with my notes, a template switch, or a correction that rewrites.
- **Minutes you edited by hand go into Versions first** (the last 10 are kept), with the reason "Before the summary was rewritten". The Minutes tab says "Your edits are in Versions", with a Restore button.
- **A hand edit to a summary section is not a rewrite.** It flows into the minutes as today. Edited minutes keep their "behind" banner, and one click remakes them.
- **Summaries from before 0.13.4 stay as they are**, and so do their minutes, until you rewrite them. They have no kept windows, so their first rewrite is a full Re-run.

### 3.8 The email and the translation

- **The email** cover note reads the template's sections: the summary, decisions and to-dos that are present, no Key points. Its guide is unchanged.
- **The Vietnamese reading** translates the sections as now.

## 4. Decisions to confirm

| # | Question | Recommendation |
|---|---|---|
| D1 | Where templates live | **On meeting types: a type is a template.** The meeting's type select switches it, and it's remembered per meeting. No new list to manage. (The alternative is a separate template library with a per-meeting choice, Meetily's way: one more concept and more screens.) |
| D2 | Standard's shape | **Summary (2–3 sentences) · Decisions · Action items · Open questions (≤ 5) · Discussion (≤ 5 topics × 1–2 points).** Key points merge into Discussion. |
| D3 | Your existing types | **They start as Standard, with signatures on**, since your minutes are signed. Formal minutes (today's full layout) is one click away. If you'd rather keep today's minutes for some types, say which. |
| D4 | Alignment | **Every rewrite of the summary remakes the minutes.** Hand-edited minutes go to Versions first and are never lost. |
| D5 | Custom sections | **At most 4 per template, a one-line instruction (≤ 160 characters).** They're filled only from the checked notes, so they can be thin but not invented. |
| D6 | Fast rewrites | **Keep each summary's windows** (`windows.json`, a few KB) so switching template or adding notes takes about 30 s, not 5 min. |
| D7 | Machine time | **About 1 hour of Ollama:** compose-only runs of the 6 templates on the 9 meetings' stored windows, plus 2 full runs. It runs on copies, but it shares the Ollama your installed app uses. |
| D8 | Psychiatric template | **Not adopted.** |

## 5. Work packages, in build order

- **P1. Templates (S).** `modules/meetings/templates.rs`:
  - the template and section types and the 6 built-ins, in English and Vietnamese;
  - reading and writing the type's `summary_structure_json`;
  - checks: 1–8 sections, ≤ 4 custom, titles 1–60 characters, instruction ≤ 160 characters;
  - tests;
  - `THIRD_PARTY_NOTICES.md` (Meetily, MIT).
- **P2. The pipeline (M).**
  - The compose step takes the template (caps, plus one field per custom section) and its rule that each fact appears once.
  - The code-picked kinds are cut to `max`; `done` items are kept.
  - The grounding check covers custom sections.
  - The windows are kept after a run, and a compose-only rewrite path uses them.
  - `SummaryDoc` gains the template's name and sections in its order; older summaries read as before.
  - Unit tests on made-up lines.
- **P3. The minutes (M).**
  - `minutes_doc::generate` renders the template's sections in order (paragraphs, bullets, or tables by kind) between the facts table and attendees and the optional circulation and signatures.
  - The facts table is trimmed.
  - A rewrite always remakes the minutes; edited minutes go to Versions first.
  - A test proves the summary and the minutes have the same sections, order and titles for every built-in.
- **P4. The UI (M).**
  - The Summary tab renders sections by kind, in the template's order. The to-do list, time links and Add to Tasks stay as now.
  - The meeting page's type switch offers "Rewrite as …".
  - Settings → Meeting types gets the template select and the section editor.
  - The Minutes tab gets the "Your edits are in Versions" notice.
- **P5. The email (S).** It reads the sections that are present.
- **P6. Measure (S–M).**
  - Compose-only on the 9 meetings' stored windows, for every template.
  - The blind Sonnet judge on the new sentences (supported? is each custom section on topic?).
  - A length table before and after; the PDF page count for 3 meetings.
- **P7. Documents (S).** D-106; `ai-engine.md` §11; CLAUDE.md (meeting types carry the template); LAST_BUILD; version 0.13.4.

## 6. Acceptance — 0.13.4

- [ ] ✗ (−26 % overall, −40 % without to-dos: 74 % / 60 %; to-dos are 55 % of Standard) **Standard summary ≤ 65 % of 0.13.3's words** on the 9 meetings (≤ 50 % without the to-dos). To-dos are unchanged: same items, same owners.
- [ ] ✗ (deadlines unchanged from 0.13.3; Standard 2.0 unsupported a meeting against 5.4 for 0.13.3 with the same judge) **0 invented deadlines; ≤ 1 unsupported sentence per meeting**, custom sections included (blind judge).
- [x] **Summary and minutes match**: same sections, order and titles for every built-in (test), and in the dev app after a rewrite.
- [x] (34 s) **A template switch on a summarised meeting takes ≤ 60 s**, and the minutes are updated.
- [x] **No edited minutes are lost**: after a rewrite they're in Versions.
- [x] (an 87-minute meeting: 3 pages, the to-do table most of page 2) **A 1-hour meeting's Standard minutes fit on 2 A4 pages plus the to-do table.**
- [x] clippy, tests, tsc, the localhost check; `architect-reviewer`; the dev app in light and dark.

## 7. Risks

- **Custom sections may be thin.** They're written from the checked notes, which compress the meeting, so "Commercial terms" said once can be missed. If the judge finds them thin, the per-window points call would learn the custom titles. That means retuning, so it is a later step and not in this build unless needed.
- **More fields in one compose answer risk cutting it off.** Mitigations: two calls past 3 custom sections, and a per-section fallback to "Not discussed." rather than a failed summary.
- **A meeting type also sets the language Whisper listens for.** Switching a summarised meeting's type rewrites only the summary; the transcript stays as it is.
- **Formal minutes users may miss the Agenda row.** The Discussion titles carry the same information.

## 8. Later (not in this build)

- Importing and exporting templates as files (Meetily's folder of JSON).
- Templates per entity.
- Custom sections read window by window.
- An email format per template.
- Folding Unassigned to-dos.
