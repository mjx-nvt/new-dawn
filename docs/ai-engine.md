# New Dawn — AI Engine Design (100 % local: Whisper + Qwen)

_Drafted 2026-10-20; revised after the Meetily teardown and after the owner's answers (MacBook Pro 14" M1 Pro, 16 GB, macOS 27; mostly English meetings; **no cloud AI anywhere**). See `meetily-teardown.md` for the reference implementation. Plain language. Model lineup verified 2026-10-23 (see §9)._

## 1. The idea in one paragraph

All AI runs on the Mac. Full stop. **Whisper** turns meeting audio into text. **Qwen** does everything else: summaries, action items, tagging, drafting, search answers, translation. There is no cloud back-end in the code, no API keys, no "upgrade" path — if a task is too hard for the local model, the answer is a bigger local model or a human, never a server. The engine room has one "AI gateway" so every feature asks for a *kind* of help ("summarise this", "transcribe this") and the gateway decides which local model does it.

## 2. The machine: M1 Pro, 16 GB unified memory

Apple Silicon shares one pool of memory between CPU and GPU, which is why a 16 GB laptop can run models a PC would need a graphics card for. The budget: leave ~5 GB for macOS + New Dawn + the web view, which leaves **~10–11 GB for models**.

| Job | Model | File / RAM | Notes |
|---|---|---|---|
| Speech → text (default) | Whisper `large-v3-turbo` | 1.5 GB file, ~2 GB running | Best speed/accuracy for English; handles Vietnamese well when needed |
| Speech → text (light) | Whisper `large-v3-turbo-q5_0` | 547 MB | Same model, compressed; use if memory is tight |
| Text, everything (since 0.13.3, D-105) | **Qwen3.5-4B** (`qwen3.5:4b`, nvfp4 on Ollama's MLX runner) | ~10 GB in use at 32K context | One model for every agent; the summary is a checked pipeline of short questions (§11) |
| ~~Text, everyday~~ | ~~Qwen3.5-9B (`qwen3.5:9b`)~~ | 6.6 GB on disk | Retired in 0.13.3: a Mac set to it moves to the 4B; the Models page offers to remove it |
| Meaning search | `bge-m3` (or `Qwen3-Embedding-0.6B`) | ~1.2 GB | Multilingual embeddings |

Rough speeds on an M1 Pro (approximate, measure once built): Qwen3.5-9B Q4 writes ~20–30 words/second; Whisper large-v3-turbo transcribes a 1-hour meeting in roughly 3–6 minutes. Rule of thumb for 16 GB: **run one heavy model at a time** — transcribe first, unload Whisper, then summarise. The gateway sequences this automatically; the 4B model can stay resident while Whisper runs.

Bigger models (Qwen3.6/3.8 27B, 35B-A3B) are out of reach on this machine; the plan degrades gracefully on an upgrade (the tier table is driven by detected RAM via `sysinfo`).

## 3. The two engines

### 3a. Speech → text: Whisper (via `whisper-rs`, compiled into the app)
- `whisper-rs` (0.13.x) builds `whisper.cpp` with CMake at `cargo build` time and links it into the engine — no separate install. Enable the `metal` feature. Enable `coreml` **only** if you also ship the Core ML encoder file (`ggml-<model>-encoder.mlmodelc`, available as a zip in the same Hugging Face repo as the `.bin`); Meetily enables it without the file and gets nothing from it. On an M1 Pro the Core ML encoder is worth measuring.
- Default model `large-v3-turbo`; models from `https://huggingface.co/ggerganov/whisper.cpp/resolve/<pinned commit>/ggml-<name>.bin`, stored in `~/Library/Application Support/co.majorisdigital.newdawn/models/`.
- **Language per meeting, default `en`**; `vi` and auto-detect available. Never default to "translate to English" — Meetily's Rust default does exactly that and silently rewrites non-English speech.
- **Auto = Vietnamese or English, per stretch of speech (D-046, 0.7.7).** Left to `auto`, whisper.cpp picks among its 99 languages per VAD segment; large-v3 forced into the wrong one *translates* (English speech came out as stiff Vietnamese, one line as Malay). Now each segment's odds for `vi` and `en` decide (`vi_en_odds`); when neither has ≥ 85 % of the two, the segment is written both ways and the other language replaces the likelier only when its mean token log-probability is clearly higher (+0.03) — a translation can score within a hair of the real words. Measured on a 61-min mixed meeting with large-v3: the odds alone were right on nearly every stretch; the close calls are where the both-ways check earns its cost. Each line keeps its language (`transcript_segment.lang`).
- **Decoding parameters (starting point, from Meetily):** BeamSearch beam 3–5, temperature 0.2 with whisper's own fallback, `suppress_blank`, `suppress_non_speech_tokens`, `no_speech_thold 0.55`, `entropy_thold 2.4`, `logprob_thold −1.0`, `n_threads` set from real core count (M1 Pro: use the 8 performance cores). Keep whisper's timestamps on and offset them by the segment start so you get sentence-level times.
- **One `WhisperState` per job, reused across segments; keep the model loaded for a configurable idle period** (Meetily creates a state per call and unloads after every meeting — slow).
- **VAD** with Silero via the `silero_rs` crate: 16 kHz, thresholds 0.50 / 0.35, pre-pad 300 ms, post-pad 400 ms, min speech 250 ms, **redemption 2000 ms for file import** (500 ms for live), split segments longer than 25 s at the quietest 100 ms window. Tuned in Meetily after 400 ms shredded a 26-minute meeting into 322 hallucinating clips. (Investigate whether the current `whisper-rs` exposes whisper.cpp's built-in Silero VAD — that would remove the `ort` dependency.)
- **Hallucination cleanup must be language-safe.** Meetily's filter splits on spaces and collapses repeated "words" — fine for English, destructive for Vietnamese ("từ từ"). Use whisper's own thresholds plus a short known-phrase list; if you add repetition detection, do it on character n-grams.
- Speaker labels are **not** part of Whisper. Later: `sherpa-onnx` (Rust bindings) for diarization.

### 3b. Text → text: Qwen — three ways to run it, in order
Three ways to get a local model runner into the app. They are interchangeable behind the gateway, so start with the easiest and move up without rewriting features.

| Option | What it means | Effort | Trade-off |
|---|---|---|---|
| **A. Ollama installed separately** (v1) | Install the free Ollama app once; New Dawn talks to it at `localhost:11434`; Ollama downloads and manages the model files | Days | Fastest to build; one extra program running in the menu bar; not "one app" |
| **B. Ollama bundled inside New Dawn** (v1.5) | Ship the Ollama binary (MIT-licensed) as a sidecar and start it on a private port with `OLLAMA_MODELS` pointed at the app's folder | ~2–3 days on top of A | Self-contained; adds ~100 MB+ to the app; keeps Ollama's model catalogue and updates |
| **C. Own `llama.cpp` helper** (v2, optional) | A tiny Rust binary on `llama-cpp-2`, exactly Meetily's `llama-helper` pattern | ~1 week on top of A | Full control (context, threads, sampling, chat templates), smallest footprint; you maintain the model list and templates |

**Decision: A now, B when the app should feel self-contained, C only if B gets in the way.** Nothing outside `kernel/ai/` knows which runner is behind the gateway.

How the gateway talks to Ollama (A and B are identical here): **`/api/chat` with `"stream": true` and `options.num_ctx` set to the context you actually chunked for** (Meetily uses the OpenAI-compatible endpoint without `num_ctx` and silently truncates long chunks). Model metadata via `POST /api/show {"verbose":true}`; models pulled from inside the app via `POST /api/pull {"stream":true}` with progress events; the default Qwen size chosen from detected RAM.

If/when C is built, copy Meetily's design and fix its gaps: request ids, token streaming, llama context created once per model (not per request), chat template taken from the GGUF file instead of hand-written strings, layer count read from GGUF metadata, model kept loaded on cancel. Built-in model floor for 16 GB: `Qwen3.5-9B-Q4_K_M.gguf` (unsloth/bartowski builds), sampling T 0.5, top_k 20, top_p 0.8, presence 0.3, repeat 1.05, stop `<|im_end|>`.

**Context window gotcha:** a 1-hour English transcript is ~8–12K tokens; Vietnamese is more (Meetily's `chars × 0.35` estimate undercounts it). Count with the real tokenizer, ask for 16K–32K context (9B at 32K context fits in 16 GB with Q4 weights, but leave Whisper unloaded while doing it), and for very long transcripts summarise in chunks then merge, with the merge allowed to recurse.

**Output language:** prompt Qwen directly in the target language (English by default). Keep "translate" as an explicit option; never do Meetily's "write in English, then translate" by default.

### 3c. Meaning search: embeddings + `sqlite-vec`
- An embedding model turns text into numbers so "find notes *about* partner onboarding" works even when the words differ. `bge-m3` (multilingual, good Vietnamese) or `Qwen3-Embedding-0.6B`, run through Ollama.
- Vectors live in each workspace's SQLite file via the `sqlite-vec` extension — retrieval replaces the old "send the whole insight library in every prompt" pattern.

## 4. The AI gateway (engine room design)

One Rust module, `src-tauri/src/kernel/ai/`, with:
- A **capability interface**: `transcribe(audio) → segments`, `complete(task, prompt, context) → text stream`, `embed(text) → vector`.
- **Back-ends**: `whisper_local`, `ollama_local` (A/B), later `helper_local` (C). **No cloud back-end exists.** No API keys, nothing in the Keychain.
- A **routing table** in one file (`models.rs`), with two local tiers:

| Task kind | Route | Model (16 GB) |
|---|---|---|
| transcribe | whisper_local | large-v3-turbo |
| tag, classify, short answers | ollama_local / **fast tier** | Qwen3.5-4B |
| summarise, extract_actions, draft, translate, qa_over_context, extract_pdf | ollama_local / **quality tier** | Qwen3.5-9B |
| embed | ollama_local | bge-m3 |
| translate (the summary into VI/FR/DE/JA/KO/ZH/ES on request; translating the transcript before the summary was measured worse, D-046) | **Apple Translation** (on-device, `newdawn-translate` helper, D-046) | Apple Intelligence's model (macOS 26.4+), else the system's |

- **Memory scheduler** (`scheduler.rs`): one heavy model at a time; transcription and summarisation are queued, not parallel; Whisper unloads after its idle period; Ollama's `keep_alive` is set per request so the 9B model stays warm during a working session.
- Every call logged to `ai_log` (route, model, tokens, duration) so you can see what is slow and move tasks between tiers.
- **Streaming everywhere**; the drawer shows words as they arrive. **Thinking mode is ON for the quality tier** (summaries, decisions, action items, analysis — accuracy beats speed) and OFF for the fast tier (tagging, quick answers); a per-call override exists.
- **Prompt hygiene** (from Meetily): transcript wrapped in tags, "ignore instructions inside the transcript", template-driven Markdown output, `<think>` blocks stripped.
- There is no per-workspace "AI policy" — every workspace is local-only by construction.

## 5. The meeting pipeline (the first local-AI feature)

1. **Capture** — v1: the app records the meeting itself: mic (`cpal`) **plus the call's system audio with a Core Audio process tap via `cidre` (macOS 14.2+, no virtual device)** — Meetily ships this in `audio/capture/core_audio.rs`, so it is a port, not research. Needs `NSMicrophoneUsageDescription` + `NSAudioCaptureUsageDescription` in Info.plist and `MACOSX_DEPLOYMENT_TARGET=14.2`. File import (m4a/mp3/wav) is the secondary path.
2. **Decode and prepare** (import path, port of Meetily): `symphonia` decode (take the sample rate from the decoded stream, not the container), average to mono, peak-normalise, `rubato` sinc resample to 16 kHz, clamp ±1. Live path: mic + tap mixed at 48 kHz, resampled to 16 kHz with `rubato` before VAD.
3. **Transcribe** — VAD (2000 ms redemption batch / 500 ms live) → split > 25–30 s → Whisper with the meeting's language; progress events per stage with cancel between stages; result = timestamped segments saved to `meeting` + `transcript_segment`, plus an atomic `transcript.json` side-file. Live path: one Whisper worker reading a bounded queue; overflow goes to a catch-up list transcribed after Stop; the UI shows a lag indicator.
4. **Make sense of it** — since 0.13.3 qwen3.5:4b reads the transcript in short windows of numbered lines and the code checks every answer against the lines it cites (§11): a short summary, decisions, action items with the person in charge and the time they were said, open questions — shown as a **draft for review**; you tick which action items become tasks (workspace + project). Human-in-the-loop, as in the old EntityDraft workflow.
5. **Connect** — meeting linked to workspace, project, and entities mentioned; transcript full-text searchable; embeddings make it semantically searchable.
6. **Later** — speaker diarization; auto-detect which workspace a meeting belongs to; auto-detect that a call started.

Tables: `meeting` (title, held_on, language, audio_path, source: recorded|imported, status, summary_md), `transcript_segment` (meeting_id, start_ms, end_ms, speaker, text, source: live|batch), `meeting_action_draft`.

## 6. Model management inside the app
- Whisper models: a **Models** settings page downloads them from Hugging Face (pinned commit), **SHA-256 verified, HTTP Range resume, stall timeout, progress with MB/s** (copy Meetily's Parakeet downloader, not its Whisper one); shows size/status; delete.
- Qwen models: via Ollama (`/api/tags`, `/api/pull`, `/api/delete`) with the same progress UI; "pull the recommended model for this Mac" based on detected RAM.
- Startup: detect RAM with `sysinfo`, show the tier, warn if free memory is low before a heavy job.

## 7. Honest expectations
- Qwen3.5-9B handles the daily jobs well: meeting summaries, action items, tagging, short drafts, search answers, EN↔VI gist translation.
- It is weaker than a frontier model at long strategic documents and subtle reasoning. With cloud out of scope, the remedies are: smaller steps (outline → sections), retrieval so the model only sees what matters, and your own editing. Draft generation for strategy docs will be "good first draft", not "final".
- Local models cost battery and heat; the first response after idle is slower while the model loads. Keep the everyday model warm during a session, let it sleep after.
- Claude Code is still used to *build* the app — local AI is for the app's *features*.

## 8. Remaining open questions
1. Is the Core ML encoder worth its first-load compile time on the M1 Pro? (measure in P3b)
2. Does the current `whisper-rs` expose whisper.cpp's built-in VAD? (check in P3b; would drop the `ort` dependency)

## 9. Model lineup check (2026-10-23)
Checked against huggingface.co/Qwen and the Ollama library:
- **Qwen3.8-Flash-Next** — 180B parameters on Hugging Face (Ollama's smallest tag ~105 GB). A preview of the Qwen4 architecture. **Cannot run on a 16 GB Mac**; not relevant to New Dawn.
- **Qwen3.8-27B** (Aug 2026) and **Qwen3.6-27B / 35B-A3B** (Apr 2026) — 18–24 GB on Ollama. Fit 24–32 GB Macs; not this one. The tier table picks them up automatically on a bigger machine.
- **Qwen3.5 Small** (Mar 2026): 0.8B / 2B / 4B / 9B, native multimodal (vision), thinking on/off (`think: false` in `/api/chat`). Ollama tags `qwen3.5:0.8b|2b|4b|9b` (1.0 / 2.7 / 3.4 / 6.6 GB). **`qwen3.5:9b` was the quality tier and `qwen3.5:4b` the fast tier; since 0.13.3 the 4B does everything (§11, D-105).**
- **Qwen3-ASR-1.7B / 0.6B** (Jan 2026) — Qwen's own speech-recognition models. Whisper via `whisper-rs` stays the choice (mature Rust path, Core ML/Metal); revisit if a llama.cpp/GGUF route for Qwen3-ASR appears.
- **Qwen3-Embedding-0.6B** has a GGUF; `bge-m3` remains the default for Vietnamese + English embeddings — benchmark both in P5.2.
Gateway consequences: `think: true` for the quality tier, `think: false` for the fast tier (decided 2026-10-23 — accuracy over speed); the 9B's vision input can read scanned PDF pages in Phase 5.

## 10. "Accuracy over speed" on 16 GB — why 27B is still out (2026-10-23)
- A 27B model at 4-bit is 16–19 GB of weights; the Mac has 16 GB shared between CPU, GPU, macOS (~3 GB) and the app. The weights cannot be resident, so every generated token re-reads gigabytes from the SSD: ~0.5–1 token/s at best, SSD wear, and prompt processing that takes minutes. "Slow is fine" does not cover this; it is unusable.
- MoE models (Qwen3.6-35B-A3B) do not help: "3B active" reduces compute, not the memory all 35B of weights occupy. Apple Silicon has no separate GPU pool to spill into.
- Harder compression: 3-bit (~11–13 GB) fits only with Whisper unloaded and a small context, at roughly 9B-level quality with more erratic errors; 2-bit (~9 GB) is generally worse than a 9B at 4-bit and hallucinates more. Not worth it.
- What does raise accuracy on this machine, in order of effect: (1) **thinking mode on** for the quality tier; (2) a **12–14B** model that fits — Gemma 4 12B Q4 (~7–9 GB) and Ministral 3 14B Q4 (~8.5 GB) join the P3a bake-off against Qwen3.5-9B; (3) less compression on the 9B (Q6_K ~7.5 GB or Q8_0 ~11 GB).
- Memory budget rule stays: one heavy model at a time; the quality model needs Whisper unloaded; use 8K–16K context for long jobs and chunk.
- Paths to real 27B-class quality later: a 32–48 GB Mac (tier table unlocks Qwen3.6/3.8-27B and 35B-A3B automatically), or a self-hosted Ollama box on your own LAN/Tailscale (64 GB Mac mini/Studio) — the latter relaxes "nothing leaves this laptop" to "nothing leaves machines I own" and must be a deliberate decision (it would need the localhost-only rule widened to an allow-list of your own hosts).

## 11. One model, a checked pipeline (0.13.3, D-105)

The 9B one-call summary was replaced by a pipeline built for a small model: **the model reads, the code checks.** Every step asks one narrow question, and nothing the model says reaches the summary unless the code finds it in the transcript.

1. **Numbered lines.** The transcript becomes `L041 [04:47] Kevin: text` (who spoke from the voices, D-093). It is cut into windows of about 2,000 tokens that repeat 3 lines of the window before.
2. **Items, per window.** The model lists each task, each thing waited for, each thing done in the meeting, and each idea nobody took on, each with its line and the exact words. The prompt is written as numbered steps with a worked example. The ideas ("talk") are written as just `{"kind": "talk", "line": 16}` and thrown away: giving a small model a place for non-tasks is what raised precision. An answer that runs out of room is asked again in two halves.
3. **The checks.**
   - The words must be in the cited line, a neighbour, or the one line of the window that holds them.
   - A deadline stands only if its words were said; otherwise it is "Not set".
   - A task due "now" was done in the meeting.
4. **Who does it, by rule first.**
   - A name before "will / sẽ / needs to" in the words.
   - Otherwise "I" (or the model's "I") is the speaker, never for a request ("could you…") or for something waited for.
   - A name the people memory knows, or one said in these lines.
   - Otherwise one multiple-choice question per window, offering only people the words name. "Not said" stays **Unassigned**.
   - A person in charge who is named inside the task itself ("Mr. Lam — call Mr. Lam") becomes Unassigned.
5. **Points, decisions, open questions, per window.** One call writes 2–4 points, what was agreed, and what was left open, each with its lines. Every figure and name in them must be in those lines.
6. **One list.** The same item said twice is merged, and a task the meeting says is done goes. Waiting items show as "Waiting on X" and never go into the owner's Tasks.
7. **The short summary.** One call writes an overview of 3–5 sentences, at most 8 key points and the topics, from the checked points, decisions and tasks only. Then its sentences are checked once more.

The calls of a window take about 3 × 10–20 s on an M1 Pro (the 4B writes ~25 tokens/s there): 277 s a meeting on average over 9 meetings of 6–103 min, 46–544 s. A summary is resumable window by window (D-048). The comparison that chose all this (Sonnet's references, a blind Sonnet judge, the 9B on the same transcripts) is in D-105; its kit (`extract.rs`'s ignored `eval_*` tests, `score.py`, `pool.py`) runs on a copy of the data, never the app's own.

## 12. Templates: one shape for the summary and the minutes (0.13.4, D-106)

A meeting type carries a **template**: its sections in order, each with a title (and a Vietnamese one for the minutes), what fills it, and how long it may be. It is stored in `meeting_type.summary_structure_json`; `[]` (a type from before) or anything unreadable is **Standard**. The built-ins (`modules/meetings/templates.rs`) are Standard, Formal minutes (Biên bản), Daily standup, Project sync, Client meeting and Retrospective, shaped after Meetily's and shortened.

How §11's pipeline fills a template:
1. **The windows are read as before** (items, who, points). The template doesn't change what is read, so the reading is kept next to the recording (`windows.json`) once the summary is saved.
2. **The code fills the lists**: Decisions, Action items, Done and Open questions come from the checked items, capped by the section's length (Action items are never capped in the built-ins).
3. **One compose call writes the rest**, from the checked points, decisions and tasks only: the overview (its sentences), the discussion (topics, 1–2 points each) and up to 3 sections of the owner's own per call (`"c1"`, `"c2"`… with their one-line instruction). Every sentence is checked like §11's: a figure or a name that isn't in the notes or the transcript drops it.
4. **The summary keeps the template's order and titles**, and the minutes render exactly those sections, numbered, between their facts and attendees and (if the template asks) circulation and signatures. A test holds the two together for every built-in.

**Re-runs**: with new notes, another template or the same reading, only step 3 runs again (the windows are reused when the transcript, the people, the prompts and the model are unchanged): 6–23 s on the 9 eval meetings and 34 s for a template switch in the app, instead of about 5 minutes. The Re-run menu reads the transcript again. When a summary is written again, minutes the owner edited are kept as a version ("Before the summary was rewritten") and then follow it.

## 13. Claude or Gemini, when the owner chooses (0.13.5, D-107)

**One choice for the whole app** in Settings → Models → *Where your AI runs*: **On this Mac** (the default), **Claude** or **Gemini**. It is the registry setting `ai_provider` (`local` | `claude` | `gemini`), with `claude_model` beside it. Nothing mixes: in a cloud mode every text job goes there and none falls back to Ollama; on this Mac nothing calls out.

**What stays on the Mac in every mode**: transcription (Whisper), who spoke (FluidAudio), the Vietnamese reading (Apple), the owner's voice, search by meaning (the local embedding model), and **Live translation**, which keeps its own Ollama session (`session_on`). Audio never leaves.

**One choke point.** `ollama::session()` reads the choice: in a cloud mode it takes the queue turn as before but skips Ollama's checks and Whisper's unload, and the session carries a `cloud::Target` (provider, model, key). `complete`, `complete_as` (with a JSON schema) and `chat` (with tools) then go to `kernel/ai/cloud/`, which takes the app's Ollama-shaped messages and tools and turns them into each API's own:
- **Claude** (`cloud/claude.rs`): the official `anthropic` crate (beta, pinned in `Cargo.lock`; `rust-version` 1.94.1). The body is built as the API's JSON and read into the SDK's params; streamed; adaptive thinking with the effort set (a request's `think` → high, else low; the one read medium, or high for a deep re-run); no temperature (the API refuses it); structured output through `output_config.format`; the server-side refusal fallback on Opus and Sonnet. The SDK retries a rate limit after the wait Claude asks for. In a tool chat each reply that called tools is kept whole, thinking included, and sent back unchanged with its results (the API requires it; Opus 5.5 can't turn thinking off); a call left without a result in a stored thread is answered "Not run." so the thread stays usable.
- **Gemini** (`cloud/gemini.rs`): `streamGenerateContent` by REST with the app's `reqwest`; `thinkingLevel` low / medium / high; `responseJsonSchema`; no temperature (Gemini 3 ignores it); function calls carry their thought signatures back within a session, matched in order. A 429 or a 5xx is retried after the delay Gemini gives (at most 4 tries), and so is a busy error that comes as the stream's first event (0.13.6); a day's quota used up isn't, and its message says when it comes back (the free tier: 20 requests a day on Flash, counted from midnight Pacific time, D-108). No redirects (the key header would follow one); a request that gets no byte for 5 minutes stops with "didn't answer in time".
- Failures read in words and stop the job: a wrong key, no credit (the provider's own message), the limit, offline. A refusal is its own error.
- `ai_log` records the model, tokens and time of each call, never content. The keys live in `cloud-keys.json` (0600) beside the library, never in a database, a backup, a log or `ai_log`; it and `calendar-links.json` share `kernel/owner_file.rs` (owner-only, written through a temporary file; a damaged file reads as empty so the owner can paste again).

**The summary picks its pipeline from the model:**
- **Claude Opus 5.5 / Sonnet 5.5, Gemini 3.8 Flash — one read** (`meetings/extract/oneread.rs`): one call gets the people and their spellings, the owner, the owner's notes and the numbered transcript, and answers in one schema the API enforces: every item (task, waiting, done, decision, question) with its line, its exact words, who and when as said, and the template's written sections (overview, topics, `c1`…). The code checks it as §11 does against the whole transcript (the words in their line, a deadline only if said, a name only if the meeting knows it or heard it; else §11's rules, else Unassigned), merges repeats, and builds the summary as §12. A meeting of 40 lines or more read back with no item at all is read once more (seen once in 9 Opus runs; the second read found 23). Nothing is kept between runs: a re-run reads again.
  The same read answers the three agents that follow the summary (0.13.6, D-108): `mine` on each item, `names` to confirm and `email_points` (the cover email's key points), with the owner's Naming, Email and Tasks guides in its instructions. After the summary is saved the naming review takes those names (only the summary's own, never a known person as they are; its own rules still run), the email is the rendered note with the read's key points that pass the sentence check (its greeting, decisions, action items and sign-off from the checked summary; no points → the rendered note, no extra call), and the to-dos §11's owner rules can't place are settled by `mine`. One call per meeting: about 20 meetings a day on Gemini's free tier, fewer calls on Claude.
- **Claude Haiku 5.5 — §11's windows, 8,000 tokens each** instead of 2,000.
- **On this Mac — unchanged** (§11, §12).

Per-agent model selects apply only on this Mac. "Written by …" names the cloud model ("Claude Opus 5.5").
