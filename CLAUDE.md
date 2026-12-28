# New Dawn

Native macOS personal workspace for a professional who works across several companies. One app, **one library** (0.13.0, D-100): each meeting carries one **entity** — what it's about, usually a company — and each entity holds its own **brand**, the look of the documents it makes, like an email signature (D-097, D-102, D-103). There are no workspaces. **v1 is the meeting machine**: record a call (mic + system audio — or, given a Google Meet / Teams link, a **notetaker** that joins the meeting and records it itself, without the Mac's mic or sound, D-096) → full transcript after Stop → detailed executive summary (email body) → meeting minutes edited on A4 sheets in the entity's brand and printed to PDF (D-099). **All AI runs locally** (Whisper for speech, Qwen via Ollama for text) — unless the owner chooses **Claude or Gemini** for the text jobs with their own key (0.13.5, D-107; audio and Live translation stay on the Mac) — kept simple: one speech model, one text model, never concurrent — except a **Live** session (0.7.2, D-041), which keeps Whisper and the fast text model loaded together and holds the AI queue until Stop. A simple **Tasks** list (0.7.3, D-042) is fed by meeting action items; the cockpit, notes and knowledge come later.

This file is the source of truth for how to work on this codebase. Read it at the start of every session, then `docs/plan.md` (v6, one library — release by release in `docs/plan-v6-releases.md`; v5 is `docs/plan-v5.md`, v4 `docs/plan-v4.md`, v3 `docs/plan-v3.md`, v2 `docs/plan-v2.md`). For AI features also read `docs/ai-engine.md`; when porting audio/transcription read `docs/meetily-teardown.md` and the reference code at `../Ref/meetily`; for the minutes document read `docs/document-export.md`. The build prompts live in `docs/playbook.md` (v2).

---

## Stack
- **App**: Tauri 2 (Rust engine) + React 19 + TypeScript strict + Vite. pnpm.
- **UI styling**: plain CSS modules + CSS variables. NO Tailwind, NO CSS-in-JS.
- **Typeface**: DM Sans (Majoris; bundled via `@fontsource-variable/dm-sans`) for everything inside the window; never introduce another UI typeface. A brand's heading and body fonts apply **only to the minutes canvas and its PDF**, never to the UI.
- **Native look**: real Liquid Glass shell on macOS 26+ via the `window-vibrancy` crate (`apply_liquid_glass`), `apply_vibrancy` fallback on older macOS.
- **Database**: SQLite via `sqlx` (runtime-tokio). `registry.db` for app settings + `library.db` for everything else (D-100; the old `workspaces/<slug>/workspace.db` files are read only by the upgrade, `kernel/upgrade.rs`). Two migration sets: `src-tauri/migrations/registry/` and `src-tauri/migrations/library/`.
- **Minutes**: TipTap JSON (`minutes`, `minutes_version`) on A4 sheets in the canvas (`src/modules/minutes/`), printed to PDF by the bundled `newdawn-pdf` helper (WebKit's print operation, `src-tauri/helpers/pdf.swift`, built by `build.rs`; D-099). No DOCX.
- **Search**: SQLite FTS5; later `sqlite-vec`.
- **AI (keep it simple, like Meetily)**: `whisper-rs` (metal) compiled in, model `large-v3-turbo`; Qwen through Ollama at `http://localhost:11434` (`/api/chat`, streaming, `options.num_ctx` always set), model `qwen3.5:9b` with thinking ON. Four capabilities: `transcribe()`, `complete()`, `translate()` and `diarize()` — `translate()` is Apple's on-device Translation framework through the bundled `newdawn-translate` helper (`src-tauri/helpers/translate.swift`, built by `build.rs`), not a model of ours, and it takes no queue turn (D-046); `diarize()` (who spoke, D-093, D-094) is FluidAudio on the Neural Engine through the bundled `newdawn-voices` helper (`src-tauri/helpers/voices`, FluidAudio a pinned git submodule, built by `build.rs`; pyannote community-1 models bundled in `resources/models/voices`) — batch after a transcription, line by line in a Live session — and takes no queue turn either. Whisper and Qwen jobs run one at a time. Text jobs go to **Claude or Gemini** only when the owner chooses one in Settings → Models (D-107): one choice app-wide (`registry` setting `ai_provider`), `TextSession` routes there (`kernel/ai/cloud/`; Claude through the official `anthropic` crate, Gemini 3.8 Flash by REST), never Live; Opus/Sonnet/Flash read a meeting in one call (`modules/meetings/extract/oneread.rs`) that also answers the naming, email and tasks agents (D-108), Haiku in 8k-token windows; the keys in `cloud-keys.json` (0600), never a database, backup or log.
- **Recorder**: `cpal` (mic) + `cidre` Core Audio process tap (system audio) + `rubato` mixer → incremental WAV. Transcription is a batch job after Stop — except a **Live** session (D-041): the mixer offers each 600 ms window (the mix, and the microphone and the call apart) to `kernel/ai/live.rs` over a bounded channel; it cuts utterances with the VAD (in a discussion the microphone and the call separately, D-043), transcribes each (Vietnamese, English or both ways) and translates it into the other language, writing lines as they arrive — into the meeting, or only into memory for a quick translation.
- **Bridge**: `tauri-specta` generates `src/bindings.ts` from Rust commands. UI calls commands only through `src/kernel/bridge/`.
- **Identity**: product name "New Dawn", bundle id `co.majorisdigital.newdawn`. Never change the bundle id.

## Workflow
THINK → ALIGN → SEE → BUILD. On every prompt: summarise the plan in ≤ 10 bullets and wait for "go" before writing code. Prefer SURGICAL changes; if you want to rewrite a working file, ask first.
Bridge between sessions: `LAST_BUILD.md` (what was built, manual steps) and `DECISIONS.md` (D-001… with rationale). Update both at the end of every build.

## Architecture rules (non-negotiable)
1. **Everything data goes through `kernel/hub.rs` (`Hub`)**, which holds the registry and the one library pool (`hub.pool()`). No module opens a database file (`kernel/upgrade.rs` excepted: it reads the old workspace files to make the library). There are no slugs and no workspaces in the code (D-101); the old `workspaces/<slug>/` folders on disk are only read (by the upgrade, the storage report and the old recordings' paths).
2. **Everything AI goes through `kernel/ai/`.** No feature calls Ollama, Whisper, the translation helper, Claude or Gemini directly. `ai/` owns the two models, the cloud route (`ai/cloud/`, D-107), the translator, a sequential job queue (one Whisper/Qwen job at a time), streaming and `ai_log`.
3. **No network except `localhost`** — with four exceptions: `src-tauri/src/kernel/ai/models.rs` downloads model files from `huggingface.co` (redirects only to its `*.hf.co` CDN) at a pinned commit, only when the user clicks Download, SHA-256 verified (D-014); and the notetaker (D-096) opens the owner's own Google Meet / Teams link in the installed Chrome, with its own profile, driven by New Dawn through a pipe (no port) — `kernel/bot/` never talks to the network itself; and the owner's calendar links (D-104): `src-tauri/src/kernel/calendar/fetch.rs` alone downloads each pasted private iCal link (HTTPS GET, `calendar.google.com` and Outlook's hosts only, redirects only within them, 10 MB cap) when the app opens, when the Mac wakes and on Refresh; and Claude or Gemini (D-107): only `src-tauri/src/kernel/ai/cloud/` may reach `api.anthropic.com` (through the SDK) and `generativelanguage.googleapis.com`, only when the owner chose that provider with their own key. `scripts/check-localhost-only.sh` must pass: only `localhost`/`127.0.0.1` URLs in `src-tauri/src` and `src` (documentation links in comments and those files excepted).
4. **The recorder never blocks the UI.** Audio callbacks push into bounded channels; everything else is async tasks.
5. **Thin commands.** `#[tauri::command]` functions in `commands/` validate input and call a module; they contain no logic.
6. **One error type** (`error.rs`, `AppError`), every command returns `Result<T, AppError>`; errors serialise to `{ code, message }`.
7. **Migrations are append-only**; the `migration-safety` agent reviews any migration before it runs.

## Design rules
- **Apple owns the shell and the controls; Majoris owns the palette and type (D-033).** Window background, sidebar and toolbar are native glass (window is `transparent: true`, body transparent); buttons, segmented controls, search and menus are capsules. The content area paints a near-solid surface over the glass (`--canvas` at ~92 % under normal transparency, 100 % under `prefers-reduced-transparency`). Colours and type come from the Majoris Design System: Slate neutrals, **orange as the one primary** (`--primary`, 500 fills / 600 hover / 700 pressed and text), green / yellow / red status.
- **Brand values style only the document canvas (D-098, D-103).** Each entity holds its brand (`brand.tokens_json`, schema 3, one row per entity; its files in `library/brands/<id>/`), edited in the entity page's Brand section; it feeds the minutes canvas, that page's first page and the PDF — through `.ndDoc`-scoped variables (`src/modules/minutes/docStyle.ts`) — and nothing else. No `:root` variable is ever set from a brand. The look chain: the minutes' Styled as → the meeting's entity → the Default entity → the plain look. **Meeting types** (name, language, default, and a **template**: the sections, order, titles and lengths of the summary and the minutes alike, D-106) shape both; the minutes are the summary's sections between their facts, attendees, circulation and signatures.
- **Tint sparingly.** Orange on the primary button, the active sidebar item, chips, eyebrows, progress and links — never a wash over glass, never on secondary buttons.
- **System settings win**: dark mode via `prefers-color-scheme`; accent colour via `AccentColor` for selection/focus; `prefers-reduced-transparency` turns all CSS glass solid; `prefers-reduced-motion` disables transitions.
- **Golden Gate shape**: edge-to-edge sidebar, unified toolbar, a single corner radius for the window and major panels, overlay title bar with hidden title.
- **Transparency pattern (ghost sections)**: every dossier/detail section always renders its structure; empty fields show "Not yet captured", empty lists show 2–3 dashed ghost cards. Never hide a section because it's empty (type-conditional sections excepted).
- **Spacing rhythm** 8 / 12 / 16 / 24; hairlines 0.5 px; sizes and classes in the `newdawn-ui-patterns` skill.

## Code patterns
- Rust: modules under `src-tauri/src/{kernel,recorder,modules,commands}`; `anyhow` internally, `AppError` at the boundary; `tracing` for logs; `Arc<RwLock<_>>` for shared state, `AtomicBool` for flags; `tokio::sync::mpsc` **bounded** channels.
- TS: feature folders under `src/modules/<feature>/`; TanStack Router for pages; TanStack Query around bridge calls; local `useState` only — no global state libraries; URL state for filters/tabs.
- Naming: components PascalCase, helpers camelCase verb-first, constants SCREAMING_SNAKE, files match export names.
- No `any`. Use generated types from `src/bindings.ts`.

## Database conventions
- ids: text UUID v7; every table has `created_at`, `updated_at` (ISO-8601 text, UTC).
- JSON columns only for genuinely nested data; arrays as JSON text; FTS5 virtual tables kept in sync by triggers.
- `PRAGMA journal_mode=WAL; foreign_keys=ON;` on every pool. Checkpoint and close pools on exit.
- Adding schema: `sqlx migrate add <name> --source src-tauri/migrations/<registry|library>` → review with the `migration-safety` agent → migrations run automatically on open.

## Never do
- No cloud AI but Claude or Gemini chosen by the owner with their own key (`kernel/ai/cloud/`, D-107; keys only in `cloud-keys.json`), no telemetry, no network beyond localhost (model downloads in `kernel/ai/models.rs`, the notetaker's Chrome opening the owner's meeting link and `kernel/calendar/fetch.rs` reading the owner's calendar links excepted, rule 3).
- No Tailwind / CSS-in-JS / other fonts / global state libraries / `any`.
- No direct DB or AI calls outside the hub and gateway.
- No unbounded channels in the recorder. No blocking calls on the main thread (all `window-vibrancy` calls happen on the main thread via `app.run_on_main_thread`).
- No destructive migrations without explicit confirmation. No rewriting working files when a small change suffices.
- No "coming soon" empty cards — render the structure.

## After every build
1. `cargo check` (in `src-tauri`) and `pnpm tsc --noEmit` — clean.
2. `pnpm tauri dev` — open the screen you built; for UI, check light + dark and Reduce Transparency on.
3. Update `LAST_BUILD.md` (what changed, manual steps, env/config changes).
4. Add `DECISIONS.md` entries for any architectural choice.
5. Run the `architect-reviewer` agent on changed files; `migration-safety` if schema changed.
6. Run `/build-check`.

## Key files
- `src-tauri/src/lib.rs` — app setup, plugins, menu, glass, hub, gateway state (`main.rs` only calls `run()`)
- `src-tauri/src/kernel/registry.rs`, `hub.rs`, `upgrade.rs` (workspaces → the library, D-100), `backup.rs`, `glass.rs`, `menu.rs`, `tray.rs`, `windows.rs`, `permissions.rs`, `owner_file.rs` (the owner-only secrets files: calendar links, AI keys)
- `src-tauri/src/kernel/ai/{ollama,whisper,queue,log,live,days,translate,speakers}.rs`, `src-tauri/src/kernel/ai/cloud/{mod,claude,gemini}.rs` (Claude or Gemini, D-107), `src-tauri/helpers/translate.swift`, `src-tauri/helpers/voices/` (Package.swift, Sources/main.swift; FluidAudio submodule — `git submodule update --init`), `src-tauri/src/kernel/brand/{brands,tokens,logo}.rs` (brands as data, D-098), `src-tauri/src/kernel/export/{model,pdf}.rs` + `src-tauri/helpers/pdf.swift` (the PDF, D-099), `src-tauri/src/kernel/profile.rs` (the owner; title and organisation from the meeting's brand), `src-tauri/src/modules/owner_voice.rs` + `src-tauri/src/recorder/voice_sample.rs` (the owner's recorded voice, D-095), `src-tauri/src/kernel/bot/{cdp,session}.rs` + `src-tauri/resources/bot/{capture,meet,teams}.js` (the notetaker, D-096; `docs/plan-bot.md`), `src-tauri/src/kernel/calendar/{mod,fetch,ics}.rs` (upcoming meetings from calendar links, D-104; the links in `calendar-links.json`, never in a database)
- `src-tauri/src/recorder/{session,mic,system_tap,mixer,saver}.rs`, `src-tauri/src/modules/meetings/{transcribe,summarise,extract,extract/oneread,templates,email,translations,speakers,minutes_doc,types}.rs`, `src-tauri/src/modules/{entities,meeting_people,people}.rs` (entities, who is in which meeting, people's derived entities — D-097, D-102)
- `src-tauri/src/modules/*.rs`, `src-tauri/src/commands/*.rs`
- `src/kernel/{shell,bridge,editor,format,charts}/`, `src/modules/{meetings,minutes,entities,upgrade,live,tasks,onboarding,recorder,models,settings,module-settings}/` (`minutes/`: canvas, `paginate.ts`, `print.ts`, `docStyle.ts`, `rows.ts`, `footer.ts`; check with `node --experimental-strip-types scripts/check-{paginate,rows,footer}.ts`; `entities/`: the entity page with its Brand section), `src/styles/{base,tokens}.css`
- `brands/<slug>/` the old schema-v2 brand packs (bundled; only the logo tests read them now — a library's brands start empty, D-103); `src-tauri/resources/fonts/` the bundled document fonts; `schemas/` dossier schemas
