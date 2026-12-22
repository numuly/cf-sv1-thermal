#!/usr/bin/env bash
# M1 historical gate now runs the unified M2 offline check, whose static checker
# preserves the M1 locked-mode read-only compatibility checks (DMI/EC50/temp/
# visibility/locked attribute set) while covering the M2 offline additions.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bash "$ROOT/scripts/m2-offline-check.sh" "$@"
echo "M1 OFFLINE CHECK: OK (delegated to M2 unified offline checks)"
