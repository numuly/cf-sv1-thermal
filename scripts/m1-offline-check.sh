#!/usr/bin/env bash
# M1 offline check: build the read-only module, run host selftests/static/udev checks.
# It never loads a module, never touches /proc/acpi/call, never calls ACPI/EC methods,
# never starts/stops services, and never uses sudo.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
KDIR="${KDIR:-/lib/modules/$(uname -r)/build}"
MODDIR="$ROOT/kernel/panasonic-ec"
MOD="$MODDIR/panasonic-ec.ko"

if [ ! -e "$KDIR" ]; then
  echo "missing kernel build directory: $KDIR" >&2
  exit 1
fi

echo "== module build =="
make -C "$KDIR" M="$MODDIR" modules
if [ ! -f "$MOD" ]; then
  echo "module output missing: $MOD" >&2
  exit 1
fi
echo "module build OK: $MOD"

echo "== host selftest =="
tmpdir="$(mktemp -d)"
trap 'rm -rf "$tmpdir"' EXIT
gcc -std=c11 -Wall -Wextra -Werror -I "$MODDIR" \
  "$ROOT/tests/m1/test_panasonic_ec_core.c" -o "$tmpdir/selftest"
"$tmpdir/selftest"
echo "host selftest OK"

echo "== static checks =="
python3 "$ROOT/tests/m1/check_static.py"

echo "== udev verify =="
udevadm verify "$ROOT/systemd/70-panasonic-ec.rules"
echo "udev verify OK"

echo "== modinfo =="
name="$(modinfo -F name "$MOD")"
license="$(modinfo -F license "$MOD")"
vermagic="$(modinfo -F vermagic "$MOD")"
echo "name=$name"
echo "license=$license"
echo "vermagic=$vermagic"
if [ "$license" != "GPL" ]; then
  echo "unexpected license: $license" >&2
  exit 1
fi
kernel="$(uname -r)"
case "$vermagic" in
  *"$kernel"*) echo "vermagic contains $kernel: OK" ;;
  *) echo "vermagic does not contain $kernel: $vermagic" >&2; exit 1 ;;
esac

echo "M1 OFFLINE CHECK: OK"
