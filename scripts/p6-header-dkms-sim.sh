#!/usr/bin/env bash
# Offline verification for kernel auto-adaptation:
# 1) real out-of-tree compile against local kernel headers in a temporary dir
#    (never writes /lib/modules, /var/lib/dkms, /usr/src or repo kernel output);
# 2) temporary/fake DKMS hook -> autoinstall call-path simulation using tmpfs
#    in a private mount namespace (no real dkms mutations/install/boot).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() {
  echo "P6 HEADER/DKMS SIM: FAIL: $*" >&2
  exit 1
}
KVER="$(uname -r)"
KDIR="/lib/modules/$KVER/build"
[ -d "$KDIR" ] || fail "kernel headers build dir missing: $KDIR"
[ -f "$KDIR/Makefile" ] || fail "kernel build Makefile missing: $KDIR/Makefile"
TMP="$(mktemp -d /tmp/p6-header-build.XXXXXX)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM

REPO_C_BEFORE="$(sha256sum "$ROOT/kernel/panasonic-ec/panasonic-ec.c" | awk '{print $1}')"
REPO_H_BEFORE="$(sha256sum "$ROOT/kernel/panasonic-ec/panasonic-ec-core.h" | awk '{print $1}')"
REPO_KO_BEFORE="$(sha256sum "$ROOT/kernel/panasonic-ec/panasonic-ec.ko" | awk '{print $1}')"
echo "repo kernel hashes before: c=$REPO_C_BEFORE h=$REPO_H_BEFORE ko=$REPO_KO_BEFORE"

echo "== 1. real temp module compile against local headers =="
mkdir -p "$TMP/mod"
for f in Makefile panasonic-ec.c panasonic-ec-core.h; do
  cp "$ROOT/kernel/panasonic-ec/$f" "$TMP/mod/$f"
done
if ! make -C "$KDIR" M="$TMP/mod" modules > "$TMP/make.log" 2>&1; then
  tail -80 "$TMP/make.log"
  fail "temporary module compile failed"
fi
tail -5 "$TMP/make.log"
MOD="$TMP/mod/panasonic-ec.ko"
[ -f "$MOD" ] || fail "compiled module missing: $MOD"
name="$(modinfo -F name "$MOD")"
license="$(modinfo -F license "$MOD")"
vermagic="$(modinfo -F vermagic "$MOD")"
srcversion="$(modinfo -F srcversion "$MOD")"
sha="$(sha256sum "$MOD" | awk '{print $1}')"
echo "compiled module: path=$MOD sha256=$sha"
echo "modinfo: name=$name license=$license srcversion=$srcversion vermagic=$vermagic"
[ "$name" = "panasonic_ec" ] || fail "module name mismatch: $name"
[ "$license" = "GPL" ] || fail "module license mismatch: $license"
case "$vermagic" in
  *"$KVER"*) ;;
  *) fail "vermagic does not contain $KVER: $vermagic" ;;
esac
[ -n "$srcversion" ] || fail "srcversion empty"

REPO_C_AFTER="$(sha256sum "$ROOT/kernel/panasonic-ec/panasonic-ec.c" | awk '{print $1}')"
REPO_H_AFTER="$(sha256sum "$ROOT/kernel/panasonic-ec/panasonic-ec-core.h" | awk '{print $1}')"
REPO_KO_AFTER="$(sha256sum "$ROOT/kernel/panasonic-ec/panasonic-ec.ko" | awk '{print $1}')"
[ "$REPO_C_BEFORE" = "$REPO_C_AFTER" ] || fail "repo kernel C changed"
[ "$REPO_H_BEFORE" = "$REPO_H_AFTER" ] || fail "repo kernel header changed"
[ "$REPO_KO_BEFORE" = "$REPO_KO_AFTER" ] || fail "repo kernel .ko changed"
echo "repo kernel hashes unchanged (temp compile did not pollute repo/output)"

echo "== 2. DKMS metadata / distro hook presence (read-only) =="
grep -Fq 'PACKAGE_NAME="panasonic-ec"' "$ROOT/packaging/dkms/dkms.conf" || fail "dkms.conf PACKAGE_NAME"
grep -Fq 'PACKAGE_VERSION="0.2.0"' "$ROOT/packaging/dkms/dkms.conf" || fail "dkms.conf PACKAGE_VERSION"
grep -Fq 'AUTOINSTALL="yes"' "$ROOT/packaging/dkms/dkms.conf" || fail "dkms.conf AUTOINSTALL"
grep -Fq 'MAKE[0]="make -C /lib/modules/${kernelver}/build' "$ROOT/packaging/dkms/dkms.conf" || fail "dkms.conf MAKE"
grep -Fq 'CLEAN="make -C /lib/modules/${kernelver}/build' "$ROOT/packaging/dkms/dkms.conf" || fail "dkms.conf CLEAN"
[ -x /etc/kernel/postinst.d/dkms ] || fail "distro hook /etc/kernel/postinst.d/dkms missing"
[ -x /usr/lib/dkms/dkms_autoinstaller ] || fail "dkms_autoinstaller missing"
hook_sha="$(sha256sum /etc/kernel/postinst.d/dkms | awk '{print $1}')"
auto_sha="$(sha256sum /usr/lib/dkms/dkms_autoinstaller | awk '{print $1}')"
echo "distro hook=/etc/kernel/postinst.d/dkms sha256=$hook_sha"
echo "dkms_autoinstaller=/usr/lib/dkms/dkms_autoinstaller sha256=$auto_sha"
echo "dkms version: $(dkms --version 2>/dev/null || echo unknown)"

echo "== 3. fake hook -> dkms autoinstall path simulation (private mount ns) =="
[ "$(id -u)" -eq 0 ] || fail "requires root for private mount namespace simulation"
FAKE="$TMP/fakebin"
mkdir -p "$FAKE"
cat > "$FAKE/dkms" <<'FAKE_DKMS'
#!/bin/sh
echo "dkms $*" >> "$CALL_LOG"
conf="/usr/src/panasonic-ec-0.2.0/dkms.conf"
[ -f "$conf" ] || { echo "fake dkms: missing $conf" >&2; exit 1; }
grep -Fq 'AUTOINSTALL="yes"' "$conf" || { echo "fake dkms: AUTOINSTALL missing" >&2; exit 1; }
grep -Fq 'MAKE[0]="make -C /lib/modules/${kernelver}/build' "$conf" || { echo "fake dkms: MAKE path mismatch" >&2; exit 1; }
grep -Fq 'CLEAN="make -C /lib/modules/${kernelver}/build' "$conf" || { echo "fake dkms: CLEAN path mismatch" >&2; exit 1; }
exit 0
FAKE_DKMS
chmod 0755 "$FAKE/dkms"
cat > "$TMP/sim.sh" <<'SIM'
#!/usr/bin/env bash
set -euo pipefail
ROOT="$1"; KVER="$2"; TMP="$3"; FAKE="$4"
export KVER TMP FAKE
mount --make-rprivate /
for d in /lib/modules /usr/src; do mount -t tmpfs -o mode=0755 tmpfs "$d"; done
mkdir -p "/lib/modules/$KVER/build/include" "/usr/src/panasonic-ec-0.2.0"
cp "$ROOT/kernel/panasonic-ec/Makefile" "$ROOT/kernel/panasonic-ec/panasonic-ec.c" "$ROOT/kernel/panasonic-ec/panasonic-ec-core.h" /usr/src/panasonic-ec-0.2.0/
cp "$ROOT/packaging/dkms/dkms.conf" /usr/src/panasonic-ec-0.2.0/dkms.conf
log="$TMP/hook-autoinstall.log"
: > "$log"
if out="$(env CALL_LOG="$log" PATH="$FAKE:/usr/bin:/bin" /etc/kernel/postinst.d/dkms "$KVER" 2>&1)"; then :; else
  echo "$out"; echo "hook invocation failed" >&2; exit 1
fi
grep -Fq "dkms autoinstall --kernelver $KVER" "$log" || { cat "$log"; echo "autoinstall call path missing" >&2; exit 1; }
echo "hook->autoinstall: invoked dkms autoinstall --kernelver $KVER with AUTOINSTALL=yes metadata"
# Missing headers branch: hook skips without calling dkms.
rm -rf "/lib/modules/$KVER/build/include"
: > "$log"
if out="$(env CALL_LOG="$log" PATH="$FAKE:/usr/bin:/bin" /etc/kernel/postinst.d/dkms "$KVER" 2>&1)"; then :; else
  echo "$out"; echo "hook skip invocation failed" >&2; exit 1
fi
if [ -s "$log" ]; then cat "$log"; echo "autoinstall should be skipped without headers" >&2; exit 1; fi
printf '%s\n' "$out" | grep -Fq 'headers for this kernel do not seem to be installed' || { echo "$out"; echo "missing skip notice" >&2; exit 1; }
echo "hook missing-headers branch: skipped autoinstall with explicit notice"
SIM
chmod 0755 "$TMP/sim.sh"
unshare -m bash "$TMP/sim.sh" "$ROOT" "$KVER" "$TMP" "$FAKE"
echo "note: simulated call path only; real dkms autoinstall build/install for a newly installed kernel and reboot/modules-load are NOT executed in Phase 1."
echo "P6 HEADER/DKMS SIM: OK"
