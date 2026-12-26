#!/usr/bin/env bash
# Public-mirror hygiene: nothing internal may be published.
#
# This repository may be mirrored publicly, so anything committed here could become
# world-readable. This check fails when a private identifier leaks: internal Gitea
# remotes, the task book, the memo, or private network addresses. It is about
# identifiers, not style.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SELF="check-public-hygiene.sh"

# Private identifiers: internal Git remotes, the task book, the memo, private networks.
PATTERNS=(
  'mint/'
  'sv-tasks'
  '100\.(87|64)\.'
  '192\.168\.'
  '/root/sv1/tasks'
  'memo\.md'
)

scan() { # scan <dir> -> prints hits, returns 1 when any pattern matched
  local dir="$1" rc=0 out p
  for p in "${PATTERNS[@]}"; do
    out="$(grep -r -I -n -E --exclude-dir=.git --exclude-dir=target --exclude-dir=evidence --exclude-dir='CF-SV1 Thermal old' --exclude="$SELF" \
      "$p" "$dir" 2>/dev/null || true)"
    if [ -n "$out" ]; then printf '%s\n' "$out"; rc=1; fi
  done
  return "$rc"
}

if [ "${1:-}" = "--self-test" ]; then
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  mkdir -p "$tmp/clean" "$tmp/dirty"
  printf 'nothing private\n' >"$tmp/clean/a.md"
  printf 'git clone git@gitea:mint/sv-next.git\n' >"$tmp/dirty/a.md"
  scan "$tmp/clean" >/dev/null || {
    echo "FAIL: clean fixture flagged" >&2
    exit 1
  }
  if scan "$tmp/dirty" >/dev/null; then
    echo "FAIL: dirty fixture passed" >&2
    exit 1
  fi
  echo "PUBLIC HYGIENE SELF-TEST OK"
  exit 0
fi

if ! scan "$ROOT"; then
  echo "PUBLIC HYGIENE FAILED: a private identifier would be published (see above)" >&2
  exit 1
fi

# Functional/runtime path literals: not private data, but listed so the exception is visible.
out="$(grep -r -I -n -E --exclude-dir=.git --exclude-dir=target --exclude-dir=evidence --exclude-dir='CF-SV1 Thermal old' --exclude="$SELF" \
  '/root/' "$ROOT" 2>/dev/null || true)"
if [ -n "$out" ]; then
  echo "note: /root/ path literals (functional; review before public mirror):"
  printf '%s\n' "$out" | sed 's/^/  /'
fi
echo "PUBLIC HYGIENE OK"
