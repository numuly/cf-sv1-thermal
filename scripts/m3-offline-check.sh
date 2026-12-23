#!/usr/bin/env bash
# M3 offline check: build the module, run M1/M2/M3 host selftests, static checks,
# udev verify, and modinfo. Pure offline: no module load/remove, no sysfs writes,
# no hardware access, no privilege escalation.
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
echo "== host selftests =="
tmpdir="$(mktemp -d)"
trap 'rm -rf "$tmpdir"' EXIT
gcc -std=c11 -Wall -Wextra -Werror -I "$MODDIR" \
  "$ROOT/tests/m1/test_panasonic_ec_core.c" -o "$tmpdir/m1-selftest"
"$tmpdir/m1-selftest"
gcc -std=c11 -Wall -Wextra -Werror -I "$MODDIR" \
  "$ROOT/tests/m2/test_panasonic_ec_m2.c" -o "$tmpdir/m2-selftest"
"$tmpdir/m2-selftest"
gcc -std=c11 -Wall -Wextra -Werror -I "$MODDIR" \
  "$ROOT/tests/m3/test_panasonic_ec_m3.c" -o "$tmpdir/m3-selftest"
"$tmpdir/m3-selftest"
gcc -std=c11 -Wall -Wextra -Werror -I "$MODDIR" \
  "$ROOT/tests/p1/test_panasonic_ec_p1.c" -o "$tmpdir/p1-selftest"
"$tmpdir/p1-selftest"
echo "host selftests OK (M1/M2/M3/P1)"
echo "== static checks =="
python3 "$ROOT/tests/m3/check_static.py"
python3 "$ROOT/tests/p1/check_static.py"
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
if [ "$name" != "panasonic_ec" ]; then
  echo "unexpected module name: $name" >&2
  exit 1
fi
if [ "$license" != "GPL" ]; then
  echo "unexpected license: $license" >&2
  exit 1
fi
kernel="$(uname -r)"
case "$vermagic" in
  *"$kernel"*) echo "vermagic contains $kernel: OK" ;;
  *) echo "vermagic does not contain $kernel: $vermagic" >&2; exit 1 ;;
esac
echo "M3 OFFLINE CHECK: OK"
