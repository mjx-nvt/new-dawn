# Plan 0.13.2 — Upcoming meetings from your Gmail and Outlook calendars

_2026-12-27 · confirmed ("Let try") and built as 0.13.2 (D-104); the owner changed the refresh: **on open, on wake and on Refresh — no 15-minute timer**. "As built" notes below mark where the build differs. Replaces the 2026-12-23 draft `docs/plan-calendar.md` (never built), which read calendars through the Mac's Calendar app._

**The ask (2026-12-27):**
- "Allow the user to connect Gmail and Outlook to crawl the meetings in the calendar with the link."
- "All those meetings in an **Upcoming meetings** section in the Meetings tab. For a repeating meeting, show this week's only."
- "Not complicated, not authenticating many things: just pull and sync the upcoming meetings. Simple, least permission."
- "Options in Settings to choose the list of brands (now entities, D-103) I may use for each email connected."

---

## 1. Decisions to confirm

Each has my recommendation. Say which to change.

| # | Question | Recommendation |
|---|---|---|
| D1 | How does New Dawn read a calendar? | **A private calendar link** (the calendar's read-only iCal address), pasted once in Settings for each account. No sign-in, no password and no token. The link shows one calendar and can't change anything; you can switch it off by resetting it at Google or Microsoft. New Dawn downloads it when the app opens, when the Mac wakes and on **Refresh** (as built; the 15-minute timer was dropped at the owner's request), which becomes the third exception to "no network beyond localhost" (§4). The two alternatives are weaker for you (§2). |
| D2 | Which events? | **Only events with a Google Meet, Teams or Zoom link.** Declined and cancelled events are left out. One-off meetings: **every upcoming one**. |
| D3 | Repeating meetings? | **Only their occurrences in the next 7 days.** You said "this week"; the difference is Sunday: "this week" would show only Sunday's, while the next 7 days already shows Monday's standup. Say "this week" if you prefer Monday to Sunday. |
| D4 | Entities per account | Settings lets you pick **which entities an account's meetings may use**: one → every meeting from that account gets it automatically; several → each meeting picks one of them in its row (the first preselected); none → any entity, the Default preselected. |
| D5 | What a row does | **Send the notetaker** for Meet and Teams (0.12.10's notetaker, with the title, entity and the entity's meeting type filled in). It's enabled **from 10 minutes before the start**, because the notetaker gives up after 10 minutes alone in a lobby. Zoom: **Record on this Mac** starts a local recording, filled in (as built; planned: open New recording). **Nothing is sent automatically** in this build. |
| D6 | Where | **Settings → Accounts** gains a **Calendars** group above Apple Mail. **Meetings** gains an **Upcoming meetings** section above the list. Nothing on Today in this build. |

---

## 2. Why a private link, not the other two ways

| Way | What it asks of you | Why not first |
|---|---|---|
| **Private link** (D1) | Copy one link per account from Google or Outlook settings | It needs your organisation to allow it for work accounts (§3). It's the least permission of the three. |
| The Mac's Calendar app (EventKit) — the 2026-12-23 draft | Add each account in System Settings → Internet Accounts; New Dawn asks to read **every** calendar on the Mac | **Microsoft 365 work calendars stopped syncing on the Mac** when Microsoft began switching off EWS on 1 Oct 2026, and Apple's fix (Microsoft Graph) isn't in macOS 27.0.1 ([heise](https://www.heise.de/en/news/Exchange-Web-Services-shutting-down-Apple-Mail-is-not-yet-ready-11471692.html), [iGeeksBlog](https://www.igeeksblog.com/apple-mail-microsoft-365-ews/)). Your Outlook meetings would be missing. |
| Sign in with Google / Microsoft | A "Connect" button and consent screens | It means app registrations at Google and Microsoft. Google's calendar permission needs app verification, or you sign in again every 7 days. Your company's IT may have to approve the app. That's the complication you asked to avoid. |

---

## 3. Two checks for you before the build (two minutes)

1. **Google**: Google Calendar on the web → Settings → your calendar → *Integrate calendar*. Is there a **Secret address in iCal format**? Check this for each Google account you'll connect. For a Google Workspace account it may be hidden until the admin allows external sharing of calendars; for Majoris, you're the admin ([Google's help](https://support.google.com/calendar/answer/37648)).
2. **Outlook**: Outlook on the web → Settings → Calendar → Shared calendars → *Publish a calendar*. Is **Can view all details** offered, or only "Can view when I'm busy"? Your organisation decides ([Microsoft's help](https://learn.microsoft.com/exchange/sharing/publish-subscribe-calendars)). "Busy" only would give New Dawn no titles and no Teams links. Outlook would then need the sign-in way, as a later build with your IT's approval.

Don't paste the links here; they go into New Dawn's Settings after the build. **As built:** there is no Check button — **Add** reads the link first and keeps nothing if it fails; the row then says what it found ("Read 27 Dec 2026, 19:49 · 3 upcoming with a link"). Planned: Check would tell you what it found ("9 meetings in the next 7 days, 7 with a link"). That's also how we'll know that a published Outlook calendar carries the Teams links, which I couldn't confirm from Microsoft's documentation.

---

## 4. What you get

**Settings → Accounts → Calendars** (above Apple Mail):
- one row per connected account: the provider's mark, the email you gave it, and its state ("Checked 3 min ago · 12 upcoming", or what went wrong in words, e.g. "Google says this link no longer works — paste the new one");
- **Entities** for that account: chips, with **Choose…** for a checklist of your entities (D4);
- ⋯ **Replace link…** and **Remove**;
- **Add calendar…** opens a sheet:
  - Google | Outlook;
  - your email (the account's name in New Dawn);
  - the link, hidden like a password;
  - three numbered steps for that provider, showing where to copy the link;
  - **Add** (it reads the link first). As built: the add form is inline in the group, not a sheet; entities are toggle chips on the row, not a Choose… checklist; Replace link… and Remove sit on the row.

**Meetings → Upcoming meetings** (above the list; it always shows):

```
Today 10:00–10:45   in 12 min   Weekly partner sync    khoa@fabrik…  [Teams]   [● Fabrikam ▾] [Send the notetaker]
Tue 14:00–15:00                 Board prep             pvk@majoris…  [Meet]    [● Majoris]   [Send the notetaker] (from 13:50)
Wed 09:00–09:30                 Vendor call            pvk@majoris…  [Zoom]    [● Majoris]   [Record on this Mac]
```

- soonest first; a repeating meeting shows a small ↻;
- the account as a neutral chip; the entity as a chip, or a select when the account allows several (D4);
- once sent, the row says **Recording · Open** and links to its meeting; afterwards **Recorded · Open** (as built: the notetaker's own states show on the meeting and in the toolbar, not in the row);
- **Refresh** at the right of the section's title;
- nothing connected: 2–3 ghost rows and "Connect a calendar in Settings → Accounts" (ghost pattern);
- no meetings: ghost rows and "No meetings with a link coming up".

---

## 5. How it works

- **`kernel/calendar/`** (new), the only place that touches calendars:
  - `fetch.rs` is the one file that downloads. HTTPS GET only, to `calendar.google.com`, `outlook.office365.com`, `outlook.live.com` or `outlook.office.com` (refused otherwise), at most 10 MB, a 30 s timeout, no cookies, redirects only within those hosts. Debug builds also accept `127.0.0.1` for tests.
  - `ics.rs` reads the feed:
    - events, repeats with their exceptions and moved occurrences (the `rrule` crate), and time zones (as built: the feed's own VTIMEZONE rules, which covers Outlook's Windows names without a table; IANA names via `chrono-tz`);
    - drops your declined events (your attendee status under that account's email) and cancelled ones;
    - finds the link in the event's URL, location, description or Google's and Microsoft's own conference fields, as built, `ics::join_link` with the same hosts as the notetaker's `Platform::of` (Zoom added).
  - `mod.rs` refreshes every account when the main window loads, when the Mac wakes (`NSWorkspaceDidWakeNotification`, retried at 5 / 20 / 40 s while offline) and on Refresh — no timer. It keeps the upcoming list **in memory only** and tells the window when it changes.
- **The link lives in `calendar-links.json`** (owner-only 0600, in the data folder; as built — the Keychain would ask for your password after every update, because the app is ad-hoc signed), never in a database, a backup or a log. Backups therefore don't carry it: on a new Mac you paste it again.
- **Kept in the library** (migration 0051, reviewed by `migration-safety` before it runs):
  - `calendar_account`: id, provider, email, the allowed entities (a JSON array), last checked, last problem;
  - `meeting.calendar_event` (nullable): the event and occurrence a meeting was recorded from, so its row can say **Recorded**.
  - No event is copied into a database.
- **Send the notetaker** uses the recorder's existing start, with the link, the event's title, the entity and its meeting type, and that `calendar_event`. Everything after that is 0.12.10's notetaker.
- **Rule 3** in CLAUDE.md gains the third exception (D-104), and `scripts/check-localhost-only.sh` allows those three hosts in `fetch.rs` only.

---

## 6. Work packages, in build order

One commit per package. Each is green on clippy `-D warnings`, the tests, tsc and the localhost check.

**P1. Reading calendar links (backend).** Size M.
- Migration 0051, `kernel/calendar/{mod,fetch,ics}.rs`, the links file, thin commands (accounts, add, set entities, replace link, remove, upcoming, refresh), and the `CalendarChanged` event.
- Tests on feeds shaped like Google's and Outlook's:
  - a weekly meeting with a skipped week and a moved occurrence;
  - a Windows time zone;
  - a declined event and a cancelled one;
  - links in each field;
  - the next-7-days window;
  - a refused host;
  - a feed too large.

**P2. Settings → Accounts → Calendars (UI).** Size M.
- The group, the Add sheet with each provider's steps, Check, the Entities chooser, Replace link and Remove.

**P3. Meetings → Upcoming meetings (UI).** Size M.
- The section, rows, the entity chip or select, Send the notetaker (from 10 minutes before), Zoom → New recording filled in, the notetaker's state and **Recorded**, Refresh, and the ghost states.

**P4. Documents.** Size S.
- D-104 (calendar links; rule 3's third exception) and CLAUDE.md's rule 3 and "Never do".
- `plan-calendar.md` marked as replaced; LAST_BUILD; version 0.13.2.

---

## 7. Acceptance — 0.13.2

**Automated**
- [ ] clippy, all tests (P1's feeds included), tsc and the localhost check (only `fetch.rs` names the three hosts).
- [ ] `migration-safety` on 0051 before it runs; `architect-reviewer` on the release diff, with its must-fix items fixed.

**In the dev app** (fixture feeds served on 127.0.0.1)
- [ ] Add a Google-shaped and an Outlook-shaped calendar: Check counts the meetings.
- [ ] Upcoming lists the one-offs and only the next 7 days of a weekly meeting, without the declined or cancelled events.
- [ ] One entity is set by itself; with several, the select offers only those.
- [ ] Send is disabled until 10 minutes before the start; Zoom opens New recording filled in.
- [ ] Remove deletes the link from `calendar-links.json`. Nothing of the link appears in `library.db`, the backup or the log.
- [ ] Light and dark.

**For you, after the release**
- Paste your real links.
- Send the notetaker from a row into a real Meet and a real Teams meeting.

---

## 8. Risks

| Risk | Effect | Answer |
|---|---|---|
| Your organisation hides the secret address or limits publishing to "busy" | That account shows no titles or links | §3's check before the build; Outlook would then need the sign-in way, as a later build |
| Outlook's published calendar refreshes slowly | A meeting added minutes ago appears late | Said in the Add sheet; New Recording with a pasted link still works as today |
| A link not in the published text (only in an attachment) | The meeting isn't listed | Check shows "N events without a link" so it's visible |
| New Dawn not running | Nothing is fetched, nothing is sent | It lives in the menu bar; the row shows when it last checked |

## 9. Later (not in this build)

Automatic sending and a reminder two minutes before; Upcoming on Today and in the menu bar; the invitees becoming the minutes' attendees; remembering the entity picked for a repeating series; the sign-in way for Outlook if §3 needs it.
