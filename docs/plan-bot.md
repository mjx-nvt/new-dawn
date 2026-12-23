# Plan — the companion notetaker: a bot that goes with you into an online meeting (draft for approval)

_2026-12-22 · revised twice after the owner's notes · status: built in the dev app (0.13.0), verified on pretend Meet and Teams pages; waiting for a live test on real meetings before release · D-096 (and a change to D-005 and rule 3)_

> **Superseded in part (2026-12-23, the owner: "if I send the notetaker, it records on its own … don't mix"; no video for now).** A link now means **the notetaker is the recording**: the Mac's microphone and call audio aren't opened, the meeting's WAV is what the notetaker hears (the owner included), and the recording stops when it leaves. The companion model below — the Mac recording beside it and the spliced call channel — was built, then removed before release. D-096 is the record of what shipped; the research and the platform steps below still hold.

**Owner's direction (2026-12-22):** Teams and Google Meet first, for meetings you attend in the web version or the desktop app; the experience is "I put the meeting link into New Dawn and the notetaker joins". The notetaker always joins through its own browser (the web client), so how *you* attend — Teams desktop app, Teams or Meet in a browser — doesn't matter. Defaults taken for §7: yes; installed Chrome; Zoom stays today's recording; "<your first name>'s notetaker · New Dawn" with the bilingual message; optional sign-in later; the link is pasted (or found on the clipboard), no browser-tab reading.

## 1. The use case

New Dawn stays a desktop app, and you still attend the online meeting yourself on this Mac. When you start recording, you can also **send a notetaker**: a second participant, run by New Dawn on this same Mac, that joins the same meeting. It is there to do two things the laptop alone does less well:

1. **Know who speaks.** The platform knows everyone's name and marks who is talking (captions, the active-speaker ring). The notetaker reads that, so transcript lines carry real names instead of voices to name.
2. **Record better.** The notetaker receives each participant's audio straight from the platform. That audio never passes through your speakers or headset, the Mac's output volume, notification sounds, music, or the Bluetooth-headset downgrade (when AirPods' microphone is on, macOS drops the output to call quality, and today's system-audio capture records that downgraded sound).

**It goes with the recording; it never replaces it.** This Mac still records your microphone and the call's audio exactly as today. If the notetaker isn't admitted, is removed, or the platform changes its page, nothing is lost: the meeting falls back to today's recording for the parts the notetaker missed.

- **Google Meet** and **Microsoft Teams**: feasible. The notetaker is a guest in a separate, hidden browser on this Mac, and the host — often you, from your own meeting window — admits it.
- **Zoom**: no compliant route for a guest bot (since 2 Mar 2026 Zoom requires a reviewed app plus OBF/ZAK tokens; guest web joins hit reCAPTCHA). Zoom meetings keep today's recording, unchanged.

## 2. What you'll see

**Start recording** (⌘R / ● Record) — recording on this Mac as today, plus one optional line:

```
┌ Start recording ───────────────────────────────────────────┐
│ Workspace · Meeting type · Title · Language · Format          │
│ ☑ Also send a notetaker                                       │
│   Link  https://meet.google.com/abc-defg-hij     Google Meet  │
│         (found on the clipboard or in your browser's front tab)│
│ ☐ Live translation                                            │
│                                         [Cancel] [Start]       │
└────────────────────────────────────────────────────────────┘
```

- The checkbox is remembered per Mac. It shows only when a Meet or Teams link is found or typed.
- A Zoom link says "Zoom: recorded on this Mac" and the checkbox steps aside.
- For the Teams desktop app, paste the link ("Copy meeting link").

**While recording**, the record pill has a second, small status:
- Notetaker joining → **waiting to be admitted** (a notification: "Admit Tien's notetaker in Meet" — usually you, in your own window) → in the meeting · 6 people → left.
- Recording itself starts at once, as today; the notetaker catches up when admitted.
- "Show notetaker" brings its window forward (a sign-in, a stuck screen).
- Stop ends both.

**In the meeting**, the notetaker joins as "Tien's notetaker · New Dawn", with its camera and microphone off and its sound muted on this Mac (no echo). Once admitted it turns on captions in its own view and posts a short consent message in the chat:

> Hi — I'm Tien's notetaker (New Dawn). I'm recording audio for Tien's meeting notes; the recording stays on Tien's computer. / Xin chào — tôi là trợ lý ghi chép của Tien (New Dawn)…

It leaves when you press Stop, when the meeting ends, when it is removed, or after 60 s alone.

**Afterwards** the meeting page works as today, with these differences:
- "With the notetaker · Google Meet · 6 people · in for 58 of 60 min".
- **Names on the transcript**: each voice of the call is named after the platform's speaker marks it overlaps most ("Named by Meet"). You are known by your own lines on the microphone, as today. Names are still one click to correct, and People are matched by name and aliases.
- **The participant list becomes the attendees.**
- **Live** with the notetaker: live lines take the name the platform shows for that moment, so names appear while the meeting runs.

**Settings → Notetaker:**
- Its name and message.
- "Sign the notetaker in", once, in its own browser profile, for organisations that refuse anonymous guests.
- "Try it": joins a test meeting and reports each step.

## 3. How it works

```
Start (recording on this Mac, as today: microphone + call audio, D-051)
  └─ + notetaker (Meet/Teams link)
     kernel/bot/ (new): launch Chrome — its own profile in New Dawn's data folder, headful but
     off-screen, muted, fake camera/mic, DevTools on 127.0.0.1 — and open the link
       ├─ platforms/meet.js · teams.js (injected before the page loads):
       │    join (name, camera/mic off, Ask to join) · states (lobby · in · removed · ended)
       │    captions on · consent message · alone detection
       │    audio: RTCPeerConnection override → each remote track → MediaStreamTrackProcessor
       │           → Float32 frames → window.ndAudio(…)   (a DevTools binding: no server, no port)
       │    names: caption rows (name, words, time) · active-speaker marks · participant list
       └─ Rust: frames → a bounded channel, stamped on the recording's clock
The call's channel = the notetaker's audio while it is in the meeting, the Mac's call audio
                     elsewhere (before admission, after a drop)  — spliced by time, so D-051's
                     two-channel pipeline (microphone = you, call = everyone else) is unchanged
Your own voice: the platform also sends it to the notetaker, a moment late. Where your
                microphone hears you speaking, the call channel takes the Mac's call audio
                instead — your own meeting app never plays your voice back, so that audio has
                everyone but you; a call line that still echoes a microphone line is dropped
                (`overheard`, the other way round)
After Stop: notetaker.json (participants, name timeline, chat) beside the recording
  → transcription → voices (FluidAudio) on the call channel, named from the timeline
  → summary → minutes
```

- **Why splice instead of a third channel:**
  - The pipeline already treats "microphone = you, call = the others" (D-051).
  - The notetaker only makes the call channel cleaner and names it.
  - Nothing downstream needs a new case, and a missing notetaker is simply today's recording.
- **Browser:**
  - Proposed: your **installed Google Chrome** with its own `--user-data-dir`. Since Chrome 136 that is required for remote control anyway. It auto-updates, costs no download, and shares no cookies with your browsing.
  - Fallback: **Chrome for Testing**, downloaded on demand like the Whisper models (about 200 MB, pinned, SHA-checked).
  - **Headful but off-screen**: platforms detect headless browsers.
- **Control:** the DevTools protocol from Rust (`chromiumoxide`/`chromey`): inject scripts, add bindings, watch states. No Node or Python sidecar.
- **The link:**
  - The clipboard, or the front tab of Chrome, Safari, Arc or Edge, read through Apple Events. The browser tab needs the Automation permission once.
  - Or typed or pasted.
- **Data:**
  - Migration `0045_notetaker`: `meeting.notetaker` — the platform and the link — and how long it was in.
  - The timelines (participants with join and leave times, caption names, chat) go in `notetaker.json` in the meeting's folder.
- **Rules (D-096, to approve):**
  - Rule 3 gains a second exception: the notetaker's browser loads Meet and Teams pages (and their sign-in pages). New Dawn itself still talks only to `127.0.0.1`.
  - `check-localhost-only.sh` allow-lists `kernel/bot/platforms.rs`.
  - D-005 ("no bot") becomes "the Mac always records; a companion notetaker on this Mac when you send one".
- **Cost while it runs:** Chrome takes about 300–500 MB of RAM and some CPU to decode the call. Its window is small and off-screen, and incoming video is reduced as far as each platform allows.

## 4. Research behind it (2026-12-22)

- **Platforms screen bots** more every quarter:
  - **Google Meet** (since Mar–Apr 2026): suspected bots wait in a separate lobby queue that is denied unless the host admits them. A signed-in notetaker whose email is on the invite skips the waiting room. The Meet Media API is deprecated and shuts on 15 Jan 2027.
  - **Teams**: detected bots wait as "Suspected threats" until approved, and admins can block them.
  - **In this use case you are usually in the meeting** — often the host — so admitting the notetaker is one click in your own window.
- **How open-source bots do it** (Attendee, Vexa, MeetingBot, screenapp, Joinly):
  - Headful Chrome with fake devices.
  - An `RTCPeerConnection` override reads each remote track with `MediaStreamTrackProcessor`.
  - Names come from captions or speaker marks.
  - Their scripts need regular fixes; both Attendee and Vexa shipped fixes the week of this research.
- **What the platforms give for names:**
  - **Meet** sends the three loudest speakers as separate streams and labels captions with names.
  - **Teams** sends mixed audio plus a dominant-speaker mark and named captions.
  - Under crosstalk some lines get no name (Vexa reports 4–7 %); FluidAudio's voices fill those in.
- **Consent:** a visible notetaker with a chat message is the clearest disclosure you can give.
  - Vietnam's Personal Data Protection Law (91/2025/QH15) has applied since 1 Jan 2026 and asks for explicit consent.
  - US all-party states ask everyone's consent.
  - Your word plus the message is the practice.

## 5. Releases

| Release | What | Needs from you |
|---|---|---|
| **0.13.0 Spike** (dev only) | On real meetings you attend from this Mac: the notetaker joins Meet, then Teams; its audio and captions arrive; the splice lines up with the Mac's recording; your own voice is silenced in its channel; names are measured against FluidAudio's voices; CPU and RAM. Go/no-go per platform; installed Chrome vs Chrome for Testing | 2–3 Meet and 1–2 Teams meetings where you admit the notetaker; whether your clients' Meet allows anonymous guests |
| **0.13.1 Companion notetaker for Google Meet** | Start-dialog option and link detection, the notetaker's states in the pill, consent message, leave rules, the spliced call channel, names on voices, participants → attendees, Settings → Notetaker with "Try it", D-096 + migration 0045 | One real meeting |
| **0.13.2 Teams** | Teams join (anonymous or signed in), its "Suspected threats" lobby explained in the pill, dominant-speaker and caption names | One Teams meeting |
| **0.13.3 Names in Live** | Live lines take the platform's name for the moment; Live with the notetaker's cleaner audio | One Live session with the notetaker |
| Zoom | Today's recording, unchanged; revisit if Zoom opens a local route | — |

Upkeep: when Meet or Teams change their pages, the notetaker's script needs a fix. The recording never depends on it, "Try it" finds a break quickly, and the error names the step that failed.

## 6. Risks

| Risk | Effect | Mitigation |
|---|---|---|
| Not admitted, or screened as a bot | No names, no cleaner audio for that meeting | The recording on this Mac goes on regardless; you admit it from your own window; sign it in |
| Page changes | Joining or capture breaks | One script per platform; "Try it"; fall back to the Mac's recording |
| Your voice duplicated in its channel | Double lines | Silenced by the platform's "you are speaking" marks plus your recorded voice; echo lines dropped |
| Clock drift between the notetaker and the Mac | Names on the wrong lines | Frames stamped on arrival against the recording clock; splice boundaries checked in the spike |
| Consent and law | Exposure in client meetings | Visible notetaker and chat message by default; it's your call per meeting |
| RAM and CPU | Slower Mac in long meetings | Only while it runs; small, off-screen window; reduced video |

## 7. Decisions for you

1. **Accept the companion notetaker** and its rule-3 exception (its browser loads Meet and Teams pages), turning D-005 into "the Mac always records; a notetaker goes with it when you send one"? (Proposed: yes.)
2. **Browser**: your installed Chrome with its own profile (proposed), or a downloaded Chrome for Testing (about 200 MB)?
3. **Zoom**: stays today's recording (proposed)?
4. **Name and message**: "Tien's notetaker · New Dawn" plus the bilingual message (proposed), or your wording?
5. **Signed-in notetaker**, optional, for organisations that refuse anonymous guests (proposed: yes; a dedicated account is better than your own)?
6. **Link from your browser's front tab** (needs the Automation permission once), or clipboard and paste only?
