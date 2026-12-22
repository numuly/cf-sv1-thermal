#!/usr/bin/env bash
# M2 historical gate now delegates to the unified M3 offline check.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bash "$ROOT/scripts/m3-offline-check.sh" "$@"
echo "M2 OFFLINE CHECK: OK (delegated to M3 unified offline checks)"
