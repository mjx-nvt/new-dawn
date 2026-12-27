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
  || true)

if [[ -n "$violations" ]]; then
  echo "❌ Non-localhost URLs found in app code:"
  echo "$violations"
  exit 1
fi

echo "✅ localhost-only check passed"
