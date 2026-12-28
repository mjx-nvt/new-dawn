# Plan 0.13.5 — Choose your AI: on this Mac, Claude or Gemini

_2026-12-28 · draft v3 (your revisions: one exclusive choice, a pipeline per option; Live translation stays on this Mac); "Yes go, build it" — built as 0.13.5, measured in D-107_

**The ask (2026-12-28):** "be a bit open for the use of AI". Three separate choices:
- **Local** is local only.
- **Claude** is Claude only.
- **Gemini** is Gemini only.

Each has its own pipeline:
- **Local (qwen3.5:4b):** keep the one tuned in 0.13.3–0.13.4.
- **Claude, Opus 5.5 and below:** a simpler pipeline, since the model is good, with a different one for Haiku, which is weaker.
- **Gemini:** Flash only, with a pipeline tuned for Flash.

Plus a note on paying for Claude with a Max subscription. Learn from Meetily.

## 1. What's true today (checked 2026-12-28)

**Claude billing.**
- A Claude subscription never pays for API calls directly, and an app can't sign in with a claude.ai account.
- **Max, Ultra and Team plans include monthly API credits**: $100 (Max), $200 (Ultra), up to $500 pooled (Team). Free, Pro and Enterprise plans get none.
- You claim them once on claude.ai → Settings → Billing → API credits, by linking a Claude Console organization. Only Anthropic support can change the link later.
- A key from that organization spends the credits first. They don't roll over.
- When they run out, requests stop until next month unless you buy more. It is **never charged to the plan**.
- Source: [API credits for Max, Ultra, and Team plans](https://platform.claude.com/docs/en/about-claude/api-credits-for-subscribers).

**Gemini billing.**
- Gemini 3.8 Flash has a free tier. Its rate limits are per project and shown only in AI Studio.
- On the free tier, Google says **"Content used to improve our products"**; with billing on, **"not used"**.
- Paid use costs $0.75 / $3.75 per million tokens in and out until 31 Dec 2026, then double.
- Source: [Gemini API pricing](https://aistudio.google.com/docs/pricing), [rate limits](https://aistudio.google.com/docs/rate-limits).

**Meetily (v0.5.1, Sep 2026)**:
- One provider and one model for its summaries (OpenAI, Claude, Groq, Ollama, OpenRouter, built-in or OpenAI-compatible).
- Its models are listed live, and its API keys are kept as plain text in SQLite.
- We take the one-provider choice and its "test the key with a models call". We don't take the key storage.

## 2. The choice

**Settings → AI → "Where your AI runs"**: **On this Mac** | **Claude** | **Gemini**, one at a time, app-wide.

| | On this Mac (default) | Claude | Gemini |
|---|---|---|---|
| Text model | `qwen3.5:4b` (as today; per-agent models as today) | One model for everything: **Opus 5.5** (default), **Sonnet 5.5** or **Haiku 5.5**. Nothing newer or pricier is offered. | **Gemini 3.8 Flash**, nothing else |
| Summary pipeline | Today's windowed one (unchanged) | Opus/Sonnet: **one read** (§3.2). Haiku: **windowed, larger windows** (§3.3) | **One read, tuned for Flash** (§3.4) |
| Names, email, corrections, CRM, inbox, projects, assistant, workflows | qwen3.5:4b | The chosen Claude model | Gemini 3.8 Flash |
| Live translation (each line, as it's said) | qwen3.5:4b | **qwen3.5:4b, on this Mac** (your call: it's good as it is) | **qwen3.5:4b, on this Mac** |
| Transcription (Whisper), who spoke (FluidAudio), the Vietnamese reading (Apple), your voice | On this Mac | **On this Mac**: Claude doesn't take audio, and audio never leaves | **On this Mac**: same rule |

- **Switching to Claude or Gemini** needs a key that passes a test call, and you agree once to a sheet that says what leaves the Mac:
  - transcript text, your notes and people's names leave;
  - audio, voices and recordings never do.
  - For Gemini, the sheet adds the free-tier warning.
- **Switching back to "On this Mac"** sends nothing more, from that moment.
- Nothing mixes: in Claude mode no job falls back to Ollama, and in Local mode nothing calls out. The one exception is Live translation, which stays on this Mac in every mode.
- **When a cloud call fails** (no credits, a wrong key, offline, the limit), the job stops with the provider's reason. Rate limits are retried after the wait the provider asks for. The fix is yours: add credits, or switch mode and run it again.
- **Every result says where it was written**: "Written by Claude Opus 5.5 · 28 Dec", "Written by Gemini 3.8 Flash · …".
- Summaries written before the switch stay as they are. Re-run uses the current choice.
- **The billing notes beside the key:**
  - Claude: "Billed to your Claude Console account, not your Claude subscription. Max, Ultra and Team plans include monthly API credits ($100 / $200 / up to $500): claim them once on claude.ai → Settings → Billing → API credits, then use a key from that Console organization. Pro and Free plans pay per use."
  - Gemini: "Free within Google's limits, but on a free key Google may use what you send to improve its products. With billing turned on it isn't used that way, and a meeting costs a few cents."

## 3. The pipelines

All three end the same way:
- the code checks every answer: the quote is in its line, a deadline stands only if it was said, names and figures were heard;
- the meeting type's template shapes the summary and the minutes (D-106).

Only the reading differs.

### 3.1 On this Mac — unchanged
The 0.13.3 windowed pipeline with the 0.13.4 compose step. No change.

### 3.2 Claude Opus 5.5 / Sonnet 5.5 — one read
- **One call reads the whole meeting.** It gets the numbered transcript, the people and their aliases, your notes and the template. A 1-hour meeting is about 15k tokens; the models take 1M.
- It answers in one **structured output** (a JSON schema the API enforces). The answer holds:
  - the speakers' names;
  - every task, waiting item, done item, decision and open question, each with its line numbers, the exact quote, the owner and the deadline as said;
  - the overview, the discussion topics and the template's own sections.
- The code checks it as above and builds the summary. Nothing is written twice.
- **Settings:**
  - adaptive thinking, with effort set explicitly (tuned in P5);
  - streaming into the progress bar;
  - no `temperature` (the API refuses it now);
  - the server-side refusal fallback on.
- **Re-runs** with new notes or another template send the read again. One call costs cents, so there are no kept windows to manage.
- About **$0.25 a meeting on Opus 5.5** and $0.13 on Sonnet 5.5 (estimate; measured in P5). $100 of Max credit is about 400 Opus meetings.

### 3.3 Claude Haiku 5.5 — windowed, larger windows
- Haiku is the weakest of the three, so it gets the pipeline already built for a weak model: today's windowed one (items and points per window, then the composed sections).
- Its windows are ~8k tokens instead of 2k, so a 1-hour meeting takes 2 windows, not 6–8.
- Prompts are tuned for Haiku only where the eval shows a need.
- About **$0.02 a meeting**.

### 3.4 Gemini 3.8 Flash — one read, tuned for Flash
- It starts from the one-read pipeline, with Gemini's JSON-schema output (`responseSchema`) and thinking at a level tuned in P5.
- "Tuned for Flash" means two things:
  - the prompt and schema are revised against the eval until Flash's answers pass the checks;
  - if Flash misses items on long meetings, the meeting is read in 2–3 large parts and merged by the code.
- About **$0.05 a meeting with billing on** ($0.10 from 1 Jan 2027). Free on a free key, within Google's limits.

## 4. How it's built

- **The mode** is one setting in `registry.db`: `ai_provider` = `local` | `claude` | `gemini`, plus the Claude model. No migration: settings are key–value.
- **One choke point.** `TextSession` (`kernel/ai/ollama.rs`) is how all 11 AI-using modules talk to a model. In Claude or Gemini mode it sends to `kernel/ai/cloud/` instead of Ollama, so the modules don't change. Live's session keeps going to Ollama in every mode. The summary picks its pipeline from the mode (`extract.rs` for Local and Haiku, a new `oneread.rs` for Opus, Sonnet and Flash).
- **Claude** uses the official Rust SDK (`anthropic` crate, beta). `Cargo.toml`'s `rust-version` goes from 1.87 to 1.94.1, which the crate needs; this Mac has 1.99.
- **Gemini** has no official Rust SDK. `kernel/ai/cloud/gemini.rs` calls its REST API with the `reqwest` the app already has.
- **Network rule 3** gains a fourth exception:
  - only `kernel/ai/cloud/` may reach `api.anthropic.com` and `generativelanguage.googleapis.com`;
  - only in that mode, with your key;
  - `scripts/check-localhost-only.sh` enforces it;
  - CLAUDE.md's "no cloud AI" becomes "no cloud AI unless the owner chooses Claude or Gemini with their own key" (D-107).
- **Keys** live in `cloud-keys.json`, like the calendar links (D-104): an owner-only (0600) file beside the library, never in a database, backup, log or `ai_log`. Not the Keychain while the app is ad-hoc signed.
- **`ai_log`** records the provider, model, tokens and time of each cloud call. It never records content, as now.
- **The queue.** Cloud jobs still run one at a time through the same queue, but they don't load or unload Ollama.

## 5. Decisions to confirm

| # | Question | Recommendation |
|---|---|---|
| D1 | Claude models offered | **Opus 5.5 (default), Sonnet 5.5, Haiku 5.5**, one for everything. Nothing newer (Fable) or older. |
| D2 | Live translation | **Decided: stays on this Mac (qwen3.5:4b) in every mode**, unchanged. |
| D3 | Per-agent model choices | **Only in "On this Mac"**, as today. In Claude or Gemini mode, one model for everything. |
| D4 | Gemini's free tier | **Allowed, with the warning** (the app can't tell a free key from a paid one). |
| D5 | Transcription in Claude/Gemini mode | **Stays on this Mac** (Whisper): Claude can't take audio, and the audio stays private. |
| D6 | Measuring | **Your 9 meetings with your Claude key** (about $5–15 over the tuning rounds), judged by the same blind Sonnet fact-checker against qwen3.5:4b. **Gemini tuned on your meetings only with a billing-enabled key**; on a free key your meetings would go to Google's training. Without one, Flash is tuned on made-up meetings. |

## 6. Work packages

- **P1. The mode and keys (S):**
  - the setting and `cloud-keys.json`;
  - Settings → AI with the three choices, the key test, the notes and the consent sheet;
  - switching rules.
- **P2. The cloud gateway (M):**
  - `kernel/ai/cloud/{claude,gemini}.rs` behind `TextSession`;
  - streaming, `ai_log` usage, error mapping, retries on the rate limit.
- **P3. One read (M):**
  - `modules/meetings/oneread.rs`: the prompt, the schema per template, and reading the answer into the same checked items;
  - tests on made-up meetings.
- **P4. Haiku (S):** the windowed pipeline with ~8k windows on Claude.
- **P5. Measure and tune (M–L):**
  - the eval per option: words, time, cost, unsupported sentences, to-do precision and owner (PIC) against the references;
  - effort and thinking levels;
  - Flash's prompt and parts;
  - Haiku's window size.
- **P6. Documents (S):** D-107, CLAUDE.md (rule 3, Never do, Stack), `ai-engine.md` §13, LAST_BUILD, version 0.13.5.

## 7. Acceptance

- [x] "On this Mac": nothing leaves localhost, as today (the check script; local mode returns before any key is read).
- [x] Claude mode: no Ollama call except Live translation. Gemini mode: no Anthropic call, and no Ollama call except Live translation.
- [x] Claude Opus 5.5 one read: a 1-hour meeting summarised in under a minute. It has no more unsupported sentences than qwen3.5:4b, with the same judge, and to-do precision at least as good. Cost measured.
- [x] Haiku and Flash: measured the same way; each at least as accurate as qwen3.5:4b, or the gap stated in D-107. (Haiku measured; Flash's gap stated: billing not confirmed.)
- [x] No credits, a wrong key, offline: each gives its own clear message, and nothing falls back to another provider. (Wrong key checked live; no-credit shows the provider's own message.)
- [x] The keys are in `cloud-keys.json` (0600) only.
- [x] clippy, tests, tsc, the localhost check; `architect-reviewer`; the dev app in light and dark.

## 8. Risks

- **Privacy is now the owner's choice, app-wide.** "On this Mac" stays the default, and the consent sheet and the "Written by …" line keep it visible.
- **Gemini's free tier** throttles at limits Google doesn't publish. A long meeting may wait between parts, and the progress bar says so.
- **The Rust SDK is beta.** It is pinned in `Cargo.lock` and upgraded on purpose.
- **Prices change** (Gemini Flash doubles on 1 Jan 2027). Measured costs go in D-107 with their date.
