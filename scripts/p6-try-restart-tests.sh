#!/usr/bin/env bash
# Offline behavior tests for minimal package-upgrade try-restart:
# Debian postinst (upgrade $2 non-empty), RPM %post ($1 >= 2), Arch post_upgrade.
# Runs in a private mount namespace with tmpfs over system paths and fake
# systemctl/modinfo/dkms/sv tools. No real system writes, no rmmod/modprobe,
# no real service/module/config changes.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() {
  echo "P6 TRY-RESTART TESTS: FAIL: $*" >&2
  exit 1
}
[ "$(id -u)" -eq 0 ] || fail "requires root for private mount namespace isolation"
WORK="$(mktemp -d /tmp/p6-try-restart.XXXXXX)"
trap 'rm -rf "$WORK"' EXIT HUP INT TERM

bash "$ROOT/packaging/deb/build-deb.sh" --render-dir "$WORK/render" >/dev/null
awk '/^%post -p \/bin\/sh/{f=1;next} /^%preun /{f=0} f' "$ROOT/packaging/rpm/sv.spec" \
  | sed 's/%{version}/0.2.0/g' > "$WORK/rpm-post.sh"
cp "$ROOT/packaging/arch/sv.install" "$WORK/sv.install"
cp "$ROOT/packaging/dkms/dkms.conf" "$WORK/dkms.conf"
printf 'fixture-module\n' > "$WORK/fixture-module.ko.zst"
KVER="$(uname -r)"
export WORK KVER

FAKE="$WORK/bin"
mkdir -p "$FAKE"
cat > "$FAKE/systemctl" <<'EOF'
#!/bin/sh
echo "systemctl $*" >> "$CALL_LOG"
case "$1" in
  is-active) [ "${SYST_ACTIVE:-1}" = 1 ] && exit 0 || exit 3 ;;
  try-restart) [ "${SYST_TRY_FAIL:-0}" = 1 ] && exit 1 || exit 0 ;;
  daemon-reload) exit 0 ;;
  *) exit 0 ;;
esac
EOF
cat > "$FAKE/modinfo" <<'EOF'
#!/bin/sh
echo "modinfo $*" >> "$CALL_LOG"
field=""; kver=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    -F) shift; field=$1 ;;
    -k) shift; kver=$1 ;;
  esac
  shift
done
case "$field" in
  filename) printf '%s\n' "${MODINFO_FILE:-$WORK/fixture-module.ko.zst}" ;;
  srcversion) printf '%s\n' "${MODINFO_SRC:-DISKSRC}" ;;
  name) echo panasonic_ec ;;
  vermagic) printf '%s\n' "${MODINFO_VERMAGIC:-$KVER SMP mod_unload}" ;;
  *) echo "" ;;
esac
exit 0
EOF
cat > "$FAKE/dkms" <<'EOF'
#!/bin/sh
echo "dkms $*" >> "$CALL_LOG"
if [ "$1" = "status" ]; then
  pkg=""; ver=""; kver=""
  shift
  while [ "$#" -gt 0 ]; do
    case "$1" in
      -m) shift; pkg=$1 ;;
      -v) shift; ver=$1 ;;
      -k) shift; kver=$1 ;;
    esac
    shift
  done
  if [ -n "$pkg" ] && [ -n "$ver" ]; then
    if [ -d "/var/lib/dkms/$pkg/$ver" ]; then
      echo "$pkg/$ver, ${kver:-$KVER}, x86_64: installed"
    fi
  elif [ -n "$pkg" ]; then
    for d in "/var/lib/dkms/$pkg"/*; do
      [ -d "$d" ] || continue
      n=${d##*/}
      case "$n" in kernel-*) continue ;; esac
      echo "$pkg/$n, $KVER, x86_64: installed"
    done
  fi
  exit 0
fi
case "$1" in
  add)
    shift
    pkg=""; ver=""
    while [ "$#" -gt 0 ]; do
      case "$1" in -m) shift; pkg=$1 ;; -v) shift; ver=$1 ;; esac
      shift
    done
    mkdir -p "/var/lib/dkms/$pkg/$ver"
    exit 0
    ;;
  build|install|remove) exit 0 ;;
esac
exit 0
EOF
for t in systemd-sysusers systemd-tmpfiles depmod udevadm getent chown chmod; do
  cat > "$FAKE/$t" <<EOF
#!/bin/sh
echo "$t \$*" >> "\$CALL_LOG"
exit 0
EOF
done
for t in rmmod modprobe insmod; do
  cat > "$FAKE/$t" <<EOF
#!/bin/sh
echo "TRAP-$t \$*" >> "\$CALL_LOG"
exit 99
EOF
done
chmod 0755 "$FAKE"/*

cat > "$WORK/driver.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
RENDER="$1"; KVER="$2"; FAKE="$3"; WORK="$4"
export WORK KVER FAKE
mount --make-rprivate /
for d in /sys /lib/modules /usr/src /var/lib/dkms /var/lib/sv /etc/sv; do
  mount -t tmpfs -o mode=0755 tmpfs "$d"
done
fail() { echo "DRIVER FAIL: $*" >&2; exit 1; }
reset_fixtures() {
  local loaded_src="$1" loaded_dir="$2" disk_src="$3" modfile="$4" vermagic="$5"
  rm -rf /sys/module /sys/devices /lib/modules/* /usr/src/* /var/lib/dkms/* /var/lib/sv/* /etc/sv/*
  mkdir -p /sys/module/panasonic_ec
  if [ "$loaded_src" != "-" ]; then
    printf '%s\n' "$loaded_src" > /sys/module/panasonic_ec/srcversion
  fi
  if [ "$loaded_dir" = 0 ]; then
    rm -rf /sys/module/panasonic_ec
  fi
  mkdir -p "/lib/modules/$KVER/build"
  printf '# mock\n' > "/lib/modules/$KVER/build/Makefile"
  mkdir -p "/lib/modules/$KVER/updates/dkms"
  cp "$WORK/fixture-module.ko.zst" "/lib/modules/$KVER/updates/dkms/panasonic-ec.ko.zst"
  mkdir -p /usr/src/panasonic-ec-0.2.0
  cp "$WORK/dkms.conf" /usr/src/panasonic-ec-0.2.0/dkms.conf
  mkdir -p "/var/lib/dkms/panasonic-ec/0.2.0/$KVER/x86_64/module"
  cp "$WORK/fixture-module.ko.zst" "/var/lib/dkms/panasonic-ec/0.2.0/$KVER/x86_64/module/panasonic-ec.ko.zst"
  rm -f "$WORK/no-such-module.ko.zst"
}
run_cmd() { # run_cmd NAME EXPECTED_RC ENV... -- COMMAND...
  local name=$1 expected=$2; shift 2
  local -a envs=()
  while [ "${1:-}" != "--" ]; do envs+=("$1"); shift; done
  shift
  local log="$WORK/calls-$name.log"
  : > "$log"
  local rc=0 out
  if out="$(env CALL_LOG="$log" PATH="$FAKE:/usr/bin:/bin" "${envs[@]}" "$@" 2>&1)"; then
    rc=0
  else
    rc=$?
  fi
  printf '%s\n' "$out" > "$WORK/out-$name.log"
  [ "$rc" = "$expected" ] || { echo "$out"; fail "$name rc=$rc expected $expected"; }
  echo "PASS $name (rc=$rc)"
  LAST_LOG="$log"; LAST_OUT="$WORK/out-$name.log"
}
count() { local c; c="$(grep -c "$1" "$LAST_LOG" || true)"; echo "${c:-0}"; }
expect_calls() { # NAME EXPECTED_TRY
  local name=$1 expected_try=$2
  local tries; tries="$(grep -c 'systemctl try-restart sv.service' "$WORK/calls-$name.log" || true)"
  tries=${tries:-0}
  [ "$tries" = "$expected_try" ] || { cat "$WORK/calls-$name.log"; fail "$name try-restart count $tries expected $expected_try"; }
  if grep -E 'TRAP-|insmod|modprobe|rmmod' "$WORK/calls-$name.log" >/dev/null; then
    cat "$WORK/calls-$name.log"; fail "$name executed module load/unload trap"
  fi
  local bad="${WORK}/bad-${name}"
  grep '^systemctl ' "$WORK/calls-$name.log" | grep -Ev '^systemctl (is-active --quiet sv\.service|try-restart sv\.service|daemon-reload)$' > "$bad" || true
  [ ! -s "$bad" ] || { cat "$bad"; fail "$name unexpected systemctl call"; }
  if grep -Fq 'sv-upgrade-restart' "$WORK/out-$name.log" "$WORK/calls-$name.log" >/dev/null; then
    fail "$name references complex helper"
  fi
}

# Debian postinst scenarios
reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd deb-fresh 0 SYST_ACTIVE=1 LOADED_SRC=DISKSRC -- sh "$RENDER/postinst" configure
expect_calls deb-fresh 0

reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd deb-active-match 0 SYST_ACTIVE=1 -- sh "$RENDER/postinst" configure 0.2.0-4
expect_calls deb-active-match 1
grep -Fq 'upgrade try-restart of active sv.service completed' "$WORK/out-deb-active-match.log" || fail "missing success notice"

reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd deb-inactive 0 SYST_ACTIVE=0 -- sh "$RENDER/postinst" configure 0.2.0-4
expect_calls deb-inactive 0
grep -Fq 'not active; skipping upgrade try-restart' "$WORK/out-deb-inactive.log" || fail "missing inactive notice"

reset_fixtures OLDSRC 1 NEWSRC - "$KVER SMP mod_unload"
run_cmd deb-src-mismatch 0 SYST_ACTIVE=1 MODINFO_SRC=NEWSRC -- sh "$RENDER/postinst" configure 0.2.0-4
expect_calls deb-src-mismatch 0
grep -Fq 'does not match on-disk module' "$WORK/out-deb-src-mismatch.log" || fail "missing mismatch notice"
grep -Fq 'reboot required' "$WORK/out-deb-src-mismatch.log" || fail "missing reboot prompt"

reset_fixtures - 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd deb-src-unknown 0 SYST_ACTIVE=1 -- sh "$RENDER/postinst" configure 0.2.0-4
expect_calls deb-src-unknown 0
grep -Fq 'reboot required' "$WORK/out-deb-src-unknown.log" || fail "unknown src must prompt reboot"

reset_fixtures DISKSRC 0 DISKSRC - "$KVER SMP mod_unload"
run_cmd deb-module-dir-missing 0 SYST_ACTIVE=1 -- sh "$RENDER/postinst" configure 0.2.0-4
expect_calls deb-module-dir-missing 0
grep -Fq 'module not loaded while sv.service is active' "$WORK/out-deb-module-dir-missing.log" || fail "missing module-not-loaded notice"

reset_fixtures DISKSRC 1 DISKSRC - "other-kernel"
run_cmd deb-vermagic-mismatch 1 SYST_ACTIVE=1 MODINFO_VERMAGIC=other-kernel -- sh "$RENDER/postinst" configure 0.2.0-4
expect_calls deb-vermagic-mismatch 0
grep -Fq 'vermagic mismatch' "$WORK/out-deb-vermagic-mismatch.log" || fail "missing vermagic notice"
grep -Fq 'repair hints' "$WORK/out-deb-vermagic-mismatch.log" || fail "missing repair hints"

reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd deb-module-file-missing 1 SYST_ACTIVE=1 MODINFO_FILE="$WORK/no-such-module.ko.zst" -- sh "$RENDER/postinst" configure 0.2.0-4
expect_calls deb-module-file-missing 0
grep -Fq 'installed module file missing' "$WORK/out-deb-module-file-missing.log" || fail "missing module file notice"

reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd deb-try-fail 0 SYST_ACTIVE=1 SYST_TRY_FAIL=1 -- sh "$RENDER/postinst" configure 0.2.0-4
expect_calls deb-try-fail 1
grep -Fq 'try-restart of sv.service failed' "$WORK/out-deb-try-fail.log" || fail "missing try-restart failure warning"
grep -Fq 'no restart loop' "$WORK/out-deb-try-fail.log" || fail "missing no-loop notice"

reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd deb-repeat-1 0 SYST_ACTIVE=1 -- sh "$RENDER/postinst" configure 0.2.0-4
expect_calls deb-repeat-1 1
reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd deb-repeat-2 0 SYST_ACTIVE=1 -- sh "$RENDER/postinst" configure 0.2.0-4
expect_calls deb-repeat-2 1

# RPM %post scenarios
reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd rpm-fresh 0 SYST_ACTIVE=1 -- sh "$WORK/rpm-post.sh" 1
expect_calls rpm-fresh 0

reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd rpm-upgrade-active 0 SYST_ACTIVE=1 -- sh "$WORK/rpm-post.sh" 2
expect_calls rpm-upgrade-active 1
grep -Fq 'upgrade try-restart of active sv.service completed' "$WORK/out-rpm-upgrade-active.log" || fail "rpm missing success notice"

reset_fixtures OLDSRC 1 NEWSRC - "$KVER SMP mod_unload"
run_cmd rpm-upgrade-mismatch 0 SYST_ACTIVE=1 MODINFO_SRC=NEWSRC -- sh "$WORK/rpm-post.sh" 2
expect_calls rpm-upgrade-mismatch 0
grep -Fq 'reboot required' "$WORK/out-rpm-upgrade-mismatch.log" || fail "rpm mismatch must prompt reboot"

reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd rpm-upgrade-inactive 0 SYST_ACTIVE=0 -- sh "$WORK/rpm-post.sh" 2
expect_calls rpm-upgrade-inactive 0

# Arch post_install/post_upgrade scenarios
reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd arch-install 0 SYST_ACTIVE=1 -- bash -c '. "$WORK/sv.install"; post_install'
expect_calls arch-install 0

reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd arch-upgrade-active 0 SYST_ACTIVE=1 -- bash -c '. "$WORK/sv.install"; post_upgrade'
expect_calls arch-upgrade-active 1
grep -Fq 'upgrade try-restart of active sv.service completed' "$WORK/out-arch-upgrade-active.log" || fail "arch missing success notice"

reset_fixtures OLDSRC 1 NEWSRC - "$KVER SMP mod_unload"
run_cmd arch-upgrade-mismatch 0 SYST_ACTIVE=1 MODINFO_SRC=NEWSRC -- bash -c '. "$WORK/sv.install"; post_upgrade'
expect_calls arch-upgrade-mismatch 0
grep -Fq 'reboot required' "$WORK/out-arch-upgrade-mismatch.log" || fail "arch mismatch must prompt reboot"

reset_fixtures DISKSRC 1 DISKSRC - "$KVER SMP mod_unload"
run_cmd arch-upgrade-inactive 0 SYST_ACTIVE=0 -- bash -c '. "$WORK/sv.install"; post_upgrade'
expect_calls arch-upgrade-inactive 0

echo "DRIVER: all try-restart scenarios passed"
EOF
chmod 0755 "$WORK/driver.sh"
FAKE="$FAKE" WORK="$WORK" unshare -m bash "$WORK/driver.sh" "$WORK/render" "$KVER" "$FAKE" "$WORK"
# Static assertion: rendered postinst contains no direct sysfs/EC writes or module commands execution.
bad_static="$(grep -En '(>>?[[:space:]]*/(sys|proc|dev)/|(^|[^[:alnum:]_])(rmmod|insmod)[[:space:]]|systemctl[[:space:]]+(start|stop|restart|reload)([[:space:]]|$))' "$WORK/render/postinst" | grep -v '/dev/null' || true)"
if [ -n "$bad_static" ]; then
  printf '%s\n' "$bad_static"
  fail "rendered postinst contains forbidden write/module/service action"
fi
bad_mod="$(grep -En '(^|[;&|[:space:]])modprobe[[:space:]]' "$WORK/render/postinst" | grep -v 'echo ' || true)"
if [ -n "$bad_mod" ]; then
  printf '%s\n' "$bad_mod"
  fail "rendered postinst executes modprobe"
fi
echo "P6 TRY-RESTART TESTS: OK"
