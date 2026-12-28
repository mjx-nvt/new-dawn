---
name: newdawn-ui-patterns
description: UI implementation reference for New Dawn — Majoris tokens on an Apple glass shell, brands and the minutes canvas (documents only), entities, glass rules, typography scale, ghost classes, section rhythm, buttons, sidebar/toolbar and drawer specs. Load when creating or modifying any screen, component or stylesheet. The non-negotiable rules live in CLAUDE.md; this skill carries the specifics.
---

# New Dawn UI patterns

If a rule here conflicts with `CLAUDE.md`, `CLAUDE.md` wins.

## Design system (D-033)
Majoris Design System colours and type on an Apple Liquid Glass shell: Apple owns the shell and the control shapes (capsules, hover lift, press scale), Majoris owns the palette and the typeface. The app's look is fixed; a brand (D-098, D-103) never reaches the UI — it styles only the minutes canvas, the entity page's first page and the PDF.

## Typeface (fixed)
DM Sans via `@fontsource-variable/dm-sans` (`opsz.css` + `opsz-italic.css`, variable weight), imported once in `src/main.tsx`.
`--font: 'DM Sans Variable', 'DM Sans', -apple-system, system-ui, sans-serif`. Shell and content both use it. Weights: body 400, labels / buttons / chips / eyebrows 500, section titles 600, page titles 700. macOS draws its own menus and dialogs in SF — leave those alone. Never add another `font-family` (a brand's fonts are document fonts, never UI ones).

## Brands (D-098, D-103) — an entity's, documents only
Each entity holds one brand, never shared (`brand.tokens_json`, schema 3, `kernel/brand/brands.rs`; its files in `library/brands/<id>/`): organisation as printed (empty = the entity's name), logo (+ the white one made from it), logo position and height, primary, text and accent colours (the document palette derived; the accent colours table header rows and the h2 rule, empty = from the primary), heading and body fonts (eight bundled that cover Vietnamese — Be Vietnam Pro, IBM Plex Sans, IBM Plex Serif, Inter, Noto Sans, Noto Serif, Playfair Display, Source Serif 4 —, this Mac's, or a file kept with the brand; each picked font says whether it has every Vietnamese letter or names the missing ones and the font they print in), two header lines, footer left / right as rich text (`FooterEditor`: B, I, Link and field chips Organisation / Date / Page no. / Page count; stored as markup, `minutes/footer.ts`), signature name and title, labels (EN·VI / EN / VI), classification, reference prefix. A new entity's brand is empty: the plain look until filled. **Copy brand from…** copies another entity's look. One entity is the **Default** (its brand styles meetings with none).
- **The entity page** is `/entities?id=` in the main window (`modules/entities/EntityPage.tsx`): an entity switcher and ⋯ (Merge into, Archive), then the Entity group (name, colour, meeting type, Default) and the Brand section's groups as `.group` rows saved as you type, the live first page (`Sheet`) beside them — the real paper, never a mock. Settings → Entities lists them and opens the page (Edit).
- **The paper** (`modules/minutes/docStyle.ts`): the brand's values are CSS variables on `.ndDoc` only — never `:root`, never a UI token. The paper stays white in dark mode; the canvas around it follows the UI.

## The minutes canvas (D-099)
`modules/minutes/MinutesCanvas.tsx`: A4 sheets (`Sheet.tsx`: header lines and logo, the footer with its fields filled per sheet) at a zoom, on `--surface-2`, one TipTap editor across them; a bar with zoom, **Styled as** (the meeting's look, or another entity's for this meeting), labels (EN·VI / EN / VI), versions, Export PDF; a formatting bar; a `/` menu at the start of a line. Decisions, actions and issues number themselves; a small muted "+ Add a decision" sits under each table (zero height, canvas only); a blank `[ ]` shows its field's name in muted italics and prints blank. Breaks come from `paginate.ts` (tables split by rows with the header repeated, lists by items, headings keep with what follows); never cut text by hand. An edited document behind its summary shows a banner (Regenerate keeps a version), never an overwrite. The PDF is the same paper printed by `newdawn-pdf` — what the canvas shows is what the PDF holds.

## Entities (D-097, D-102)
One entity per meeting (and per project; a task shows its meeting's, else its own) — what it is about, usually a company. Colours `--entity-1…8` (`tokens.css`, blue / cyan / green / yellow / violet / pink / orange / slate 600, 400 in dark) — **dots only**: an 8 px `.entityDot` inside a neutral `.chip`, never a coloured fill or wash. `EntityChip` (`kernel/shell/EntityChip.tsx`) shows one; `EntityPicker` is the chip that opens a menu of entities and "No entity" (a ghost chip when none). Lists filter by entity with `?entity=<id|none>` in the URL (Meetings, Tasks, Projects). People's and Companies' Entities are derived (read-only MULTI_SELECT, drawn as `EntityChip`s). Settings → Entities: the list (Default chip, logo), Add, Edit (the entity page), ⋯ Merge into / Archive; archived ones folded below. Every picker ends with **New entity…** (type a name, Enter). Work items show their project's entity (an Entity property, group and filter).

## CSS variables — all in `src/styles/tokens.css`, none set at runtime
`--font` · text sizes `--t-xs 11.5px`, `--t-sm 13px`, `--t-md 14.5px`, `--t-lg 17px`, `--t-xl 22px`, `--t-2xl 30px` · `--space-1…8` (4 / 8 / 12 / 16 / 24 / 32 / 40 / 48) · `--ink` (slate-900) · `--ink-2` (slate-600) · `--ink-3` (slate-500: muted / hints; ≥ 4.5:1) · `--hair` (0.5 px hairline) · `--surface` · `--surface-2` (slate-100) · `--canvas` · `--glass-tint` · `--shell-scrim` (neutral wash behind sidebar + toolbar; transparent in light, ~40 % black in dark) · `--focus` (= system `AccentColor`; selection + focus rings only) · `--chevron` (select arrow) · `--ai-from` / `--ai-to` / `--ai-gradient` (AI marker) · `--radius-window` / `--radius-card 10` / `--radius-chip 6` / `--radius-control 8` / `--radius-modal 14` / `--radius-pill` · `--button-shape` (= pill).

**Primary — Majoris orange**: `--primary` (= 500 `#F97316`) · `--primary-50…--primary-950` (the Majoris orange ramp) · `--on-primary` (white) · `--primary-text` (700 in light, 400 in dark — use for all orange text; 500/600 fail 4.5:1 on white). Fills: 500, hover 600, pressed 700. Badge pair: 100 background / 800 text.

**Status** (text on light at ≥ 4.5:1): `--status-positive` green-700 · `--status-warning` yellow-800 · `--status-negative` red-600; dark: green-400 / yellow-400 / red-400. Their 12 % backgrounds are `--status-*-tint` (rgba literals, same repaint rule as the primary tints) — except the warning tint in light mode, which is the Majoris badge background yellow-100 `#FEF9C3` (12 % of yellow-800 reads grey, not yellow; yellow-800 on it is 5.7:1). The other Majoris families (blue, cyan) are added to `tokens.css` when charts need them, not before.

**Tints**: `--primary-tint` / `--on-primary-tint` (active item, orange chip), `--primary-tint-soft` (playing row, banner) and the neutral `--hover-tint` (a row under the pointer) — 100 / 50 in light, `rgba(251, 146, 60, .22 / .14)` (primary-400 with alpha) with `--primary-200` text in dark. **Always use the tokens; never write a per-rule `@media (prefers-color-scheme: dark)` override for a tint, and never `color-mix(…, transparent)` for a background** — WebKit does not repaint such a background when the appearance changes while the app runs (verified by pixel sampling both ways; a `:root` flip of rgba literals repaints).

**Dark mode**: variables flip under `prefers-color-scheme: dark` in `tokens.css` only.

## Glass
- **Native** (from Rust, `kernel/glass.rs`): the window background, sidebar and toolbar. The DOM leaves those regions fully transparent — no backgrounds, no borders except hairlines.
- **Content root**: `background: color-mix(in srgb, var(--canvas) 92%, transparent)`; under `@media (prefers-reduced-transparency: reduce)` → `background: var(--canvas)`.
- **In-page glass** `.glass`: `backdrop-filter: blur(24px) saturate(1.4); background: var(--glass-tint); border: 0.5px solid var(--hair); box-shadow: inset 0 0.5px 0 rgba(255,255,255,.35), 0 8px 32px rgba(0,0,0,.12)`. Under reduced transparency → `background: var(--surface)`, no blur. Use only for the AI drawer, popovers, modal sheets (native `<dialog>` with `showModal()`), quick-capture window and menus.
- Never tint glass with the primary colour.

## Typography scale
| Element | Size / weight | Colour | Notes |
|---|---|---|---|
| Page title | 30 / 700 | `--ink` | line-height 1.15, tracking -0.01em |
| Section title | 17 / 600 | `--ink` | sentence case (D-030: no uppercase section titles) |
| Section subtitle | 14.5 / 400 | `--ink-2` | regular, one line |
| Eyebrow | 11.5 / 500 | `--primary-text` | uppercase, tracking .08em — the only uppercase text |
| Field label / row label | 13 / 500 · 14.5 / 500 | `--ink-2` · `--ink` | sentence case |
| Field value | 14.5 / 500 | `--ink` | |
| Body | 14.5 / 400 | `--ink-2` | line-height 1.6 |
| Card title | 17 / 600 | `--ink` | |
| Meta / hint | 13 / 500 | `--ink-2` / `--ink-3` | at most one hint per group |
| Stat value | 22–28 / 800 | `--ink` | |
| "Not yet captured" | inherit / 400 | `--ink-3` | italic |

## Forms and actions (System Settings shape)
- **Grouped lists** `.group` > `.groupRow` (`.rowText` with `.rowLabel` + `.rowHint`, `.rowControl` on the right); `.groupTitle` above a group. Use for every settings pane.
- **One primary action** per screen state (`.btnPrimary`); secondary actions in a `⋯` `MenuButton` (`.menu` glass popover). Destructive actions are red: `.btnDanger` (text) and the `DangerButton` component for two-step confirms (red fill on the confirm step), `.menuItemDanger` in menus.
- **Pages fill the panel** (`.page` has no max-width); prose limits its own measure (`max-width: 76ch`). The Summary tab is always two columns (summary + a 400 pt aside). The Notes card is the first thing in the summary column, above Highlights, and `position: sticky` (`.notesPinned`, `--shadow-raised`, textarea capped at 24vh); the aside (Email, Attendees) is sticky as one block with `max-height: calc(100vh - 52px)` and its own scroll.
- Settings window (app-only): **fixed 780 × 580, not resizable** (System Settings); a glass sidebar of panes on the left (200 px), the pane on the right with a 22/700 title. Panes (D-109): App — General, AI, Accounts, Entities; Meetings — Meeting types, People & voices, Vocabulary; then Storage & backup, Advanced, About. AI shows only where text jobs run and what's ready; whatever is for tuning (speech and text models, search by meaning, agents, model checks) is a folded section of Advanced. The old ids `backup` and `agents` still open Storage & backup and Advanced (`shows` in `SETTINGS_TABS`). General starts with **Profile** (Your name) and **Meetings** (Everyone involved attends, On/Off), then **Modules** (Projects, CRM on/off). CRM settings and Projects settings stay in the main window (`/module-settings?tab=crm|projects`, linked from their rails).
- **Welcome** (`modules/onboarding`): a stepper whose **Your entity** step names your Default entity (made or renamed) and sets its logo and colour; one primary action in a sticky footer with Back; each step saves before moving on.
- **Upgrade** (`/upgrade`, `modules/upgrade`, D-100): the welcome's layout — before (what becomes the library), during (each step's progress), after (the report, the safety copy with Show in Finder), failure (data unchanged, Try again).

## Ghost classes (every dossier stylesheet includes them)
```css
.ghostCard { border: 0.5px dashed var(--hair); background: transparent; opacity: .55; }
.ghostText, .fieldMuted { font-style: italic; color: var(--ink-3); font-weight: 400; }
.ghostPill { background: transparent; border: 0.5px dashed var(--hair); color: var(--ink-3); font-style: italic; }
.ghostAvatar { border: 0.5px dashed var(--hair); background: transparent; }
```
Field sections always render every label; list sections render real items or 2–3 ghost cards. Omit a section only when the data *cannot* exist for that entity type.

## Section rhythm
Content panel padding 40 (`--space-7`). The main window is at least 1180 pt wide (D-036). Sections 48 apart (`.section`), subtitle 8 below the title and 24 above the content. Cards 24 padding. Grouped rows 16/24 padding, 56 min-height; `.groupTitle` 40 above / 12 below. Field grids 24 × 32. Tabs (`.segmented` under a page header) 40 above, 24 below. Sheets 32 padding, 24 gaps, 12 between actions. Settings panes 40 padding, title 32 below. Use these classes; never hand-tune a page's spacing.
Group divider: eyebrow "Group A · Name" + hairline; 40 px above, 24 px below. Field grid: 2 columns, 1 column when the content panel is ≤ 640 px wide. `.content-root` is a size container named `content`: write responsive rules as `@container content (…)` so they follow the panel (sidebar open or not), not the window. Cards: `--radius-card`, 0.5 px `--hair` border, `--surface` background, 24 px padding.

## Buttons (Apple capsules, 14.5 / 500)
- `.btnPrimary`: `--primary` fill, white text; hover `--primary-600`, pressed `--primary-700`. One per screen state.
- `.btnSecondary`: neutral — `--surface-2` fill, `--ink` text, inset hairline; hover a touch darker. Never tinted.
- `.btnGhost`: transparent, `--ink-2` text, hover `--surface-2`.
- `.btnDanger` / `.btnDangerFilled`: red text / red fill (two-step confirm via `DangerButton`).
All: radius `--button-shape` (pill), press `scale(.97)`, height 28 px (compact) / 32 px (default); focus ring `0 0 0 3px color-mix(in srgb, var(--focus) 35%, transparent)`. Segmented controls are a pill of pills (`--surface-2` track, `--surface` selected segment).

## Progress
Every AI job shows `AiProgress` (`modules/meetings/AiProgress.tsx`): a 4 pt bar (sweeping when there's no estimate yet), then "<stage> · m:ss · about N min left". `TranscriptionBar` (from Whisper's %), `SummaryBar` (token rate vs `expected_tokens`, or `expected_ms` before the first token). No spinner-only states for AI work.

## Agents
Every AI task is an agent with a guide (`modules/agents.rs`): Summary, Naming, Email, Corrections, Translation (Minutes is rule-based, no agent). A prompt = the guide (`library/brand/agents/` file or bundled default) + the fixed part the code needs. Tag the Ollama session with `.for_agent("<id>")` so Settings → Agents shows the last run. Never put the JSON shape or data-fence rules in the guide text.
- **Model per agent**: Summary, Email and Corrections each have a model select ("App default (model)" + installed models) and a hint line with runs and average time per model. Naming has no select — it runs inside the summary on the Summary model. Read a model with `agents::model_for` and pass it to `ollama::session`.
- **To-do list**: Action items render as tasks — "☐ **Owner** — task · due" (owner bold, due in `--ink-2`), tickable, stored as `- [ ] / - [x]`. Under the list a quiet hint names present attendees with no task ("No task for …"). There is no separate Next steps section in new summaries; old ones render theirs as tasks too.
- **Meeting format**: Discussion | One presenter as a `segmented` control plus a name input (`FormatField`), in Import audio and Start recording; on the meeting page a select in the facts row with an inline presenter input that saves on blur/Enter.
- **All people** card (aside, D-039): two lists — **Attendees** ("In the minutes"; red ⊖ to remove) and **Also involved** ("Not in the minutes"; green ⊕ to add, "Add all" as text) — each row the ⊖/⊕ at the start, the name (opens the inline editor) with its chips (a "You" chip marks the owner, a chip shows attendance other than Present), the role on a second, muted line. Focus returns to the moved person's control. Ticking sends `remember: false` and never shows the re-run banner.

## AI marker (the only gradient)
Every button that runs Whisper or Qwen: `className="btn … btnAi"` + `<SparkleIcon />` as its first child (`kernel/shell/icons.tsx`, Material Symbols `auto_awesome`), `aria-busy` while it is pending (the primary step button disappears once the job runs: the page shows its progress card instead). `.btnPrimary.btnAi` = gradient fill `--ai-gradient` (`--ai-from` blue-600 → `--ai-to` = `--primary`), white text; `.btnAi` alone = `--surface` with a 1 px gradient ring. AI-written content gets `<p className="fieldHint aiMark"><SparkleIcon /> Written by {model} · {date}</p>`. The one status use: the toolbar's AI activity capsule (`kernel/shell/AiActivity`, D-048) carries an `aiMark` sparkle while the AI works. No other element uses a gradient, and no non-AI action gets the sparkle.

## Player
`WaveformPlayer` (`modules/meetings/`): a `.glass` strip — 36 px orange play/pause, canvas waveform (2 px bars, 1 px gap; played = `--primary`, rest = `--ink-3` at 45 %; current transcript line = `--primary` band at 14 %; `role="slider"`, click/drag seeks, ← → 5 s), `m:ss / m:ss` tabular, ±10 s ghost buttons with Material `replay` glyphs, speed as a segmented control. Peaks come from `get_waveform` (`useWaveform`), never decoded in the webview. The `<audio>` element is hidden and owned by the caller.

## Dropdowns
Always a native `<select className="input">` — `components.css` makes it a 28 px capsule with its own chevron (`--chevron`, a data-URI SVG in two greys), hover tint, `width: auto` (100 % inside `.field`). No custom select component; no per-page overrides.

## Record
One control: `.btn.btnRecord` (red `--status-negative` fill, white; a `.recordDot` before the label) — the toolbar button when idle and the dialog's Start recording. No sidebar entry. Red is for record and destructive only — with one exception (D-034): Apple's list-editing controls in All people, a red ⊖ / green ⊕ (`--status-negative` / `--status-positive` 18 px disc in a 28 px hit area, at the start of the row; glyph white in light, dark in dark), which move people between Attendees and Also involved — reversible, so one click and no confirm.

## Tasks (D-042)
Sidebar **Tasks** right below Live (checklist icon) with the count due today or overdue. The page, one scroll: the "Add a task" field (Enter adds, focus stays), then **Today** (overdue dates in `--status-negative` text), **Upcoming**, **No date**, **Completed (n)** collapsed. A row: circle checkbox, the title (click to edit in place), the due chip on the right with a menu (Today, Tomorrow, Next week, Pick a date…, Remove date), just left of it the priority chip — the two in fixed slots (`.prioritySlot` as wide as "!!!", `.dueSlot` ≥ 96 px, chip at its start) so marks and dates form columns down the list — (Reminders' levels: `!` / `!!` / `!!!` in `--primary-text` 600 — never red, red is overdue; a ghost `!` on hover/focus when none; menu High, Medium, Low, None; muted when done), Delete via `DangerButton`; Today and No date list the highest priority first, Upcoming by day, then priority; a second line for the meeting link, an unparsed phrase ("said “end of month”") and the AI marker on tasks the agent added. Others' items read "Minh: …". In a summary, each action item ends with a quiet `btnGhost btnCompact` "Add to Tasks" → "In Tasks".

## Live (D-041, D-043)
Sidebar **Live** right below Meetings (speech-bubble icon, never red). The page: idle = title, one line, red "Start live translation" (it records) over the two-column structure with ghost rows. **Start sheet** (live mode of the Start dialog), each choice remembered per Mac when Start is pressed: **Keep** — Save as a meeting | Quick translation (no title, no meeting type); **Languages** — Tiếng Việt → English | English → Tiếng Việt | Both ways; **Format** — Discussion ("Your microphone and the call become separate lines — use headphones.") | One presenter (+ name; "Longer lines, read as paragraphs."). Live = the title ("Quick translation" when nothing is saved), chips: the languages (`.chipPrimary`), the format (neutral, "One presenter · Minh"), "Not saved" (neutral, quick only); one status word as plain text; A−/A+ (3 steps, per-Mac); from 3 dropped microphone copies, the `fieldHint` "Your microphone hears the call — use headphones." `TranscriptView` in two columns (`64px 1fr 1fr`, heads aligned on their baselines; titles by direction: Tiếng Việt | English, English | Tiếng Việt, Said | Translation for both ways; AI marker on the translation head; the cell `ghostText` "Translating…" until it lands). **Rows**: in a discussion, at each change of speaker a label under the time — **You** neutral `.chip`, **Them** `.chipPrimary`, text always shown; in a presentation, paragraphs (a line starting < 1.5 s after the previous one ends continues it: no top padding, time hidden until hover); both ways, a small outlined "VI" / "EN" tag before each line. **Clarity**, in words not colour only: unclear = the said text dotted-underlined + an "Unclear" chip (tooltip why) and the translation cell `ghostText` "Not translated (unclear)"; uncertain = the translation muted + a small "May be inaccurate" chip. **Quick translation**: lines come from memory (`live_lines`, polled each second while it runs); after Stop — from any page, or when it ends by itself — the Live page shows it read-only, with Copy all (both columns as text, gaps in words) and New session (`btnRecord btnCompact`, opens the start sheet), then "Not saved — nothing of this session is kept after you quit New Dawn or start another one." Follow the newest line while the user is at the bottom; scrolled up → a "↓ Latest" capsule. Pause/Stop stay on the pill ("Finishing…" while a quick session drains). Never rewrite a shown line.

## Minutes sent and a meeting's project (D-110)
**Minutes sent** is one component, `MinutesSentTick` (`modules/meetings/`): a native checkbox with its label ("Minutes sent · 29 Dec"), only on a summarised meeting; `compact` (the checkbox alone, label as `aria-label`) in a row, where it sits in its own 40 pt slot at the row's right outside the row's link (`.row` = `div` > `Link.rowLink` + `span.rowTick`), so ticking never opens the meeting. Places: the meeting's facts row, each Meetings row, Today's **Minutes to send** and a project's Meetings. The Meetings sidebar row counts the meetings to send. **Project** is a native select (`ProjectPicker`: No project + the projects not done) in the meeting's facts row, shown only when Projects is on; a meeting's row shows its project as a neutral chip.

## Projects → Inbox: Emails · Notices (D-110)
The Inbox page starts with a `segmented` control, Emails (default, no `tab`) · Notices (`tab=notices|mentions`). Emails: the read buttons (Mail's selected message, Open an .eml file…), the mailbox status with Refresh (or "Set up New Dawn's mailbox…" to Settings → Accounts), All · Not in a project, then `EmailCard`s (subject toggles the text; unread = an orange 8 pt dot; Read with AI as `btnAi` when the agent hasn't read it; a project select to file it). A project's **Emails** rail part: its forwarding address (`local+IDENTIFIER@domain`, Copy), Add .eml files… (also a drop target), its conversations as cards (by bare subject, newest first; ⋯ Move to / Remove from project).

## Menus
`MenuButton` → `.glass.menu`: macOS menu geometry — 5 px inset, 10 px radius, rows 24 px / 13 px / 10 px side padding / 5 px radius, hover and keyboard focus = `--focus` (system accent) fill with white text, `.menuSeparator` hairline with 5 px / 10 px margins, min-width 180. Danger rows red text.

## Two levels, two places (D-088, D-089)
The **sidebar** holds the app's modules, one row each — Today · Meetings · Live · Tasks · Projects · CRM (no Email since 0.13.9: emails are in Projects → Inbox, D-110) — then Favorites (pins from any module, folded past 8), Settings, Collapse. Nothing below a module goes in the sidebar; count badges only for what needs you. A module with more than five destinations gets a **module rail**: `kernel/shell/ModuleRail.tsx` (`RailGroup`, `RailLink`, `RailMark`), 220 pt at the left of the content panel, `--surface-2`, 0.5 px hairline at its right, sticky with its own scroll, rows like the sidebar's (28 pt, `--radius-control`, active = `--primary-tint`), group labels 11.5/600 uppercase `--ink-3`. It follows the sidebar's icon mode (44 pt, icons/marks with tooltips) and hides with it. A route asks for its rail with `staticData.rail`; `AppLayout` renders it into `ContentRoot`'s first column; the page column keeps the 40 px padding and is the `content` size container. Modules with one page (Today, Meetings, Live, Tasks) have no rail.

## Page grammar (D-090, D-092)
Every page: `PageHeader` (`kernel/shell/PageHeader.tsx`) — eyebrow · title · meta · actions (one `.btnPrimary`; the rest in a `MenuButton` ⋯). The **eyebrow** is the module or the parent ("Projects", "CRM", "Meetings", "Person"), and none where it would repeat the title; Today keeps its date. Under the header **one control row** (`.toolbar`-style flex row: a segmented view switcher of 2–5 choices · Filters · Display · ⋯ · primary action), with set filters as chips on the line beneath; Group by / Order by live inside Display. The toolbar's search field is the module's (placeholder says which); pages never add a second search box. **Chips** are one set: `chip` + `chipNeutral` / `chipPrimary` / `chipPositive` / `chipWarning` / `chipNegative` — never a module-local colour. Rails so far: Projects, CRM. A page with a name of its own (a project, a record, a meeting) calls `usePageTitle(name)` so the toolbar shows it.

## Sidebar & toolbar
Sidebar 240 px, transparent (native glass behind), seven module rows (D-088); **icon rail 76 px** (icons + tooltips) and hidden are the other states. Default "auto": rail below a 1280 pt window, labels above; ⟨⟨/⟩⟩ at the bottom and ⌃⌘S pick one (remembered per Mac), ⌥⌘S hides. Icons are inline SVG in `kernel/shell/icons.tsx` (16 pt, 1.6 stroke, currentColor). Items 28 px tall, radius `--radius-control`, 12 px side padding; active item `--primary-100` background with `--primary-800` text, weight 500 (dark: `--primary-400` at 22 % over the glass / `--primary-200` text). Section labels 11/700 uppercase `--ink-3`.
Toolbar 52 px, unified, transparent, `data-tauri-drag-region="deep"`; left: back/forward (‹ ›, ⌘[ / ⌘]) + page title 15.5/600 + breadcrumb (hidden when narrow); centre: the meetings search field (a capsule; ⌘K is the command menu, D-064); right: Record control — ● pill (`--status-negative` dot, elapsed `mm:ss`, 5-bar level meter), becomes ■ while recording. Traffic lights sit inside the toolbar's left padding.

## Drawer (AI companion)
Right-side, 480 px at ≥ 1200 px else 420 px, full width < 720 px; `.glass`; ESC and backdrop close; focus trapped; streams text; footer shows model · tokens · time from `ai_log`. Opened with ⌘J.

## Status pills
Height 20 px, radius `--radius-chip`, 11/500. Positive = `--status-positive` on 12 % tint; warning / negative likewise; neutral = `--ink-2` on `--surface-2`; orange-tagged (`.chipPrimary`) = `--primary-800` on `--primary-100`. A meeting's status chip (`StatusChip`): done (Transcribed, Summarised) = positive, **in progress (Transcribing, Summarising) = warning yellow**, Failed = negative, the rest (Recording, Not transcribed) neutral.

## Motion
150 ms ease-out for hover/open; 220 ms for drawer/popovers; none under `prefers-reduced-motion`.
