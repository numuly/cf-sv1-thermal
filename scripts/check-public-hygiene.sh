#!/usr/bin/env bash
# Public-mirror hygiene (r248): nothing internal may be published.
#
# This repository is mirrored to a PUBLIC GitHub repository, so anything committed here is
# world-readable. This check fails the gate when a private identifier leaks: the internal
# task/workbook repos, the memo, or the private network addresses used to reach the Gitea
# mirror. It is deliberately about identifiers, not style: runtime defaults such as the
# evidence-directory literal are functional (packaging rewrites them) and are only listed.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SELF="check-public-hygiene.sh"

# Private identifiers: internal Git remotes, the task book, the memo, private networks.
PATTERNS=(
  'mint/sv'
  'mint/panasonic'
  'sv-tasks'
  '100\.(87|64)\.'
  '192\.168\.'
  '/root/sv1/tasks'
  'memo\.md'
)

scan() { # scan <dir> -> prints hits, returns 1 when any pattern matched
  local dir="$1" rc=0 out p
  for p in "${PATTERNS[@]}"; do
    out="$(grep -r -I -n -E --exclude-dir=.git --exclude-dir=target --exclude="$SELF" \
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
  printf 'git clone git@gitea:mint/sv-legacy.git\n' >"$tmp/dirty/a.md"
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

# Functional runtime defaults, not private data: the evidence-directory literal is rewritten
# by debian/rules, sv.spec and PKGBUILD at package time. Listed so the exception is visible.
out="$(grep -r -I -n -E --exclude-dir=.git --exclude-dir=target --exclude="$SELF" \
  '/root/' "$ROOT" 2>/dev/null || true)"
if [ -n "$out" ]; then
  echo "note: runtime path literals (functional; rewritten by packaging):"
  printf '%s\n' "$out" | sed 's/^/  /'
fi
echo "PUBLIC HYGIENE OK"
