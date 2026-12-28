# Plan 0.13.8 → 0.13.11 — Today's meetings, a friendlier setup, simpler Settings, who spoke the Meetily way

_2026-12-28 · draft v2 (your answers: in-person meetings listed, the summary waits 24 h for names, an Advanced pane, Today → Settings → Setup → Speakers); then "go build everything at once": the four parts are built in one run and released together as **0.13.8**_

**The ask (2026-12-28):**
- Upcoming meetings on the Today page.
- Make the onboarding friendlier and easier.
- Make Settings simpler; built-in models don't need to be shown.
- Improve how speakers are identified, learning from Meetily.

| Release | What you get | Size | Schema |
|---|---|---|---|
| **0.13.8 Today** | "Next meetings" first on Today, with Send the notetaker / Record in one click | S | none |
| **0.13.9 Settings** | 11 panes → 9; the AI pane shows only the choice and what's ready; the model details move to an Advanced pane | M | none |
| **0.13.10 Setup** | 7 steps → 5, in plain words; one button gets the Mac ready; a "Finish setting up" card on Today | M | none |
| **0.13.11 Who spoke** | One Speakers panel (listen, name, merge, how many spoke); the summary waits for names; renaming updates the summary | L | one migration |

---

## 1. What's true today (checked 2026-12-28)

**Today page** (`src/modules/today/TodayPage.tsx`): Due today · Waiting for you · Your work items · Cycles ending · Projects to watch · Opportunities · Commitments · This week's meetings (recorded ones only). Nothing from the calendar.
- The calendar links (0.13.2, D-104) feed only **Meetings → Upcoming meetings** (`UpcomingMeetings.tsx`).
- That list holds events with a Meet, Teams or Zoom link in the next 7 days. Events with no link are dropped, including in-person meetings with invitees.
- The calendar plan had a "Next meetings" section first on Today; it was never built.

**Onboarding** (`/welcome`, 7 steps: Welcome · Permissions · Your voice · Text model · Speech model · Your entity · Done). Screens taken from the dev app:
- The step names sit in the title bar in small, low-contrast text, and can hardly be read.
- The content is a narrow column at the left of a wide, empty window.
- Two steps are named after engines: "Text model / Qwen through Ollama" and "Speech model / Whisper". The Speech step lists three Whisper models to choose from.
- Some copy is out of date:
  - "minutes in your company's Word template" (there is no Word since 0.13.0);
  - "no bot joins your calls" (the notetaker exists);
  - "nothing is sent to the cloud" (Claude and Gemini since 0.13.5);
  - "About 6.6 GB" (the 4B model is about 4.0 GB).
- Choosing Claude or Gemini isn't offered in setup.
- Nothing starts on its own: each download has its own button on its own step.
- "Continue" never blocks, so you can finish setup with nothing able to transcribe, and nothing tells you so later.

**Settings** (fixed 780 × 580 window):
- **11 panes:** General · Accounts · Entities · Backup · Storage · Meeting types · People · Vocabulary · Agents · Models · About.
- **General has 10 groups**, including CRM/Projects items (Inbox notifications, Work items attachment size) and a "Window: Glass" status row.
- **Models has 10 sections:**
  - the AI choice;
  - every Ollama model, plus a free-text download field;
  - Search by meaning (bge-m3);
  - three Whisper models with "Used for" selects;
  - two built-in rows with no controls (Voice detection, Who spoke);
  - While you work;
  - Try a model on your meetings (an evaluation tool);
  - Memory;
  - Reveal models folder.
- **Agents** shows 10 prompt editors.
- What's really needed: one Whisper model, plus Ollama with qwen3.5:4b or a cloud key. Everything else is optional or built in.

**Who spoke** (0.12.7–0.12.10). Our strengths:
- voices are remembered across meetings (named automatically when sure, "Sounds like …?" when not);
- your own voice;
- the notetaker's names.

The weak points, from the code:
1. **The summary is written before anyone names a voice.** Naming afterwards changes nothing in it, and nothing says it's out of date.
2. **Naming is one voice at a time**, from a menu or a card under a line. There's no list of all voices.
3. **No merge.** Two voices that are one person can only both be given the same name.
4. **A line's speaker can be changed only on hover**, only to an existing voice, and the fix is lost on "Find who spoke again".
5. **"Not a person" hides the voice**, and its lines lose their label. Undoing it means finding one of those lines.
6. **Unnamed voices are orange**, the same as Live's "Them". A "Sounds like" guess is invisible on the transcript.
7. **"Speaker 2" can reach the summary text**, and can become a task owner.
8. **People shows a voice as one chip and Forget.** You can't listen to it or to your own recording. "Forget what calls taught" also deletes what "It's me" taught (a bug).

**Meetily** (PRO 1.7.3 → 1.12.5 release notes and docs.meetily.ai; speaker identification is PRO only, closed source, nothing to port):
- **One Speakers panel** per meeting:
  - **Listen** to each voice; name it (names unique);
  - **Merge** two or more voices, choosing which name to **Keep as**;
  - **Participants: Auto or 1–10, then Re-run**;
  - a speaker drop-down beside every line, saved at once.
- **The summary waits for names.** After a meeting: "name the speakers or click **Skip and summarise**". With neither, it runs on its own after 24 hours.
- **"Rename a speaker once and it updates everywhere."** Its own warning: "Speaker labels are not perfect, so give them a quick look before you share."
- **Unnamed defaults:** Host (your microphone) and Guest (everyone else). No naming during a live session: labels come after Stop.
- **No voice memory across meetings:** "There is no voiceprint database". We keep ours. MacWhisper 16 does the same as we do: it names automatically when sure and asks you to confirm otherwise.
- Our voice helper (FluidAudio) accepts an exact or minimum/maximum number of speakers, so "How many people spoke?" is possible.

---

## 2. Release 0.13.8 — Today: Next meetings

**What you get**
- **Next meetings opens the Today page**, above Due today. It lists the calendar meetings still to come today, and tomorrow's until noon, soonest first, at most 6, with **All upcoming →** to Meetings.
- **A row** shows:
  - the time ("09:30–10:15", or "Now" / "in 12 min");
  - the title, the entity chip and the platform chip (Meet · Teams · Zoom · In person);
  - one button, the same as on Meetings: **Send the notetaker** (Meet, Teams; from 10 min before), **Record on this Mac** (Zoom, In person), **Recording · Open** or **Recorded · Open**.
- **In-person meetings** (your yes): an event with no link but at least one other invitee is listed as "In person", with Record on this Mac, on Today and on Meetings. Lunch, focus time and other events with no invitees stay out.
- **Empty states**:
  - no calendar connected: ghost rows and **Connect your calendar** (opens Settings → Accounts);
  - connected but nothing left: "No more meetings today".
- This week's meetings (the recorded ones) stays at the bottom, as now.

**Work packages**
- **T1.** Move `UpcomingRow` and its clock out of `UpcomingMeetings.tsx` into one shared component used by both pages. No change to what it does.
- **T2.** The Today section: its order, empty states and the link to Settings → Accounts.
- **T3.** `kernel/calendar/ics.rs` keeps link-less events with at least one other attendee, as platform `in_person`.
  - Its tests gain one such event and one lunch with no invitees.
  - The notetaker button never shows for In person.

**Done when**
- The ics tests pass for In person, a lunch, a declined event and a cancelled one.
- Today, in the dev app, light and dark, shows the section with a dev calendar, and the empty state without one.
- clippy, tests and tsc are green; architect-reviewer has run.

---

## 3. Release 0.13.9 — Settings, simpler

**What you get**

The sidebar goes from 11 panes to 9, in this order:

| Group | Pane | What's in it |
|---|---|---|
| App | **General** | Profile (Your name), Your voice, Meetings (Everyone involved attends, Second language), Formats, Permissions, Modules (Projects, CRM). The Inbox and Work items rows move to Projects settings in the main window, where the other Projects options live. "Window: Glass" goes. |
| | **AI** (was Models) | **Where your AI runs** (On this Mac · Claude · Gemini) and **What's ready**, in words:<br>- *Speech recognition — Ready* (or one **Download**, 1.6 GB)<br>- *Writing summaries — Ready on this Mac* (or *Ollama isn't running — Open Ollama*, or one **Download**, 4.0 GB), or *Claude Opus 5.5 — key saved*<br>- **While you work** (Gentle / Full speed)<br>Nothing else: no built-in rows, no lists of models. |
| | **Accounts** | As now: calendars, Apple Mail, blocklist. |
| | **Entities** | As now. |
| Meetings | **Meeting types** · **People & voices** · **Vocabulary** | As now. People becomes "People & voices"; the voice parts change in 0.13.11. |
| | **Storage & backup** | Backup and Storage in one pane. |
| | **Advanced** | Everything for tuning, each section folded:<br>- Speech models (the three Whisper models, Used for)<br>- Text models on this Mac (installed models, Download another, Free memory now, unload after)<br>- Search by meaning (bge-m3)<br>- Agents (the prompt editors and what they learned)<br>- Try a model on your meetings<br>- Reveal models folder |
| | **About** | Version and updates. The bundle identifier moves to Advanced. |

- **Plain words first, model names second.** "Speech recognition", with "Whisper large-v3-turbo" as the hint line. Nothing that is built in (voice detection, who spoke, Apple's translation) is listed anywhere.
- **Nothing is lost.** Every control in Settings today is still reachable; a checklist in the build notes maps old place → new place.

**Work packages**
- **S1.** The new sidebar and the Advanced pane: sections folded, the last one opened remembered.
- **S2.** The AI pane's "What's ready". Its status comes from the same checks setup uses (§4 G2), so Settings and setup agree.
- **S3.** General trimmed. The Inbox and Work items rows move to Projects settings (`module-settings?tab=projects`).
- **S4.** Storage & backup merged.
- **S5.** A copy pass over every pane: sentence case, one hint per group, the model names in hints.

**Done when**
- Every pane renders in light and dark.
- The old → new checklist is complete.
- tsc and clippy are green; architect-reviewer has run.
- No backend change and no migration.

---

## 4. Release 0.13.10 — Setup, friendlier

**What you get** — 5 steps instead of 7, in a centred column, with a step indicator inside the page that can be read (1 · 2 · 3 · 4 · 5 with names), and Back / Continue at the bottom:
1. **Welcome**:
   - what New Dawn does, in three short lines: record a meeting or send the notetaker → the full transcript → a summary to email and minutes in your company's look;
   - **Your name**;
   - a true privacy line: "Recordings and voices never leave this Mac. The text stays here too, unless you choose Claude or Gemini."
2. **How New Dawn writes** — the same choice as Settings → AI:
   - **On this Mac (recommended)**: New Dawn checks Ollama. If it isn't installed, "Install Ollama (free, from ollama.com), then open it — this page notices." When it's ready, **one button, "Get ready" (about 5.6 GB)**, starts the speech and text downloads together, with one progress bar ("2.1 of 5.6 GB · about 7 min"). They go on in the background, so you can continue straight away.
   - **Claude / Gemini**: paste the key, test, agree to what leaves the Mac. Speech still downloads (1.6 GB), because audio never leaves.
3. **Permissions**: Microphone (Allow), Call audio (asked at the first recording, explained), Notifications (Send a test). The same as now, in plainer words.
4. **Your voice** (optional, with **Later** beside Continue). One language is enough to start, and you can **listen** to what you recorded.
5. **Ready**:
   - what's still downloading;
   - three ways to start: **Record a meeting**, **Import a recording**, **Connect your calendar**;
   - one optional link: **Make your minutes look like your company** (Settings → Entities).

   The entity step leaves setup. Until there is one, minutes use the plain look, as they do today.
- **"Finish setting up" on Today** while something needed is missing (no speech model; no text model and no key). It has the same buttons and goes away by itself.
- Run Setup… (New Dawn menu) still opens it.

**Work packages**
- **G1.** The layout: centred column, the readable step indicator, the Continue/Back footer, Skip setup as a quiet link.
- **G2.** One "readiness" check in the bridge (speech model, Ollama state, text model, cloud key). Setup, the AI pane (S2) and the Today card all use it.
- **G3.** "Get ready": starts the default Whisper (turbo) and `qwen3.5:4b` downloads together, with one combined progress. It uses the existing commands; nothing new in Rust unless the combined progress needs it.
- **G4.** The copy: Welcome, the privacy line, sizes taken from the code, not written by hand.
- **G5.** Listening to your voice: play the saved owner sample. Shared with §5 V6.
- **G6.** The Today card.

**Done when**
- A fresh dev profile (empty `.dev` copy) goes through setup in light and dark.
- Skip setup → the Today card shows what's missing.
- On this Mac, Claude and Gemini each reach Ready.
- architect-reviewer has run.

---

## 5. Release 0.13.11 — Who spoke, the Meetily way (and ours)

**What you get**
- **A Speakers panel** per meeting. It opens from a **Speakers** button above the transcript, and from a "Who spoke" card on the Summary tab while voices are unnamed. Each voice is one row:
  - its colour dot, its label and how long it talked;
  - **▶ Listen** (its longest turn);
  - a name field with People suggestions;
  - when recognised but unsure, "Sounds like Lan — **Yes** / **No**";
  - **It's me** and **Not a person**. A voice marked not a person stays in the list, greyed, with **Undo**.
- **Merge**: tick two or more voices → **Merge**, choose the name to keep. Their lines, turns and prints become one voice.
- **How many people spoke?** Auto · 2 … 10 → **Find again** (FluidAudio's speaker count). Names you gave and line fixes you made are kept.
- **The summary waits for names** (your choice, 24 h):
  - When a transcript is ready and some voices are unnamed, the meeting stops at **"Name the speakers"**, with **Name speakers** and **Skip and summarise**. A notification says "Transcript ready — 3 voices to name".
  - It goes on by itself when every voice is named, when you skip, or after the wait.
  - It doesn't wait when every voice was recognised or named by the notetaker, or when the meeting has one voice.
  - On Gemini's free tier this saves the second run that naming used to need.
- **Renaming updates everywhere.** Naming or merging after the summary replaces "Speaker 2" in the summary's owners, attendees and text, and in Tasks, with no AI call. The minutes follow the summary, as they do now.
- **The transcript labels**:
  - each voice gets its own muted colour dot;
  - unnamed voices are no longer orange;
  - a guess shows as a muted "Lan?";
  - a line's label is a visible control: choose another voice, or **New speaker**;
  - every fix is kept when voices are found again.
- **People & voices** (Settings):
  - each person shows "Voice known from N meetings", **▶ Listen** and **Forget**;
  - your voice: listen to your recordings;
  - "Forget what calls taught" no longer deletes what "It's me" taught.
- **Kept as is:** voices recognised across meetings (our advantage over Meetily), your voice, the notetaker's names, You / Them in calls. Naming during a Live session stays after Stop, as in Meetily.

**Work packages**
- **V1. Merge and speaker count** (Rust):
  - `merge_meeting_speakers(ids, keep)` moves the lines, turns and prints;
  - the voices helper gains `--speakers N` (FluidAudio `numSpeakers`) for Find again.
- **V2. Line fixes that last.** Migration: `transcript_segment.speaker_fixed` (reviewed by `migration-safety`). Find again and re-transcription re-apply the fixes.
- **V3. The naming gate.**
  - A meeting state `naming` between transcribed and summarising, released by the last name, by Skip, or by the timer.
  - The timer is checked when the app opens, when the Mac wakes and every 10 min. No polling thread of its own.
- **V4. Rename propagation.** Replace the voice's old label in the stored summary JSON (owners, attendees, text) and in its tasks, as one transaction. Tests on made-up summaries.
- **V5. The Speakers panel.** A sheet using the existing commands plus V1.
- **V6. Labels and listening.**
  - the colour dots;
  - the visible line control;
  - Listen in People & voices and for your own voice;
  - the "Forget what calls taught" fix.
- **V7. Check.** The 4 made-up meetings, with one of them given a "Speaker 5", run through the gate: name, merge, skip and rename-after. The test also checks that no "Speaker N" is left in the summary after naming.

**Done when**
- In the dev app, on a recording with 3 voices: the gate shows; naming 2 and merging 2 starts the summary with the names; renaming afterwards updates summary and Tasks; Find again with 3 keeps the line fixes.
- Light and dark.
- `migration-safety` and architect-reviewer have run.

---

## 6. Your answers (2026-12-28)
- **Q1 (0.13.8):** list in-person meetings (an event with invitees but no link) with Record on this Mac → **yes**.
- **Q2 (0.13.11):** the summary waits for names, with Skip and summarise, and runs by itself after **24 h**.
- **Q3 (0.13.9):** the model details go to a separate **Advanced pane** at the bottom of Settings.
- **Q4:** the order is **0.13.8 Today → 0.13.9 Settings → 0.13.10 Setup → 0.13.11 Who spoke**, each released before the next starts.

## 7. Not in this plan
- Naming voices during a Live session.
- Splitting one voice into two, other than line by line.
- Showing a confidence number.
- Calendar events without invitees.
- A Settings search field.
- Moving the AI choice out of Settings.
- Fetching anything new from the network: setup only names ollama.com, it doesn't open or download it.
