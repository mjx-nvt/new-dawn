# Plan 0.13.9 — One Inbox in Projects, New Dawn's own mailbox, Minutes sent, a project's meetings

_2026-12-29 · draft v2. Your answers:_
- _New Dawn gets a mailbox of its own: you forward the conversations you want to it._
- _No AI on arrival._
- _A meeting is in one project; a project holds many meetings._
- _The tick starts unticked, and Today looks back 30 days._

> **As built (0.13.9, D-110)** — where the build differs from this draft:
> - There is no `email_thread` table. A conversation is the emails sharing `email_item.thread_key` (the bare subject), and filing one email files its conversation in one UPDATE.
> - The mailbox lives in **Settings → Accounts** (after Calendars), not in a Mailbox pane of its own.
> - The meeting's project is `meeting.project_id` + `project_by` ('you' | 'series' | 'agent'). `project_meeting` was copied in once and is no longer written.
> - No Project field in Import audio or the start sheet: the meeting page's select, the series rule and the agent fill it.
> - Not tested with a real Gmail account before release (the owner tests it).

_One release (0.13.9): the four parts are built in one run as checkpoint commits, then released together._

**The ask (2026-12-28):**
- One Inbox, in Projects, instead of the Email page beside it.
- Each project has its **email track**: only the conversations ("loops") you choose, kept until the project is done, then archived or deleted with it.
- A **Minutes sent** tick on each meeting, seen on opening the app.
- Projects and meetings connected, both ways.

| Part | What you get | Size | Schema |
|---|---|---|---|
| **A · One Inbox** | Projects → Inbox has two tabs, Emails and Notices; the sidebar's Email row goes | M | — |
| **B · New Dawn's mailbox** | A Gmail address of New Dawn's own. You forward conversations to it, by hand or with a rule. New Dawn reads it, files each email into its project, and shows it on the project's **Emails** tab. Archive keeps the emails, delete removes them | L | 0054 |
| **C · Minutes sent** | A tick on every summarised meeting (on the meeting, in the list, on the project); **Minutes to send** on Today; a count on Meetings | S | 0054 |
| **D · A project's meetings** | A meeting is in one project, picked on the meeting or when it starts; the next meeting of a calendar series joins its project; the project lists its meetings, the next one included; a Project filter in Meetings | M | 0054 |

All four parts share one migration, `0054_project_mail.sql`, which is additive only.

---

## 1. What's true today (checked 2026-12-28)

**Email** (sidebar, `src/modules/email/EmailPage.tsx`, `modules/inbox.rs`, D-056) reads one email at a time, from one of two sources:
- the email selected in Apple Mail, through AppleScript;
- an .eml file.

The **Email reading agent** reads it and proposes the owner's tasks, project updates, others' commitments and Intake requests. Nothing ties an email to a project, and nothing follows a conversation.

**Projects → Inbox** (`InboxPage.tsx`, D-075) is Plane's notices about work items, a different inbox.

**Projects and meetings** (`project_meeting`, migration 0016):
- The links are many-to-many.
- The only writer is the **Projects agent**: after a summary it links a meeting to each project it found updates for.
- The project's Overview lists its meetings; the meeting shows no project.
- New recordings have no project field.
- A meeting recorded from the calendar keeps `calendar_event = "<uid>@<start>"`, so a repeating series shares the uid.

**Minutes sent**: nothing records it.

**Network** (rule 3): the exceptions are model downloads, the notetaker's Chrome, the calendar links and Claude/Gemini. Nothing reads a mailbox.

**Checked on the web (2026-12-29)**:
- Consumer Gmail still reads over IMAP with an **app password**, which needs 2-Step Verification.
- Google Workspace accounts may be limited to OAuth by their admin.
- **Microsoft 365 blocks Outlook rules that auto-forward to an outside address by default** (bounce 5.7.520), unless the admin allows it.
- A message forwarded by hand always goes through.

---

## 2. Part A — One Inbox, in Projects

**What you get**
- The sidebar loses **Email**. **Projects → Inbox** gets a segmented control: **Emails · Notices** (`?tab=emails|notices`, Emails first).
- **Emails** shows every email New Dawn holds, newest first:
  - what arrived in its mailbox (Part B);
  - the email read from Mail or from an .eml file, as today.
- Each email has:
  - a **project chip** when it is filed in a project;
  - an **unread dot** until opened;
  - **Add to project…**: files it, and later emails of the same conversation follow it into that project;
  - **Read with AI**: the Email reading agent's proposals, as today, on demand only;
  - its proposed tasks (Add to Tasks · Dismiss);
  - **Forget**.
- At the top:
  - **Refresh**, which reads the mailbox now;
  - "Checked 10:42", or the problem in words;
  - Read the email selected in Mail;
  - Open an .eml file….
- A filter: **All · Not in a project**.
- **Notices** is today's Inbox, unchanged.
- The rail's Inbox count and Today's "Waiting for you" add the unread emails.
- ⌘K "Email" becomes "Inbox". `/email` opens `/projects/inbox?tab=emails`.

**Work packages**
- A1. `InboxPage.tsx`: the two tabs; the notices list moves under Notices unchanged.
- A2. `EmailPage.tsx` becomes `src/modules/projects/InboxEmails.tsx`, with the chip, dot, filter, Add to project… and Read with AI. `src/modules/email/` goes.
- A3. Sidebar row, router redirect, CommandMenu entry.
- A4. `inbox::list`:
  - returns the project, `read_at`, and whether the agent has read the email;
  - Reading an email no longer runs the agent by itself: Read with AI does.
  - Reading from Mail or a file still runs it at once, as today.

**Done when**: the sidebar has no Email row; Inbox → Emails does all the Email page did; old links land there.

With Projects turned off (D-059), the Inbox is hidden and its emails are kept, like the rest of Projects.

---

## 3. Part B — New Dawn's own mailbox

**The idea**: you make a Gmail address for New Dawn alone (for example `yourname.newdawn@gmail.com`). Anything you forward to it lands in New Dawn, filed into its project. The address takes two kinds of forwarding:
- **by hand**: forward any email to it, from Outlook, Gmail or your phone;
- **by a rule** in your mail app, for a whole conversation: "subject contains *Block B handover* → forward to …".

New Dawn reads that one mailbox and nothing else. It never sends, deletes or marks anything there.

**Setting it up** (Settings → **Mailbox**):
1. The address, and its **app password**. The pane links to Google's App passwords page and explains the 2-Step Verification it needs.
2. **Test**: New Dawn signs in once and says how many emails are waiting.
3. The pane says:
   - which address to forward to;
   - the `+` addresses for each project (below);
   - the Outlook catch: a work Microsoft 365 account may refuse auto-forwarding to an outside address unless its admin allows it. Forwarding by hand always works.
   - If you set up forwarding from a Gmail account, Google first sends a confirmation email to New Dawn's address. It shows in Inbox → Emails like any other, so you can read the code there.
- The password is kept in `mail-account.json` (owner-only, 0600, beside `cloud-keys.json`). It is never in a database, a backup or a log. **Remove** deletes it.

**Where each email goes**, in this order:
1. **A project's own address**: Gmail delivers `box+ctso@gmail.com` to `box@gmail.com`. An email sent to the `+ctso` address goes to the project whose identifier is CTSO. A rule for a project's conversation uses that project's address. The project's Emails tab shows its address with a Copy button.
2. **A conversation already filed**: same subject, without Re:/Fwd:/FW:/AW:/TR:. The email joins that conversation's project.
3. **Otherwise**: Inbox → Emails, not in a project, where **Add to project…** files it. From then on, step 2 files that conversation's later emails.

**What an email shows**: a forwarded email names you as its sender. New Dawn reads the forwarded part to show who really wrote it, and when:
- Outlook's "From: … Sent: … To: … Subject: …" block;
- Gmail's "---------- Forwarded message ---------" block.

When neither is found, it says "Forwarded by you". A rule that **redirects** (Outlook's "Redirect to") keeps the real sender anyway.

**When**: 60 s after launch, when the Mac wakes, every 15 minutes while New Dawn runs, and on Refresh.

**A project's Emails tab** (always on, beside Overview and Work items):
- its forwarding address and Copy;
- **Add .eml files…**, or drop .eml files on the tab;
- the conversations, newest email first. Each shows:
  - its subject, the people in it, the number of emails, the last date, and "2 new" until opened;
  - when opened: its emails oldest first (from, to, date, text), each with **Read with AI**;
  - **⋯ Move to project…** and **Remove from project**. Removing sends the conversation back to the Inbox; it isn't deleted.

**Done, archived, deleted**:
- A **Done** or **archived** project takes no new email. What arrives for it lands in Inbox → Emails with "Project CTSO is archived — remove its forwarding rule". Its conversations stay on its tab, read-only.
- **Restore** files them again.
- **Delete project** deletes its conversations and their emails from New Dawn, and the confirm text says so. The copies in New Dawn's Gmail stay: New Dawn never deletes there. Decided proposals stay, unlinked, as Forget does now.

**Work packages**
- B1. Migration 0054:
  - `email_thread`: id, project_id → project ON DELETE CASCADE, subject, `key` (the subject folded), timestamps, UNIQUE (key). A conversation is in one project.
  - `email_item` gets:
    - `thread_id` → email_thread ON DELETE CASCADE;
    - `recipients`;
    - `read_at`;
    - `agent_at` (existing rows set to `created_at`: all were read by the agent);
    - `mailbox_uid`;
    - `orig_sender`, `orig_date` (from the forwarded block).
  - Source gains `'mailbox'`.
  - The mailbox's UIDVALIDITY, last UID, checked time and problem go in the library's settings.
  - Reviewed by `migration-safety`, including whether `email_item_bd` runs for emails removed through the cascade. If it doesn't, the delete clears their proposals in Rust first.
- B2. `kernel/mail/imap.rs`, New Dawn's own small IMAP reader. It runs over the `tokio-rustls` and `rustls-platform-verifier` already in the tree, so there is **no new dependency**, as `eml.rs` is our own reader.
  - Commands: TLS to `imap.gmail.com:993`, then `LOGIN`, `EXAMINE INBOX` (read-only), `UID SEARCH UID n:*`, `UID FETCH … BODY.PEEK[]`, `LOGOUT`.
  - Bounds: a time limit; 25 MB an email (the .eml limit); 200 emails a run, the rest at the next.
  - A changed UIDVALIDITY reads from the start again; Message-ID dedupe keeps that safe.
  - `kernel/mail/mod.rs`: the account file, the timer, and the run that passes each email to `eml::parse` and then to the filing.
- B3. `modules/mail_track.rs`:
  - `file(email)`: the three routing steps, plus the forwarded-block reader;
  - `add_to_project(email|thread, project)`, `remove(thread)`, `move_to(thread, project)`, `add_files(project, paths)`.
  - Unit tests: `+tag` and subject routing, Outlook and Gmail forwarded blocks (made-up text), an archived project's email going to the Inbox.
- B4. Rule 3 gets a fifth exception, written into CLAUDE.md, D-110 and `check-localhost-only.sh`'s notes:
  - only `kernel/mail/imap.rs` may connect;
  - only to `imap.gmail.com:993`, over TLS;
  - read-only;
  - only when the owner set up New Dawn's mailbox.
- B5. UI:
  - Settings → Mailbox pane;
  - `src/modules/projects/ProjectEmails.tsx`, the tab with the conversations and the drop target;
  - bridge hooks in `src/kernel/bridge/inbox.ts`.
- B6. Delete project names its conversations. Archive and Done are checked when filing.

**Done when**, on the dev app with a **new, made-up Gmail account** that you create (with an app password you paste into the dev app, never into chat):
- an email sent to `…+test@` lands in project TEST;
- an email forwarded by hand shows its real sender;
- a reply to a filed conversation joins it;
- an unrouted email waits in the Inbox, and Add to project… files it and its later replies;
- an archived project's email goes to the Inbox with the notice;
- Delete removes the emails from New Dawn.

The dev mailbox gets only made-up emails.

---

## 4. Part C — Minutes sent

**What you get**
- **On the meeting**: a **Minutes sent** tick in the facts row, on every tab, once the meeting has a summary.
  - Ticked, it reads "Minutes sent · 28 Dec".
  - You can untick it.
  - Only you tick it: opening Mail isn't sending.
- **Meetings list**:
  - each summarised row has the tick at its right, tickable without opening the meeting;
  - the Status filter gains **Minutes not sent**.
- **Today**: **Minutes to send**, right after Due today.
  - It lists summarised meetings of the last 30 days without the tick, oldest first: tick, title, date, entity, **Open the minutes**.
  - Empty: "All minutes sent".
- **Sidebar**: Meetings shows the same count.
- **The project's meetings** show the tick too.
- Every meeting starts unticked. Today looks back 30 days; older ones are found through the filter.

**Work packages**
- C1. Migration 0054: `meeting.minutes_sent_at TEXT`.
- C2. `meetings::set_minutes_sent(id, sent)`.
  - `Meeting` carries `minutes_sent_at`.
  - Today and the sidebar count use one query: summarised, not ticked, held within 30 days.
- C3. `MinutesSentTick`, one component used in all four places. The list row becomes a card holding the link plus the tick, so the tick isn't nested in the link.

**Done when**: a tick anywhere shows everywhere at once, and Today's count and the sidebar's agree.

---

## 5. Part D — A project's meetings

**What you get**
- **A meeting is in one project, or none.**
  - On the meeting: a **Project** select in the facts row ("No project" + the open projects); the project's chip opens it.
  - **New recording, Import audio and the notetaker**: an optional **Project** field beside Entity.
- **Calendar series**:
  - A meeting recorded from a repeating calendar event goes into the project its earlier occurrences are in.
  - The Upcoming rows (Today, Meetings) show that project's chip.
- **Projects agent**:
  - It fills in the project only when nobody chose one: it found updates for exactly one project, and the meeting has none.
  - What you choose, "No project" included, it never changes.
  - Its updates for other projects are still proposed there, as now.
- **Meetings list**: the project chip beside the entity chip, and a **Project** filter.
- **On the project**, the Overview's **Meetings** section:
  - **Next**: the next occurrence of its calendar series, when there is one ("Thu 2 Jan, 10:00 · Weekly site meeting").
  - Its meetings, newest first: date, title, status, Minutes sent tick.
  - **+ Add a meeting** (search by title; a meeting in another project moves, and the picker says from where).
  - **×** sets a meeting to No project.
  - Ghost rows when empty.
- **Existing links**: a meeting linked to exactly one project keeps it. A meeting the agent linked to several gets none, and you pick. The build notes say how many there were.

**Work packages**
- D1. Migration 0054:
  - `meeting.project_id → project ON DELETE SET NULL`, with an index;
  - `meeting.project_by` ('you' | 'series' | 'agent', NULL while never set);
  - filled from `project_meeting` where a meeting has exactly one link (`project_by = 'agent'`).
  - `project_meeting` stays in place, but is no longer read or written.
- D2. Rust:
  - `meetings::set_project(id, project|None)` (sets `project_by = 'you'`);
  - the start, import and notetaker requests take `project_id`;
  - `calendar::series_project(uid)`;
  - `projects::follow` sets the project only when `project_by IS NULL`;
  - the dossier's meetings come from `meeting.project_id`, with status and `minutes_sent_at`;
  - "Next" reads the calendar's upcoming occurrences (already read for Today), filtered by the uids of the project's meetings.
- D3. UI:
  - the Project select (meeting facts, `MeetingFields`);
  - the project chip (list row, Upcoming rows);
  - the Project filter;
  - the project's Meetings section.

**Done when**:
- choosing on the meeting shows on the project, and the reverse;
- a re-summary never overrides your choice;
- a made-up recurring event's second meeting joins the project by itself.

---

## 6. Choices taken

1. **New Dawn's mailbox is a Gmail address you make for it**, read over IMAP with an app password. iCloud or Fastmail can be added later if wanted.
2. **Routing**: a project's `+identifier` address first, then the conversation's subject, else the Inbox.
3. **No AI on arrival**: Read with AI on each email, when you want it.
4. **One project per meeting, and one per conversation.**
5. **Minutes sent** is a manual tick that starts unticked; Today looks back 30 days.
6. **Archive and Done** keep the emails and file no new ones. **Delete** removes them from New Dawn, not from Gmail.

## 7. Checks (as every build)

- cargo test, clippy, tsc, the localhost check with the new exception, migration-safety on 0054, the architect-reviewer, and `/build-check`.
- The dev app in light and dark, on made-up data and a made-up Gmail account only.
- No real email is read by the dev app, and none is sent to Gemini.

## 8. Not in this plan

- Sending or replying from New Dawn.
- Deleting or archiving in Gmail.
- Outlook or Microsoft 365 mailboxes read directly: they need Microsoft sign-in (OAuth), which is not simple.
- Pushed mail (IMAP IDLE): every 15 minutes is enough for now.
- AI reading on arrival.
- Ticking Minutes sent from a sent email.
- The CRM's Emails tab (Apple Mail by address, D-066) stays as it is.
