#!/usr/bin/env bash
# New Dawn — fail if any URL in app code points anywhere but localhost.
# Rule 3 in CLAUDE.md: no network except localhost. Exceptions, outside the scanned folders:
# model downloads in kernel/ai/models.rs (D-014) and the updater endpoint in
# src-tauri/tauri.conf.json (D-031: github.com, only for the check the user runs or the daily one).
# Lines that are comments
# (//, #, *, /*, <!--) are ignored so documentation links are allowed, and
# XML/SVG/OOXML namespace URLs inside xmlns="…" are ignored because they are identifiers, not requests.
# One exception (CLAUDE.md rule 3, D-014): huggingface.co model downloads in kernel/ai/models.rs.
# Not scanned: FluidAudio's own source (src-tauri/helpers/voices/FluidAudio, a pinned submodule,
# D-094) — its model downloader is switched off (ModelHub.offlineMode) and never called by
# helpers/voices/Sources/main.swift, which is scanned like the rest.
# Second exception (D-096): the companion notetaker opens the owner's Google Meet / Teams link in its
# own Chrome — kernel/bot/session.rs reads and checks those links; New Dawn itself still talks only to
# Chrome through a pipe (no port).
# Third exception (D-104): the owner's private calendar links. kernel/calendar/fetch.rs is the one
# file that downloads (HTTPS GET, calendar.google.com / outlook.office365.com / outlook.live.com /
# outlook.office.com only, checked in code); ics.rs and mod.rs only read Meet/Teams/Zoom links in the
# calendar text and hold test fixtures. reqwest is used in fetch.rs alone (checked below).
# Fourth exception (D-107): Claude or Gemini, only when the owner chooses one in Settings → Models
# with their own key. Only kernel/ai/cloud/ may reach them: claude.rs through the official SDK (the
# `anthropic` crate, which knows api.anthropic.com itself), gemini.rs at
# generativelanguage.googleapis.com. Both checked below.
# Fifth exception (D-110): New Dawn's own mailbox. kernel/mail/imap.rs alone opens a TLS connection,
# to imap.gmail.com:993 (IMAP over TLS, not a URL), with the owner's address and app password, when
# the app opens, every 15 minutes, on wake and on Refresh. Checked below.
# Not a request: the entity footer editor (D-103) adds https:// to a link the owner types for the
# printed minutes; New Dawn never opens it (openOnClick off).
set -euo pipefail

cd "$(dirname "$0")/.."

allowed='https?://(localhost|127\.0\.0\.1)([:/]|$)|https?://(ipc|asset)\.localhost|https?://schema\.tauri\.app|xmlns(:[a-z0-9]+)?="http://(www\.w3\.org|schemas\.openxmlformats\.org)/'

violations=$(grep -rnE 'https?://' --include='*.rs' --include='*.ts' --include='*.tsx' --include='*.js' --include='*.json' --include='*.html' --include='*.css' --include='*.swift' src-tauri/src src-tauri/helpers src-tauri/resources/bot src 2>/dev/null \
  | grep -vE '^src-tauri/helpers/voices/FluidAudio/' \
  | grep -vE '^[^:]+:[0-9]+:[[:space:]]*(//|#|\*|/\*|<!--)' \
  | grep -vE "$allowed" \
  | grep -vE '^src-tauri/src/kernel/ai/models\.rs:[0-9]+:.*https://huggingface\.co/' \
  | grep -vE '^src-tauri/src/kernel/bot/session\.rs:[0-9]+:.*(format!\("https://\{bare\}"\)|Platform::of\()' \
  | grep -vE '^src/modules/entities/FooterEditor\.tsx:[0-9]+:.*`https://\$\{url\}`' \
  | grep -vE '^src-tauri/src/kernel/calendar/(fetch|ics|mod)\.rs:' \
  | grep -vE '^src-tauri/src/kernel/ai/cloud/gemini\.rs:[0-9]+:.*"https://generativelanguage\.googleapis\.com/' \
  || true)

if grep -lE 'reqwest' src-tauri/src/kernel/calendar/*.rs | grep -vqE '/fetch\.rs$'; then
  echo "❌ Only kernel/calendar/fetch.rs may download a calendar (D-104)."
  exit 1
fi

if grep -rlE 'anthropic::|generativelanguage\.googleapis' src-tauri/src | grep -vqE '^src-tauri/src/kernel/ai/cloud/'; then
  echo "❌ Only kernel/ai/cloud/ may talk to Claude or Gemini (D-107)."
  exit 1
fi

if grep -rlE 'tokio_rustls|TcpStream::connect|imap\.gmail\.com' src-tauri/src | grep -vqE '^src-tauri/src/kernel/mail/imap\.rs$'; then
  echo "❌ Only kernel/mail/imap.rs may open a connection to the mailbox (D-110)."
  exit 1
fi

if [[ -n "$violations" ]]; then
  echo "❌ Non-localhost URLs found in app code:"
  echo "$violations"
  exit 1
fi

echo "✅ localhost-only check passed"
