# Plan — your accounts' calendars: upcoming meetings, one click to send the notetaker (draft for approval)

_2026-12-23 · for the owner's go · touches D-066 (local sources), D-096 (the notetaker)_

> **Replaced (2026-12-27):** never built. `docs/plan-0.13.2.md` (D-104) reads each calendar by its private link instead of the Mac's Calendar app — Microsoft 365 calendars stopped syncing to the Mac when EWS began switching off.

> **Waits for plan v6 (2026-12-26):** workspaces are being removed (`docs/plan.md`, plan v6). Wherever this plan says an account's meetings "go to a workspace", read **"get a tag"** (the tag brings its brand and default meeting type). Decision numbers move after v6's D-097–D-101.

**The ask (2026-12-23):** connect several email accounts to New Dawn; New Dawn finds the upcoming meetings in them; one click sends the notetaker into a meeting; every upcoming meeting shows which account it comes from.

## 1. The shape in one paragraph

An email account and its calendar are one account on this Mac (System Settings → Internet Accounts: Google, Microsoft Exchange, iCloud, other CalDAV). Apple Mail already reads the mail side for New Dawn (D-066). This plan adds the **calendar side, read locally through Apple's EventKit** — no password, token or network in New Dawn, the same way Mail is used today. New Dawn lists the Mac's accounts in **Settings → Accounts**; for each you choose whether it's shown, its **tag** (a short label and a colour dot), and **which workspace its meetings belong to**. An **Upcoming** list (Today and Meetings) shows the next meetings from every shown account, each with its tag and its platform (Meet, Teams, Zoom, in person), and one button: **Send the notetaker** (or **Record on this Mac** for Zoom and in-person). A sent meeting is a normal New Dawn meeting, already titled, in the right workspace, linked to its calendar event.

## 2. The one hard fact: Microsoft 365 work calendars on a Mac, December 2026

- Microsoft began switching off Exchange Web Services (EWS) in Exchange Online on 1 Oct 2026; the permanent shutdown is 1 Apr 2027. Apple's Mail, Calendar, Contacts and Reminders on the Mac still use EWS for Microsoft 365 work accounts, so **those accounts may have stopped syncing**; Apple says it is moving them to Microsoft Graph "in a future macOS 27 update" (not in the 27.2 betas). Google, iCloud, CalDAV and on-premises Exchange are unaffected; iPhone and iPad use ActiveSync and are fine. ([MacRumors](https://www.macrumors.com/2026/10/01/apple-mail-mac-stop-sync-microsoft-365/), [heise](https://www.heise.de/en/news/Exchange-Web-Services-shutting-down-Apple-Mail-is-not-yet-ready-11471692.html))
- Your Teams meetings come from a Microsoft 365 work account ("Khoa, Pham Viet"). **Whether its calendar reaches the Mac today decides Phase 3.** The check takes ten seconds: open the Calendar app — do this week's work meetings show?
- If they don't, three ways, in order of preference:
  1. **Your IT re-enables EWS for Apple's apps** (tenant setting, allowed until April 2027) or **Apple ships Graph in macOS 27.x** — nothing to build; the local path covers it.
  2. **Zero-code stopgap:** publish the work calendar from Outlook on the web as an ICS link and subscribe to it in the Calendar app; it then appears through EventKit like any calendar (read-only, refreshed by Calendar; your organisation may forbid publishing).
  3. **A direct Microsoft 365 connection in New Dawn** (Phase 3): sign in with Microsoft, read-only `Calendars.Read` through Microsoft Graph — the first account New Dawn itself talks to the internet for, so a third rule-3 exception (D-097), an app registration in Microsoft Entra, tokens in the macOS Keychain, and possibly your company admin's consent for a third-party app.

## 3. What you see

**Settings → Accounts** (the pane exists, D-066) gains a **Calendars** group, one row per account on the Mac:
- the account as the Mac names it (e.g. `khoa@majorisdigital.co`, `Google`, `iCloud`), its calendars below it (each can be hidden — holidays, birthdays);
- **Show its meetings** (on/off);
- **Tag**: a short label (defaults to the domain: "majorisdigital", "contoso", "gmail") and a colour dot from an 8-colour account palette (the closest to its colour in Calendar at first);
- **Meetings go to**: a workspace (or "the current workspace") — so a Contoso meeting is recorded into Contoso with Contoso's default meeting type;
- **Send the notetaker by itself**: Off · To online meetings (Phase 2);
- under the group: "Accounts are added in System Settings → Internet Accounts" with a button that opens it, and (Phase 3) **Connect Microsoft 365…**.

**Upcoming** — on **Meetings** (a section above the list) and **Today** (a "Next meetings" section first). Today + the next 7 days, soonest first; declined, cancelled and all-day events left out. A row:

```
10:00–10:45  in 12 min   Weekly partner sync                      [● contoso] [Teams] 6 people  [Send the notetaker]
14:00–15:00  Tomorrow    Board prep                               [● gmail] [Meet]   3 people   [Send the notetaker]
16:00–16:30  Tomorrow    Coffee with Mai · Bean Corner             [● majoris] In person          [Record on this Mac]
```

- the tag chip (dot + label) is the account; hovering says the account and the calendar;
- the platform chip comes from the meeting link found in the event (its URL, location or notes); Zoom says "Zoom · recorded on this Mac";
- one action per row; once sent the row shows the notetaker's state from the record pill (joining · waiting to be let in · in · 5) and links to its meeting; after, **Recorded** with the meeting's link;
- empty: the section stays with 2–3 ghost rows and "No meetings in your calendars this week" (ghost pattern); no permission yet: "Allow Calendar access" (one click, the macOS prompt).

**The same tag everywhere a meeting from an account appears**: the meetings list, the meeting page's facts row ("From contoso · Teams · invited 6"), Today's meetings, the record pill's tooltip. (Later, the Email page's threads carry the tag of the Mail account they came through.)

**New recording** (Phase 2): above the Meeting link field, "From your calendar" lists the next three online meetings; picking one fills the link, title and workspace.

**Reminders** (Phase 2): two minutes before an online meeting that nothing is recording, a notification "Weekly partner sync starts in 2 min · contoso" — clicking it opens New Dawn on Upcoming with that row focused; the menu-bar menu shows "Next: Weekly partner sync 10:00" with **Send the notetaker**.

## 4. How it works

**Reading the calendars — a small Swift helper, `newdawn-calendar`** (`src-tauri/helpers/calendar.swift`, built by `build.rs` like `newdawn-translate`): EventKit, full read access (`NSCalendarsFullAccessUsageDescription` in `Info.plist`, macOS 14's `requestFullAccessToEvents`). Commands:
- `accounts` → each `EKSource` (identifier, title, type) with its event calendars (identifier, title, colour);
- `events --from --to` → each event: calendar, identifier (+ occurrence date for repeats), title, start/end, all-day, location, URL, notes, organiser, attendees (name, email, your own status), status;
- `watch` → a line whenever `EKEventStoreChangedNotification` fires (an account synced), so the list refreshes without polling.
It runs on demand like the translation helper; nothing it reads is written anywhere except what New Dawn keeps below. Through `kernel/calendar.rs` (owns the helper, parses, caches the next 7 days in memory, emits `CalendarChanged`); no module calls the helper directly (rule 2's spirit, like `kernel/ai`).

**Finding the meeting link**: the first `meet.google.com/…`, `teams.microsoft.com/…`/`teams.live.com/…`, `zoom.us/j/…` in URL → location → notes, read by the notetaker's own `Platform::of` so the two never disagree. To verify in the spike on your real events: Google adds "Join with Google Meet" to events it serves over CalDAV; Exchange events carry Teams' "Join the meeting" link in the body.

**Kept in New Dawn** (append-only migrations, reviewed by `migration-safety`):
- registry: `calendar_account` — the Mac source's identifier, shown, label, colour (a token name), workspace, auto-send; `calendar_hidden` — calendars left out; `calendar_send` — a choice per event (scheduled send, skip) for Phase 2.
- workspace: `meeting.calendar_event` + `meeting.calendar_account` (nullable) — the meeting knows its event (the Upcoming row shows "Recorded") and its tag.
No event is copied into a database: the calendar is the source, read again when it changes.

**One click — Send the notetaker**: the recorder's existing `start` with the event's link, title, start time, the account's workspace and that workspace's default meeting type and language; the invitees' names and emails go with it (Phase 4 turns them into the minutes' attendees). Everything after is 0.12.10's notetaker.

**Scheduled and automatic sending** (Phase 2): a per-event "Send at start" and a per-account "to online meetings" rule; a small scheduler in `kernel/calendar.rs` starts the recording one minute before the start (the notetaker waits in the lobby up to 10 minutes). Limits, said in the UI: New Dawn must be running (it lives in the menu bar); one recording at a time — if one is running, the next meeting's row says "Busy — recording Weekly sync" and offers **Stop and send**.

**Account colours**: an 8-colour account palette added to `tokens.css` (`--account-1…8`, light and dark), used only as 8 px dots inside neutral chips — never fills or washes (D-033's "tint sparingly"); orange stays the one primary.

## 5. Phases

| Build | What | Needs from you |
|---|---|---|
| **Spike** (dev only, ~an hour) | The helper lists your accounts and this week's events; checks which accounts come through (Google? your Microsoft 365?) and where each event's link sits | One click on the Calendar permission prompt; the ten-second Calendar check (§2) |
| **0.12.11 Upcoming** | Settings → Accounts → Calendars (show, tag, workspace); Upcoming on Meetings and Today with tags and platform chips; Send the notetaker / Record on this Mac in one click; meeting ↔ event link; tags on meetings; D-097 | — |
| **0.12.12 Before the meeting** | Send at start (per event), auto-send rule (per account), the two-minute reminder, the menu-bar "Next", New recording's "From your calendar" | Which accounts, if any, send the notetaker by themselves |
| **0.12.13 Microsoft 365 direct** (only if §2 says so) | Sign in with Microsoft (PKCE, loopback redirect on 127.0.0.1), Graph `calendarView` read-only every 5 minutes, `onlineMeeting.joinUrl` for the link, Keychain tokens, Disconnect; rule 3's third exception; an Entra app registration | Your company's policy on third-party apps (admin consent) |
| **Later** | Invitees → the minutes' attendees (matched in People; the notetaker's participant list says who came); a prep card from the event's notes, the CRM and past meetings with the same people; the Email page's threads tagged by account | — |

## 6. Decisions to confirm

1. **Local first (EventKit) — yes?** Accounts are added once in macOS; New Dawn holds no passwords or tokens and opens no connection (recommended; same as Mail, D-066). The direct Microsoft 365 connection only if your work calendar can't reach the Mac.
2. **Account → workspace** — each account's meetings go to a workspace you choose (recommended: yes; it's what a person working across several companies needs).
3. **The window** — today + the next 7 days (recommended), declined/cancelled/all-day left out.
4. **Automatic sending** — off by default; per account or per event in Phase 2.
5. **Which accounts** you'll connect (e.g. personal Gmail, Majoris Google Workspace, Contoso Microsoft 365) — and whether your Microsoft 365 meetings show in the Calendar app today.

## 7. Risks

| Risk | Effect | Answer |
|---|---|---|
| Microsoft 365 not syncing on the Mac (EWS) | Teams meetings from work missing | §2: IT setting / Apple's update / ICS stopgap / Phase 3 |
| A link only in an attachment or a rich-text field EventKit doesn't expose | Row shows "No link" | Paste the link once (the row then remembers it); checked in the spike |
| New Dawn not running at a scheduled start | Notetaker doesn't join | It lives in the menu bar; the row says so; a missed start shows as "Missed — send now?" |
| Two meetings at once | Only one recording at a time | "Busy — recording …" with Stop and send |
| Calendar permission denied | No Upcoming | The section's own "Allow Calendar access" + System Settings link |
