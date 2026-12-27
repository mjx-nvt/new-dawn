# Plan 0.13.3 — One small model: Qwen3.5-4B, a pipeline built for it

_2026-12-27 · confirmed ("Go", D1–D6) and **built as 0.13.3 on 2026-12-28** — what was measured, what met the acceptance and what did not: D-105 and `LAST_BUILD.md`. Meeting content (transcripts, the reference answers, the scores per meeting) stays outside the repo, in the dev data folder `eval/`, as D-045's comparison did._

**The ask (2026-12-27):**
- Drop `qwen3.5:9b`; use the 4B only.
- Use the production meetings and recordings to tune the 4B pipeline: a **less detailed summary**, and **precise to-dos with the right person in charge (PIC)**.
- Compare its output with Claude's own reading of the same meetings, to find the best pipeline. Clearer, more detailed steps should help the 4B.
- A small local model that delivers with the least hallucination: the pipeline does the heavy lifting.

---

## 1. Where we start (measured on a copy of the production library, 2026-12-27)

- **10 meetings**: 8 summarised by 9B, 1 transcribed and never summarised (70 min), 1 empty. 6–103 min, 3.6k–74k characters. Mixed English and Vietnamese ("auto").
- **Speakers**: only 1 meeting has speaker labels; the others predate "Who spoke" (0.12.7). But every recording has **separate `mic.m4a` and `call.m4a` tracks**: the owner's side and the call's side can be told apart.
- **9B today**: one call returns the whole document (sections, attendees, discussion, decisions, actions, open issues, highlights), thinking off, temperature 0.3, 32k context. It takes about 4 min on average and 19 min at most, and writes about 3,000 tokens.
- **Even 9B gets the to-dos wrong in kinds that matter.** On the shortest meeting (6 min, two people):
  - doer and helper reversed ("A will check with B" became "B to check with A");
  - a task already done during the meeting still listed;
  - one letter listed three times, once per person;
  - two "waiting on someone" items missed;
  - 13 attendees for a two-person call (everyone mentioned).
- **D-045 (Oct 2026)** kept 9B because 4B, on the same one-call prompt, invented facts and deadlines, marked discussed sections "Not discussed", and reversed meaning in Vietnamese → English. **So swapping the model alone would be a step back. The pipeline has to change.**
- **No ground truth yet**: no summary was hand-edited. The owner marked 12 of 23 meeting tasks done; those 12 are known-real tasks.

## 2. The idea: the model reads, the code checks

A 4B model is good at a narrow question about a short passage and bad at holding a 70-minute meeting and a 9-part JSON in its head at once. So:

1. **Small passages.** The transcript is cut into windows of about 8 minutes (with 1 minute of overlap), with numbered lines: `L041 [04:47] Owner: …`.
2. **One narrow job per call, in numbered steps.** For example: "Step 1: find each line where someone says they will do something, asks someone to do something, or says something is waiting on someone. Step 2: copy their exact words. Step 3: who does it, as said (I / we / you / a name / not said). Step 4: when, only if said." Answer: a short JSON list. One or two worked examples (made up, not from your meetings).
3. **Every item carries its evidence.** Each item comes back with the line numbers and the exact words it rests on.
4. **The code checks every item and drops what it can't find:**
   - the quote must be found in those lines;
   - a date must appear in the quoted words, else it becomes "Not set" (no invented deadlines);
   - the same task said twice is merged.
5. **The person in charge is resolved by rules first, then by a closed question:**
   - "I / tôi / em / mình" → who spoke the line: the owner on the microphone track, the named voice, else unknown;
   - a name → the people memory (spellings and aliases), the same matching the app already uses;
   - what's left (we / you / unclear) → the 4B gets a multiple-choice question over the three lines around it: "Who does this? A) you B) Minh C) Mr. Lan D) not said". It can't write a new name, only pick one.
   - "Not said" stays **Unassigned**. A wrong name is worse than none.
6. **Status.** Each candidate is marked: to do, **waiting on someone** (others owe you), or **done or dropped in the meeting** (left out).
7. **The short summary is written from the checked facts only**, not from the whole transcript:
   - a 3–5 sentence overview and at most 8 key points;
   - a final code check: every number and name in the summary must appear in the transcript, or that sentence is rewritten or dropped.
8. **Attendees** = the owner, the recognised voices and the people given a task. Anyone merely mentioned is not an attendee; you still tick who was there.

The email and the minutes keep reading the same `SummaryDoc`, so they need no rewrite; they just get shorter, checked content.

## 3. How we'll know it's better: Claude's reference, then scores

- **Reference answers.** Claude reads each of the 9 transcripts in full and writes, per meeting:
  - the to-do list: person in charge, task, due date, the lines it rests on, and whether it's a to-do, a waiting-on, or done in the meeting;
  - the decisions, the open questions, a 5-sentence overview and who attended.
- **Your check of the reference** (D5): 2 meetings, about 15 minutes. You know things the transcript doesn't (the other names you and your colleagues go by, which of the listed tasks are real).
- **Scores per pipeline, per meeting:**
  - to-do **precision** (items that are real) and **recall** (real items found);
  - **PIC accuracy** and due-date accuracy on the matched items;
  - **unsupported claims**: facts in the summary or the tasks that the transcript doesn't say;
  - duplicates;
  - wall time and memory.
- **Judging.** Items are matched to the reference by their lines and wording. A blind judge (a Claude agent that doesn't know which pipeline wrote which answer) scores the summaries. Your 12 done tasks must be found.
- **What's compared:**
  - 9B as it is today (its summaries are already stored, so this costs nothing);
  - today's pipeline on 4B;
  - the new pipeline on 4B, in variants:
    - thinking on or off;
    - window size;
    - one combined extraction or separate passes for to-dos, decisions and questions;
    - with or without worked examples;
    - temperature 0.3 or Qwen's recommended settings;
    - the current 4-bit build or a more precise 4B build, if it fits and pays off.
- **No tuning to the test.** Variants are tuned on 6 meetings. The winner is then run once on the other 3, including the 70-minute one never summarised. That run's numbers are the ones reported.
- **Using the recordings.** The app's own "Who spoke" pass runs on **copies** of the recordings (mic and call apart) in the eval library, so "I'll do it" can be pinned to a speaker.

## 4. Decisions to confirm

| # | Question | Recommendation |
|---|---|---|
| D1 | One model | **`qwen3.5:4b` for every agent.** On update, a library set to 9B switches to 4B. The Models page offers to delete the 9B (7.6 GB) at your click, never by itself. The per-agent model selects stay, for later experiments. |
| D2 | How short is the summary | **Overview (3–5 sentences), Key points (≤ 8), Decisions, Action items, Open questions.** The per-topic discussion drops from 3–8 sentences to 1–3 bullets (the minutes use it for agenda items). The separate highlights list goes; your notes' points go into Key points. |
| D3 | Show the evidence | Each action item, decision and question shows its **time** ("04:47") as a small link that opens the transcript at that line, so you can check it in one click. |
| D4 | Unknown person in charge | **Unassigned**, never a guess. Waiting-on items show as "Waiting on Mr. X" and don't go into your Tasks. |
| D5 | The reference | Claude writes it for all 9 meetings. You check 2 (about 15 min) before the scores count. |
| D6 | Machine time | The comparison runs on the Ollama your installed app shares: about 3–5 hours of model time over the build. It runs on copies, never on your library. While it runs, your app's AI jobs are slower: tell me when to run it, e.g. evenings. |

## 5. Work packages, in build order

**P1. The eval kit** (S–M)
- A copy of the production library and its recordings goes into the dev data folder's `eval/`. The installed app's files are only read.
- Run "Who spoke" on the copies.
- Claude writes the 9 references.
- A scorer (an ignored `eval_` test next to D-045's) and the two baselines: 9B as stored, and today's pipeline on 4B.

**P2. The pipeline** (M–L): `modules/meetings/extract.rs` (new) next to `summarise.rs`.
- Numbered windows; extraction with quotes; the code checks (quote, date, duplicates).
- The person in charge resolved (rules, then the closed question); status.
- The short summary written from the checked facts; the grounding check; attendees.
- It still produces the same `SummaryDoc` shape, and it resumes after a quit (the checkpoint, D-048).
- Unit tests for each check on made-up lines.

**P3. Tuning** (M): the variants on the 6 tuning meetings, then the winner once on the 3 held back. A report goes in `eval/`; the numbers go in D-105.

**P4. One model** (S–M)
- `DEFAULT_MODEL` set to 4B, plus the library-setting switch (D1) and the Models page's delete offer.
- The Tasks agent becomes mostly rules: a person in charge who is you → your task; the model only judges "we" and Unassigned.
- A spot check of the other agents on 4B with stored inputs: Email, Naming, Corrections (its D-045 guards stay), CRM, Projects, Email reading. Any that fail get the same quote-and-check treatment, or are listed as known.

**P5. The UI** (S): the shorter Summary tab, the time links (D3), "Waiting on …" items.

**P6. Documents** (S): D-105; `ai-engine.md` (one model, the pipeline); LAST_BUILD; version 0.13.3.

## 6. Acceptance — 0.13.3 (on the 3 held-back meetings, against the checked reference)

- [ ] To-do precision **≥ 0.9** and recall **≥ 9B's** today.
- [ ] Person in charge right on **≥ 90 %** of matched items; **0** invented names.
- [ ] **0** invented due dates; **≤ 1** unsupported claim per meeting in the summary.
- [ ] Your 12 done tasks found.
- [ ] A meeting's whole run takes **no longer than 9B's** today (about 4 min on average).
- [ ] clippy, tests, tsc, the localhost check; `architect-reviewer` on the diff.
- If 4B can't reach these with any variant, the report says where it falls short, and you decide (keep 9B for summaries only, or accept the gap).

## 7. Risks

| Risk | Answer |
|---|---|
| 4B's Vietnamese → English (D-045: meaning reversed) | Quotes stay in the language spoken; only the task line is written in English. The mixed meetings are in both sets; any reversal found by the scorer counts as an unsupported claim. |
| More calls than today's one | Calls are smaller and 4B is about 2× faster; time is an acceptance line. |
| Nine meetings is a small set | Tuning and held-back sets are kept apart. The pipeline's checks are rules, not tuned to these meetings. |
| Claude's reference has mistakes | Your check of 2 meetings (D5). An item where the judge and the reference disagree is re-read. |
| Ollama ignores some sampling settings on MLX | Measured, not assumed; the pipeline doesn't depend on them. |

## 8. Later (not in this build)

Pinning the 4B to a fine-tuned variant; a reranker or embeddings for long meetings; automatic re-summarising of old meetings with the new pipeline (you can run Summarise again yourself).
