#!/usr/bin/env bash
# Offline tests for generic panasonic-ec DKMS cleanup and upgrade/uninstall
# protection across Debian (preinst/prerm/postrm), RPM (%preun/%postun
# upgrade+uninstall) and Arch (pre_install/pre_upgrade/pre_remove/post_remove).
# Runs in a private mount namespace with tmpfs over /usr/src, /var/lib/dkms,
# /run, /etc/sv and /var/lib/sv and a fake dkms/systemctl/getent/account tools
# whose status/remove model on-disk DKMS trees. No real system writes.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() {
  echo "P6 VERSION/CLEANUP TESTS: FAIL: $*" >&2
  exit 1
}
[ "$(id -u)" -eq 0 ] || fail "requires root for private mount namespace isolation"
WORK="$(mktemp -d /tmp/p6-cleanup.XXXXXX)"
trap 'rm -rf "$WORK"' EXIT HUP INT TERM
bash "$ROOT/packaging/deb/build-deb.sh" --render-dir "$WORK/render" >/dev/null
for sec in pre preun postun; do
  awk -v s="%$sec -p /bin/sh" -v n="%post -p /bin/sh" '
    index($0, s) == 1 { f = 1; next }
    f && /^%[a-z]+ / && index($0, s) != 1 { f = 0 }
    f { print }
  ' "$ROOT/packaging/rpm/sv.spec" | sed 's/%{version}/2.2.1/g' > "$WORK/rpm-$sec.sh"
  [ -s "$WORK/rpm-$sec.sh" ] || fail "cannot extract RPM %$sec scriptlet"
done
cp "$ROOT/packaging/arch/sv.install" "$WORK/sv.install"
KVER="$(uname -r)"
export WORK KVER

FAKE="$WORK/bin"
FAKE_STATE="$WORK/state"
mkdir -p "$FAKE" "$FAKE_STATE"
export FAKE_STATE
cat > "$FAKE/dkms" <<'EOF'
#!/bin/sh
echo "dkms $*" >> "$CALL_LOG"
case "$1" in
  status)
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
    [ -n "$pkg" ] || exit 0
    if [ -n "$ver" ]; then
      if [ -d "/var/lib/dkms/$pkg/$ver" ]; then
        echo "$pkg/$ver, ${kver:-$KVER}, x86_64: installed"
      fi
    else
      for d in "/var/lib/dkms/$pkg"/*; do
        [ -d "$d" ] || continue
        n=${d##*/}
        case "$n" in kernel-*) continue ;; esac
        echo "$pkg/$n, $KVER, x86_64: installed"
      done
    fi
    exit 0
    ;;
  remove)
    pkg=""; ver=""
    shift
    while [ "$#" -gt 0 ]; do
      case "$1" in -m) shift; pkg=$1 ;; -v) shift; ver=$1 ;; esac
      shift
    done
    [ -n "$pkg" ] && [ -n "$ver" ] && rm -rf "/var/lib/dkms/$pkg/$ver"
    exit 0
    ;;
  *) exit 0 ;;
esac
EOF
cat > "$FAKE/getent" <<'EOF'
#!/bin/sh
echo "getent $*" >> "$CALL_LOG"
st="$FAKE_STATE"
case "$1" in
  passwd)
    if [ -f "$st/passwd" ]; then cat "$st/passwd"; fi
    exit 0 ;;
  group)
    if [ -n "${2:-}" ]; then
      if [ -f "$st/group" ] && grep -Fq "$2:" "$st/group"; then grep -F "^$2:" "$st/group"; exit 0; fi
      exit 2
    fi
    if [ -f "$st/group" ]; then cat "$st/group"; fi
    exit 0 ;;
  *) exit 2 ;;
esac
EOF
cat > "$FAKE/userdel" <<'EOF'
#!/bin/sh
echo "userdel $*" >> "$CALL_LOG"
grep -Fv "$1:" "$FAKE_STATE/passwd" > "$FAKE_STATE/passwd.tmp" || true
mv "$FAKE_STATE/passwd.tmp" "$FAKE_STATE/passwd"
exit 0
EOF
cat > "$FAKE/groupdel" <<'EOF'
#!/bin/sh
echo "groupdel $*" >> "$CALL_LOG"
grep -Fv "$1:" "$FAKE_STATE/group" > "$FAKE_STATE/group.tmp" || true
mv "$FAKE_STATE/group.tmp" "$FAKE_STATE/group"
exit 0
EOF
cat > "$FAKE/systemctl" <<'EOF'
#!/bin/sh
echo "systemctl $*" >> "$CALL_LOG"
st="$FAKE_STATE"
[ "$1" = "daemon-reload" ] && exit 0
if [ "$1" = "is-active" ] && [ "$2" = "--quiet" ] && [ "$3" = "sv.service" ]; then
  if [ -f "$st/active" ] || [ "${FAKE_ACTIVE:-0}" = 1 ]; then exit 0; else exit 3; fi
fi
if [ "$1" = "stop" ] && [ "$2" = "sv.service" ]; then
  [ "${STOP_FAIL:-0}" = 1 ] && exit 1
  rm -f "$st/active"
  exit 0
fi
if [ "$1" = "disable" ] && [ "$2" = "sv.service" ]; then
  [ "${DISABLE_FAIL:-0}" = 1 ] && exit 1
  exit 0
fi
exit 99
EOF
cat > "$FAKE/udevadm" <<'EOF'
#!/bin/sh
echo "udevadm $*" >> "$CALL_LOG"
[ "$1" = "control" ] && [ "$2" = "--reload-rules" ] && exit 0
exit 99
EOF
cat > "$FAKE/depmod" <<'EOF'
#!/bin/sh
echo "depmod $*" >> "$CALL_LOG"
exit 0
EOF
for t in rmmod modprobe insmod; do
  cat > "$FAKE/$t" <<EOF
#!/bin/sh
echo "TRAP-$t \$*" >> "\$CALL_LOG"
exit 99
EOF
done
chmod 0755 "$FAKE"/*
mkdir -p "$WORK/bin-nodkms"
for f in "$FAKE"/*; do
  [ "$(basename "$f")" = "dkms" ] && continue
  cp "$f" "$WORK/bin-nodkms/"
done

cat > "$WORK/driver.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
RENDER="$1"; KVER="$2"; FAKE="$3"; WORK="$4"; FAKE_STATE="$5"
export WORK KVER FAKE FAKE_STATE
mount --make-rprivate /
for d in /usr/src /var/lib /run /etc; do
  mount -t tmpfs -o mode=0755 tmpfs "$d"
done
mkdir -p /var/lib/dkms
mount -t tmpfs -o mode=0755 tmpfs /var/lib/dkms
fail() { echo "DRIVER FAIL: $*" >&2; exit 1; }
reset_tree() {
  rm -f "$FAKE_STATE/active"
  rm -rf /usr/src/* /usr/src/.[!.]* /var/lib/dkms/* /var/lib/dkms/.[!.]* 2>/dev/null || true
  rm -rf /run/sv /run/sv-sentinel /etc/sv /var/lib/sv 2>/dev/null || true
  mkdir -p /etc/sv /var/lib/sv
  printf 'sv\n' > /etc/sv/mode
  printf 'system\n' > /var/lib/sv/mode
  mkdir -p /usr/src/panasonic-ec-2.2.1
  printf 'PACKAGE_NAME="panasonic-ec"\nPACKAGE_VERSION="2.2.1"\n' > /usr/src/panasonic-ec-2.2.1/dkms.conf
  mkdir -p /usr/src/panasonic-ec-0.1.0 /usr/src/panasonic-ec-0.0.9 /usr/src/other-0.1.0 /usr/src/panasonic-ec-extra
  mkdir -p /usr/src/panasonic-ec-2.1.4
  printf 'other\n' > /usr/src/other-0.1.0/other.c
  printf 'extra\n' > /usr/src/panasonic-ec-extra/keep
  mkdir -p "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module"
  printf 'current\n' > "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module/panasonic-ec.ko.zst"
  mkdir -p "/var/lib/dkms/panasonic-ec/0.1.0/$KVER/x86_64/module"
  mkdir -p "/var/lib/dkms/panasonic-ec/0.0.9/$KVER/x86_64/module"
  mkdir -p "/var/lib/dkms/panasonic-ec/2.1.4/$KVER/x86_64/module"
  mkdir -p /var/lib/dkms/panasonic-ec/not-a-version
  printf 'keep\n' > /var/lib/dkms/panasonic-ec/not-a-version/keep
  ln -s "2.2.1/$KVER/x86_64" "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
  mkdir -p /var/lib/dkms/other/0.1.0
  printf 'keep\n' > /var/lib/dkms/other/0.1.0/keep
  mkdir -p /run/sv /run/sv-sentinel
  printf 'state\n' > /run/sv/runtime
  printf 'marker\n' > /run/sv-sentinel/manual-fan
  printf '[pl]\nmode = "auto"\n' > /etc/sv/config.toml
  printf 'auto\n' > /var/lib/sv/tier
  printf 'sv:x:974:974::/run/sv:/usr/sbin/nologin\n' > "$FAKE_STATE/passwd"
  printf 'sv:x:974:\nsv-ctl:x:973:\n' > "$FAKE_STATE/group"
}
run_script() { # run_script NAME EXPECTED_RC PATH_PREFIX SCRIPT...
  local name=$1 expected=$2 pfx=$3; shift 3
  local log="$WORK/calls-$name.log"
  : > "$log"
  local rc=0 out
  if out="$(env CALL_LOG="$log" PATH="$pfx:/usr/bin:/bin" "$@" 2>&1)"; then rc=0; else rc=$?; fi
  printf '%s\n' "$out" > "$WORK/out-$name.log"
  if [ "$rc" != "$expected" ]; then echo "$out"; fail "$name rc=$rc expected $expected"; fi
  if grep -E 'TRAP-|(^| |=)(rmmod|modprobe|insmod)( |$)' "$log" >/dev/null; then
    cat "$log"; fail "$name performed forbidden module action"
  fi
  local bad
  bad="$(grep -E '^(systemctl|udevadm|depmod) ' "$log" | grep -Ev '^systemctl daemon-reload$|^systemctl stop sv\.service$|^systemctl disable sv\.service$|^systemctl is-active --quiet sv\.service$|^udevadm control --reload-rules$|^depmod -a ' || true)"
  if [ -n "$bad" ]; then printf '%s\n' "$bad"; fail "$name performed unexpected external action"; fi
  echo "PASS $name (rc=$rc)"
}
assert_exists() { [ -e "$1" ] || [ -L "$1" ] || fail "expected to exist: $1"; }
assert_absent() { [ ! -e "$1" ] && [ ! -L "$1" ] || fail "expected absent: $1"; }
assert_no_stop() { # NAME LOG
  if grep -q '^systemctl stop sv\.service$' "$2"; then cat "$2"; fail "$1 must not stop sv.service"; fi
}
assert_no_disable() { # NAME LOG
  if grep -q '^systemctl disable sv\.service$' "$2"; then cat "$2"; fail "$1 must not disable sv.service"; fi
}
assert_uninstall_intact() { # NAME: nothing was cleaned or removed
  local name=$1
  assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
  assert_exists /usr/src/panasonic-ec-0.1.0
  assert_exists /usr/src/panasonic-ec-0.0.9
  assert_exists "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module/panasonic-ec.ko.zst"
  assert_exists "/var/lib/dkms/panasonic-ec/0.1.0/$KVER/x86_64/module"
  assert_exists "/var/lib/dkms/panasonic-ec/0.0.9/$KVER/x86_64/module"
  assert_exists "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
  assert_exists /var/lib/dkms/panasonic-ec/not-a-version/keep
  assert_exists /run/sv/runtime
  assert_exists /run/sv-sentinel/manual-fan
  assert_exists /etc/sv/config.toml
  assert_exists /etc/sv/mode
  assert_exists /var/lib/sv/tier
  assert_exists /var/lib/sv/mode
  assert_exists /usr/src/other-0.1.0/other.c
  assert_exists /var/lib/dkms/other/0.1.0/keep
  assert_exists /usr/src/panasonic-ec-extra/keep
  grep -Fq 'sv:x:974:' "$FAKE_STATE/passwd" || fail "$name removed sv account"
  grep -Fq 'sv:x:974:' "$FAKE_STATE/group" || fail "$name removed sv group"
  grep -Fq 'sv-ctl:x:973:' "$FAKE_STATE/group" || fail "$name removed sv-ctl group"
}
assert_no_cleanup_calls() { # NAME LOG
  local name=$1 log=$2
  if grep -q '^dkms remove ' "$log"; then cat "$log"; fail "$name ran dkms remove"; fi
  if grep -qE '^(userdel|groupdel) ' "$log"; then cat "$log"; fail "$name removed accounts"; fi
}
assert_fail_closed_output() { # NAME OUT expected-fragment
  local name=$1 out=$2 frag=$3
  grep -Fq "$frag" "$out" || { cat "$out"; fail "$name missing explicit fail-closed error: $frag"; }
  grep -Fq 'uninstall aborted before DKMS/runtime cleanup; repair and retry' "$out" || {
    cat "$out"; fail "$name missing abort/retry error";
  }
}

# ---- Debian preinst upgrade (clean old versions, keep current, other pkgs) ----
reset_tree
run_script preinst-normal 0 "$FAKE" sh "$RENDER/preinst" upgrade
assert_no_stop preinst-normal "$WORK/calls-preinst-normal.log"
assert_no_disable preinst-normal "$WORK/calls-preinst-normal.log"
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_exists "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /usr/src/panasonic-ec-0.0.9
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.0.9
assert_absent /usr/src/panasonic-ec-2.1.4
assert_absent /var/lib/dkms/panasonic-ec/2.1.4
assert_exists /usr/src/other-0.1.0/other.c
assert_exists /var/lib/dkms/other/0.1.0/keep
assert_exists /usr/src/panasonic-ec-extra/keep
assert_exists /var/lib/dkms/panasonic-ec/not-a-version/keep
grep -q 'dkms remove -m panasonic-ec -v 0.1.0 --all' "$WORK/calls-preinst-normal.log" || fail "expected dkms remove 0.1.0"
grep -q 'dkms remove -m panasonic-ec -v 0.0.9 --all' "$WORK/calls-preinst-normal.log" || fail "expected dkms remove 0.0.9"
grep -q 'dkms remove -m panasonic-ec -v 2.1.4 --all' "$WORK/calls-preinst-normal.log" || fail "expected dkms remove 2.1.4"
if grep -q 'dkms remove -m panasonic-ec -v 2.2.1' "$WORK/calls-preinst-normal.log"; then fail "must not dkms remove current 2.2.1"; fi

reset_tree
run_script preinst-repeat 0 "$FAKE" sh "$RENDER/preinst" upgrade
assert_no_disable preinst-repeat "$WORK/calls-preinst-repeat.log"
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
if grep -q 'dkms remove -m panasonic-ec -v 2.2.1' "$WORK/calls-preinst-repeat.log"; then fail "repeat removed current"; fi

reset_tree
rm -rf /usr/src/panasonic-ec-0.1.0
run_script preinst-broken 0 "$FAKE" sh "$RENDER/preinst" upgrade
assert_no_disable preinst-broken "$WORK/calls-preinst-broken.log"
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_exists /usr/src/other-0.1.0/other.c

reset_tree
if env PATH="/usr/bin:/bin" sh -c 'command -v dkms' >/dev/null 2>&1; then
  fail "dkms unexpectedly present in /usr/bin:/bin"
fi
run_script preinst-no-dkms 0 "$WORK/bin-nodkms" sh "$RENDER/preinst" upgrade
assert_no_disable preinst-no-dkms "$WORK/calls-preinst-no-dkms.log"
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_exists /usr/src/other-0.1.0/other.c

reset_tree
mkdir -p "$WORK/target-src"; printf 'important\n' > "$WORK/target-src/keep"
rm -rf /usr/src/panasonic-ec-0.1.0
ln -s "$WORK/target-src" /usr/src/panasonic-ec-0.1.0
run_script preinst-symlink-src 1 "$FAKE" sh "$RENDER/preinst" upgrade
assert_exists "$WORK/target-src/keep"
assert_exists /usr/src/panasonic-ec-0.1.0
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf

reset_tree
mkdir -p "$WORK/target-tree"; printf 'important\n' > "$WORK/target-tree/keep"
rm -rf /var/lib/dkms/panasonic-ec/0.1.0
ln -s "$WORK/target-tree" /var/lib/dkms/panasonic-ec/0.1.0
run_script preinst-symlink-tree 1 "$FAKE" sh "$RENDER/preinst" upgrade
assert_exists "$WORK/target-tree/keep"
assert_exists /var/lib/dkms/panasonic-ec/0.1.0
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf

reset_tree
mv /var/lib/dkms/panasonic-ec "$WORK/real-base"
ln -s "$WORK/real-base" /var/lib/dkms/panasonic-ec
run_script preinst-symlink-base 1 "$FAKE" sh "$RENDER/preinst" upgrade
assert_exists "$WORK/real-base/2.2.1"
rm -f /var/lib/dkms/panasonic-ec

# ---- Debian prerm remove / postrm remove|purge ----
reset_tree
run_script prerm-remove 0 "$FAKE" sh "$RENDER/prerm" remove
grep -q '^systemctl stop sv\.service$' "$WORK/calls-prerm-remove.log" || fail "prerm remove did not stop sv.service"
grep -q '^systemctl disable sv\.service$' "$WORK/calls-prerm-remove.log" || fail "prerm remove did not disable sv.service"
assert_absent /usr/src/panasonic-ec-2.2.1
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /usr/src/panasonic-ec-0.0.9
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.0.9
assert_absent "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_exists /usr/src/other-0.1.0/other.c
assert_exists /var/lib/dkms/other/0.1.0/keep
assert_exists /usr/src/panasonic-ec-extra/keep
assert_exists /var/lib/dkms/panasonic-ec/not-a-version/keep
run_script prerm-remove-repeat 0 "$FAKE" sh "$RENDER/prerm" remove
assert_exists /usr/src/other-0.1.0/other.c

reset_tree
run_script prerm-no-dkms 0 "$WORK/bin-nodkms" sh "$RENDER/prerm" remove
assert_absent /usr/src/panasonic-ec-2.2.1
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_exists /usr/src/other-0.1.0/other.c

reset_tree
STOP_FAIL=1 run_script prerm-remove-stop-fail 1 "$FAKE" sh "$RENDER/prerm" remove
assert_fail_closed_output prerm-remove-stop-fail "$WORK/out-prerm-remove-stop-fail.log" 'systemctl stop sv.service failed; sv.service may still be running'
assert_no_disable prerm-remove-stop-fail "$WORK/calls-prerm-remove-stop-fail.log"
assert_no_cleanup_calls prerm-remove-stop-fail "$WORK/calls-prerm-remove-stop-fail.log"
assert_uninstall_intact prerm-remove-stop-fail
echo "PASS prerm-remove-stop-fail (rc=1, no disable/DKMS cleanup)"

reset_tree
DISABLE_FAIL=1 run_script prerm-remove-disable-fail 1 "$FAKE" sh "$RENDER/prerm" remove
assert_fail_closed_output prerm-remove-disable-fail "$WORK/out-prerm-remove-disable-fail.log" 'systemctl disable sv.service failed; sv.service may still be enabled'
grep -q '^systemctl stop sv\.service$' "$WORK/calls-prerm-remove-disable-fail.log" || fail "prerm disable-fail did not try stop first"
grep -q '^systemctl disable sv\.service$' "$WORK/calls-prerm-remove-disable-fail.log" || fail "prerm disable-fail did not attempt disable"
[ "$(grep -n '^systemctl stop sv\.service$' "$WORK/calls-prerm-remove-disable-fail.log" | head -n1 | cut -d: -f1)" -lt "$(grep -n '^systemctl disable sv\.service$' "$WORK/calls-prerm-remove-disable-fail.log" | head -n1 | cut -d: -f1)" ] || fail "prerm disable attempted before stop"
assert_no_cleanup_calls prerm-remove-disable-fail "$WORK/calls-prerm-remove-disable-fail.log"
assert_uninstall_intact prerm-remove-disable-fail
echo "PASS prerm-remove-disable-fail (rc=1, no DKMS cleanup)"

reset_tree
run_script prerm-upgrade 0 "$FAKE" sh "$RENDER/prerm" upgrade
assert_no_stop prerm-upgrade "$WORK/calls-prerm-upgrade.log"
assert_no_disable prerm-upgrade "$WORK/calls-prerm-upgrade.log"
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists /usr/src/panasonic-ec-0.1.0

reset_tree
run_script prerm-deconfigure 0 "$FAKE" sh "$RENDER/prerm" deconfigure
assert_no_stop prerm-deconfigure "$WORK/calls-prerm-deconfigure.log"
assert_no_disable prerm-deconfigure "$WORK/calls-prerm-deconfigure.log"
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module/panasonic-ec.ko.zst"

reset_tree
run_script postrm-remove 0 "$FAKE" sh "$RENDER/postrm" remove
assert_no_stop postrm-remove "$WORK/calls-postrm-remove.log"
assert_no_disable postrm-remove "$WORK/calls-postrm-remove.log"
assert_absent /usr/src/panasonic-ec-2.2.1
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_absent "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_absent /run/sv
assert_absent /run/sv-sentinel/manual-fan
assert_absent /run/sv-sentinel
assert_exists /etc/sv/config.toml
assert_exists /etc/sv/mode
assert_exists /var/lib/sv/tier
assert_exists /var/lib/sv/mode
grep -q 'systemctl daemon-reload' "$WORK/calls-postrm-remove.log" || fail "postrm missing daemon-reload"
grep -q 'udevadm control --reload-rules' "$WORK/calls-postrm-remove.log" || fail "postrm missing udevadm reload"
grep -q 'depmod -a ' "$WORK/calls-postrm-remove.log" || fail "postrm missing depmod"
if grep -q 'userdel\|groupdel' "$WORK/calls-postrm-remove.log"; then fail "postrm remove must not delete accounts (purge only)"; fi
run_script postrm-remove-repeat 0 "$FAKE" sh "$RENDER/postrm" remove
assert_exists /usr/src/other-0.1.0/other.c

reset_tree
: > "$FAKE_STATE/active"
run_script postrm-remove-active 1 "$FAKE" sh "$RENDER/postrm" remove
grep -Fq 'sv.service is still active; refusing DKMS/runtime/account cleanup; stop and disable it and retry' "$WORK/out-postrm-remove-active.log" || { cat "$WORK/out-postrm-remove-active.log"; fail "postrm remove active guard error missing"; }
grep -q '^systemctl is-active --quiet sv\.service$' "$WORK/calls-postrm-remove-active.log" || fail "postrm remove active guard did not query is-active"
assert_no_cleanup_calls postrm-remove-active "$WORK/calls-postrm-remove-active.log"
assert_uninstall_intact postrm-remove-active
echo "PASS postrm-remove-active (rc=1, no DKMS/runtime/account cleanup)"

reset_tree
: > "$FAKE_STATE/active"
run_script postrm-purge-active 1 "$FAKE" sh "$RENDER/postrm" purge
grep -Fq 'sv.service is still active; refusing DKMS/runtime/account cleanup; stop and disable it and retry' "$WORK/out-postrm-purge-active.log" || { cat "$WORK/out-postrm-purge-active.log"; fail "postrm purge active guard error missing"; }
grep -q '^systemctl is-active --quiet sv\.service$' "$WORK/calls-postrm-purge-active.log" || fail "postrm purge active guard did not query is-active"
assert_no_cleanup_calls postrm-purge-active "$WORK/calls-postrm-purge-active.log"
assert_uninstall_intact postrm-purge-active
echo "PASS postrm-purge-active (rc=1, no DKMS/runtime/account cleanup)"

reset_tree
rm -f /etc/sv/config.toml
run_script postrm-purge 0 "$FAKE" sh "$RENDER/postrm" purge
assert_no_stop postrm-purge "$WORK/calls-postrm-purge.log"
assert_no_disable postrm-purge "$WORK/calls-postrm-purge.log"
assert_absent /usr/src/panasonic-ec-2.2.1
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_absent /var/lib/sv/tier
assert_absent /var/lib/sv/mode
assert_absent /etc/sv/mode
assert_absent /etc/sv
assert_absent /var/lib/sv
grep -q 'userdel sv' "$WORK/calls-postrm-purge.log" || fail "postrm purge missing userdel sv"
grep -q 'groupdel sv' "$WORK/calls-postrm-purge.log" || fail "postrm purge missing groupdel sv"
grep -q 'groupdel sv-ctl' "$WORK/calls-postrm-purge.log" || fail "postrm purge missing groupdel sv-ctl"
assert_exists /usr/src/other-0.1.0/other.c

reset_tree
run_script postrm-purge-config-kept 0 "$FAKE" sh "$RENDER/postrm" purge
assert_no_stop postrm-purge-config-kept "$WORK/calls-postrm-purge-config-kept.log"
assert_absent /etc/sv/mode
assert_exists /etc/sv/config.toml
assert_exists /etc/sv
assert_absent /var/lib/sv/mode
echo "PASS postrm-purge removes /etc/sv/mode, keeps non-empty /etc/sv config"

# ---- RPM %preun ---- (extracted without %preun/%postun headers)
reset_tree
run_script rpm-preun-upgrade 0 "$FAKE" sh "$WORK/rpm-preun.sh" 1
assert_no_stop rpm-preun-upgrade "$WORK/calls-rpm-preun-upgrade.log"
assert_no_disable rpm-preun-upgrade "$WORK/calls-rpm-preun-upgrade.log"
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists /usr/src/panasonic-ec-0.1.0
assert_exists "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_exists "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_exists /run/sv/runtime
assert_exists /run/sv-sentinel/manual-fan
assert_exists /etc/sv/config.toml
assert_exists /var/lib/sv/tier
grep -q 'userdel\|groupdel' "$WORK/calls-rpm-preun-upgrade.log" && fail "rpm %preun 1 must not delete accounts"

reset_tree
run_script rpm-preun-uninstall 0 "$FAKE" sh "$WORK/rpm-preun.sh" 0
grep -q '^systemctl stop sv\.service$' "$WORK/calls-rpm-preun-uninstall.log" || fail "rpm %preun uninstall did not stop sv.service"
grep -q '^systemctl disable sv\.service$' "$WORK/calls-rpm-preun-uninstall.log" || fail "rpm %preun uninstall did not disable sv.service"
assert_absent /usr/src/panasonic-ec-2.2.1
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_absent "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_exists /usr/src/other-0.1.0/other.c
assert_exists /var/lib/dkms/other/0.1.0/keep
assert_exists /run/sv/runtime
run_script rpm-preun-uninstall-repeat 0 "$FAKE" sh "$WORK/rpm-preun.sh" 0
assert_exists /usr/src/other-0.1.0/other.c

reset_tree
STOP_FAIL=1 run_script rpm-preun-stop-fail 1 "$FAKE" sh "$WORK/rpm-preun.sh" 0
assert_fail_closed_output rpm-preun-stop-fail "$WORK/out-rpm-preun-stop-fail.log" 'systemctl stop sv.service failed; sv.service may still be running'
assert_no_disable rpm-preun-stop-fail "$WORK/calls-rpm-preun-stop-fail.log"
assert_no_cleanup_calls rpm-preun-stop-fail "$WORK/calls-rpm-preun-stop-fail.log"
assert_uninstall_intact rpm-preun-stop-fail
echo "PASS rpm-preun-stop-fail (rc=1, no disable/DKMS cleanup)"

reset_tree
DISABLE_FAIL=1 run_script rpm-preun-disable-fail 1 "$FAKE" sh "$WORK/rpm-preun.sh" 0
assert_fail_closed_output rpm-preun-disable-fail "$WORK/out-rpm-preun-disable-fail.log" 'systemctl disable sv.service failed; sv.service may still be enabled'
grep -q '^systemctl stop sv\.service$' "$WORK/calls-rpm-preun-disable-fail.log" || fail "rpm preun disable-fail did not try stop first"
grep -q '^systemctl disable sv\.service$' "$WORK/calls-rpm-preun-disable-fail.log" || fail "rpm preun disable-fail did not attempt disable"
[ "$(grep -n '^systemctl stop sv\.service$' "$WORK/calls-rpm-preun-disable-fail.log" | head -n1 | cut -d: -f1)" -lt "$(grep -n '^systemctl disable sv\.service$' "$WORK/calls-rpm-preun-disable-fail.log" | head -n1 | cut -d: -f1)" ] || fail "rpm preun disable attempted before stop"
assert_no_cleanup_calls rpm-preun-disable-fail "$WORK/calls-rpm-preun-disable-fail.log"
assert_uninstall_intact rpm-preun-disable-fail
echo "PASS rpm-preun-disable-fail (rc=1, no DKMS cleanup)"

reset_tree
mkdir -p "$WORK/rpm-target"; printf 'keep\n' > "$WORK/rpm-target/keep"
rm -rf /var/lib/dkms/panasonic-ec/0.1.0
ln -s "$WORK/rpm-target" /var/lib/dkms/panasonic-ec/0.1.0
run_script rpm-preun-symlink 1 "$FAKE" sh "$WORK/rpm-preun.sh" 0
assert_exists "$WORK/rpm-target/keep"
assert_exists /var/lib/dkms/panasonic-ec/0.1.0
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists /run/sv/runtime

# ---- RPM %postun: upgrade ($1=1) must preserve current/runtime/accounts; uninstall ($1=0) clears all ----
reset_tree
run_script rpm-postun-upgrade 0 "$FAKE" sh "$WORK/rpm-postun.sh" 1
assert_no_stop rpm-postun-upgrade "$WORK/calls-rpm-postun-upgrade.log"
assert_no_disable rpm-postun-upgrade "$WORK/calls-rpm-postun-upgrade.log"
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_exists "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_exists /usr/src/panasonic-ec-0.1.0
assert_exists "/var/lib/dkms/panasonic-ec/0.1.0/$KVER/x86_64/module"
assert_exists /run/sv/runtime
assert_exists /run/sv-sentinel/manual-fan
assert_exists /etc/sv/config.toml
assert_exists /etc/sv/mode
assert_exists /var/lib/sv/tier
assert_exists /var/lib/sv/mode
if grep -q 'dkms remove\|userdel\|groupdel' "$WORK/calls-rpm-postun-upgrade.log"; then cat "$WORK/calls-rpm-postun-upgrade.log"; fail "rpm %postun upgrade removed DKMS/accounts"; fi
grep -q '^systemctl daemon-reload$' "$WORK/calls-rpm-postun-upgrade.log" || fail "rpm %postun upgrade missing daemon-reload"
grep -q '^udevadm control --reload-rules$' "$WORK/calls-rpm-postun-upgrade.log" || fail "rpm %postun upgrade missing udevadm reload"
grep -q '^depmod -a ' "$WORK/calls-rpm-postun-upgrade.log" || fail "rpm %postun upgrade missing depmod"
run_script rpm-postun-upgrade-repeat 0 "$FAKE" sh "$WORK/rpm-postun.sh" 1
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists /run/sv/runtime

reset_tree
run_script rpm-postun-uninstall 0 "$FAKE" sh "$WORK/rpm-postun.sh" 0
assert_no_stop rpm-postun-uninstall "$WORK/calls-rpm-postun-uninstall.log"
assert_no_disable rpm-postun-uninstall "$WORK/calls-rpm-postun-uninstall.log"
assert_absent /usr/src/panasonic-ec-2.2.1
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_absent "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_absent /run/sv
assert_absent /run/sv-sentinel/manual-fan
assert_absent /run/sv-sentinel
assert_exists /etc/sv/config.toml
assert_absent /etc/sv/mode
assert_exists /var/lib/sv/tier
assert_exists /var/lib/sv/mode
assert_exists /usr/src/other-0.1.0/other.c
assert_exists /var/lib/dkms/other/0.1.0/keep
grep -q 'userdel sv' "$WORK/calls-rpm-postun-uninstall.log" || fail "rpm %postun uninstall missing userdel sv"
grep -q 'groupdel sv' "$WORK/calls-rpm-postun-uninstall.log" || fail "rpm %postun uninstall missing groupdel sv"
grep -q 'groupdel sv-ctl' "$WORK/calls-rpm-postun-uninstall.log" || fail "rpm %postun uninstall missing groupdel sv-ctl"
run_script rpm-postun-uninstall-repeat 0 "$FAKE" sh "$WORK/rpm-postun.sh" 0
assert_exists /usr/src/other-0.1.0/other.c

reset_tree
: > "$FAKE_STATE/active"
run_script rpm-postun-uninstall-active 1 "$FAKE" sh "$WORK/rpm-postun.sh" 0
grep -Fq 'sv.service is still active; refusing DKMS/runtime/account cleanup; stop and disable it and retry' "$WORK/out-rpm-postun-uninstall-active.log" || { cat "$WORK/out-rpm-postun-uninstall-active.log"; fail "rpm postun active guard error missing"; }
grep -q '^systemctl is-active --quiet sv\.service$' "$WORK/calls-rpm-postun-uninstall-active.log" || fail "rpm postun active guard did not query is-active"
assert_no_cleanup_calls rpm-postun-uninstall-active "$WORK/calls-rpm-postun-uninstall-active.log"
assert_uninstall_intact rpm-postun-uninstall-active
echo "PASS rpm-postun-uninstall-active (rc=1, no DKMS/runtime/account cleanup)"

reset_tree
mkdir -p "$WORK/rpm-target2"; printf 'keep\n' > "$WORK/rpm-target2/keep"
rm -rf /usr/src/panasonic-ec-0.1.0
ln -s "$WORK/rpm-target2" /usr/src/panasonic-ec-0.1.0
run_script rpm-postun-symlink 1 "$FAKE" sh "$WORK/rpm-postun.sh" 0
assert_exists "$WORK/rpm-target2/keep"
assert_exists /usr/src/panasonic-ec-0.1.0
assert_exists /run/sv/runtime

reset_tree
run_script rpm-postun-no-dkms 0 "$WORK/bin-nodkms" sh "$WORK/rpm-postun.sh" 0
assert_absent /usr/src/panasonic-ec-2.2.1
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_absent /run/sv
assert_exists /usr/src/other-0.1.0/other.c

# ---- Arch pre_install/pre_upgrade/pre_remove/post_remove ----
reset_tree
run_script arch-pre_install 0 "$FAKE" bash -c '. "$WORK/sv.install"; pre_install'
assert_no_stop arch-pre_install "$WORK/calls-arch-pre_install.log"
assert_no_disable arch-pre_install "$WORK/calls-arch-pre_install.log"
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/2.2.1/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_exists "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_exists /usr/src/other-0.1.0/other.c
assert_exists /run/sv/runtime

reset_tree
run_script arch-pre_upgrade 0 "$FAKE" bash -c '. "$WORK/sv.install"; pre_upgrade'
assert_no_stop arch-pre_upgrade "$WORK/calls-arch-pre_upgrade.log"
assert_no_disable arch-pre_upgrade "$WORK/calls-arch-pre_upgrade.log"
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /usr/src/panasonic-ec-0.0.9
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_exists "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_exists /run/sv/runtime
assert_exists /run/sv-sentinel/manual-fan
assert_exists /etc/sv/config.toml
assert_exists /etc/sv/mode
assert_exists /var/lib/sv/tier
assert_exists /usr/src/other-0.1.0/other.c
run_script arch-pre_upgrade-repeat 0 "$FAKE" bash -c '. "$WORK/sv.install"; pre_upgrade'
assert_exists /usr/src/panasonic-ec-2.2.1/dkms.conf

reset_tree
run_script arch-pre_remove 0 "$FAKE" bash -c '. "$WORK/sv.install"; pre_remove'
grep -q '^systemctl stop sv\.service$' "$WORK/calls-arch-pre_remove.log" || fail "arch pre_remove did not stop sv.service"
grep -q '^systemctl disable sv\.service$' "$WORK/calls-arch-pre_remove.log" || fail "arch pre_remove did not disable sv.service"
assert_absent /usr/src/panasonic-ec-2.2.1
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_absent "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_exists /usr/src/other-0.1.0/other.c
assert_exists /var/lib/dkms/other/0.1.0/keep
assert_exists /usr/src/panasonic-ec-extra/keep
assert_exists /var/lib/dkms/panasonic-ec/not-a-version/keep
run_script arch-pre_remove-repeat 0 "$FAKE" bash -c '. "$WORK/sv.install"; pre_remove'
assert_exists /usr/src/other-0.1.0/other.c

reset_tree
STOP_FAIL=1 run_script arch-pre_remove-stop-fail 1 "$FAKE" bash -c '. "$WORK/sv.install"; pre_remove'
assert_fail_closed_output arch-pre_remove-stop-fail "$WORK/out-arch-pre_remove-stop-fail.log" 'systemctl stop sv.service failed; sv.service may still be running'
assert_no_disable arch-pre_remove-stop-fail "$WORK/calls-arch-pre_remove-stop-fail.log"
assert_no_cleanup_calls arch-pre_remove-stop-fail "$WORK/calls-arch-pre_remove-stop-fail.log"
assert_uninstall_intact arch-pre_remove-stop-fail
echo "PASS arch-pre_remove-stop-fail (rc=1, no disable/DKMS cleanup)"

reset_tree
DISABLE_FAIL=1 run_script arch-pre_remove-disable-fail 1 "$FAKE" bash -c '. "$WORK/sv.install"; pre_remove'
assert_fail_closed_output arch-pre_remove-disable-fail "$WORK/out-arch-pre_remove-disable-fail.log" 'systemctl disable sv.service failed; sv.service may still be enabled'
grep -q '^systemctl stop sv\.service$' "$WORK/calls-arch-pre_remove-disable-fail.log" || fail "arch pre_remove disable-fail did not try stop first"
grep -q '^systemctl disable sv\.service$' "$WORK/calls-arch-pre_remove-disable-fail.log" || fail "arch pre_remove disable-fail did not attempt disable"
[ "$(grep -n '^systemctl stop sv\.service$' "$WORK/calls-arch-pre_remove-disable-fail.log" | head -n1 | cut -d: -f1)" -lt "$(grep -n '^systemctl disable sv\.service$' "$WORK/calls-arch-pre_remove-disable-fail.log" | head -n1 | cut -d: -f1)" ] || fail "arch pre_remove disable attempted before stop"
assert_no_cleanup_calls arch-pre_remove-disable-fail "$WORK/calls-arch-pre_remove-disable-fail.log"
assert_uninstall_intact arch-pre_remove-disable-fail
echo "PASS arch-pre_remove-disable-fail (rc=1, no DKMS cleanup)"

reset_tree
mkdir -p "$WORK/arch-target"; printf 'keep\n' > "$WORK/arch-target/keep"
rm -rf /usr/src/panasonic-ec-0.1.0
ln -s "$WORK/arch-target" /usr/src/panasonic-ec-0.1.0
run_script arch-pre_remove-symlink 1 "$FAKE" bash -c '. "$WORK/sv.install"; pre_remove'
assert_exists "$WORK/arch-target/keep"
assert_exists /usr/src/panasonic-ec-0.1.0

reset_tree
run_script arch-post_remove 0 "$FAKE" bash -c '. "$WORK/sv.install"; post_remove'
assert_no_stop arch-post_remove "$WORK/calls-arch-post_remove.log"
assert_no_disable arch-post_remove "$WORK/calls-arch-post_remove.log"
assert_absent /usr/src/panasonic-ec-2.2.1
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_absent "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_absent /run/sv
assert_absent /run/sv-sentinel/manual-fan
assert_absent /run/sv-sentinel
assert_exists /etc/sv/config.toml
assert_absent /etc/sv/mode
assert_exists /var/lib/sv/tier
assert_exists /var/lib/sv/mode
assert_exists /usr/src/other-0.1.0/other.c
assert_exists /var/lib/dkms/other/0.1.0/keep
grep -q 'userdel sv' "$WORK/calls-arch-post_remove.log" || fail "arch post_remove missing userdel sv"
grep -q 'groupdel sv' "$WORK/calls-arch-post_remove.log" || fail "arch post_remove missing groupdel sv"
grep -q 'groupdel sv-ctl' "$WORK/calls-arch-post_remove.log" || fail "arch post_remove missing groupdel sv-ctl"
run_script arch-post_remove-repeat 0 "$FAKE" bash -c '. "$WORK/sv.install"; post_remove'
assert_exists /usr/src/other-0.1.0/other.c

reset_tree
: > "$FAKE_STATE/active"
run_script arch-post_remove-active 1 "$FAKE" bash -c '. "$WORK/sv.install"; post_remove'
grep -Fq 'sv.service is still active; refusing DKMS/runtime/account cleanup; stop and disable it and retry' "$WORK/out-arch-post_remove-active.log" || { cat "$WORK/out-arch-post_remove-active.log"; fail "arch post_remove active guard error missing"; }
grep -q '^systemctl is-active --quiet sv\.service$' "$WORK/calls-arch-post_remove-active.log" || fail "arch post_remove active guard did not query is-active"
assert_no_cleanup_calls arch-post_remove-active "$WORK/calls-arch-post_remove-active.log"
assert_uninstall_intact arch-post_remove-active
echo "PASS arch-post_remove-active (rc=1, no DKMS/runtime/account cleanup)"

reset_tree
run_script arch-post_remove-no-dkms 0 "$WORK/bin-nodkms" bash -c '. "$WORK/sv.install"; post_remove'
assert_no_disable arch-post_remove-no-dkms "$WORK/calls-arch-post_remove-no-dkms.log"
assert_absent /usr/src/panasonic-ec-2.2.1
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_exists /usr/src/other-0.1.0/other.c

rm -f /var/lib/dkms/panasonic-ec 2>/dev/null || true
echo "DRIVER: all version/cleanup scenarios passed"
EOF
chmod 0755 "$WORK/driver.sh"
FAKE="$FAKE" WORK="$WORK" FAKE_STATE="$FAKE_STATE" unshare -m bash "$WORK/driver.sh" "$WORK/render" "$KVER" "$FAKE" "$WORK" "$FAKE_STATE"

# Rendered/template consistency: all three uninstall formats carry the same
# fail-closed stop/disable and cleanup-phase active guard.
for f in \
  "$ROOT/packaging/deb/prerm.in" "$ROOT/packaging/rpm/sv.spec.in" "$ROOT/packaging/arch/sv.install.in" \
  "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install" \
  "$WORK/render/prerm" "$WORK/rpm-preun.sh" "$WORK/sv.install"; do
  grep -Fq 'if ! systemctl stop sv.service; then' "$f" || fail "uninstall stop fail-closed logic missing: $f"
  grep -Fq 'if ! systemctl disable sv.service; then' "$f" || fail "uninstall disable fail-closed logic missing: $f"
  grep -Fq 'uninstall aborted before DKMS/runtime cleanup; repair and retry' "$f" || fail "uninstall abort/retry message missing: $f"
done
for f in \
  "$ROOT/packaging/deb/postrm.in" "$ROOT/packaging/rpm/sv.spec.in" "$ROOT/packaging/arch/sv.install.in" \
  "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install" \
  "$WORK/render/postrm" "$WORK/rpm-postun.sh" "$WORK/sv.install"; do
  grep -Fq 'if systemctl is-active --quiet sv.service; then' "$f" || fail "cleanup active guard missing: $f"
  grep -Fq 'sv.service is still active; refusing DKMS/runtime/account cleanup' "$f" || fail "cleanup active guard message missing: $f"
done
for f in \
  "$ROOT/packaging/deb/postrm.in" "$ROOT/packaging/rpm/sv.spec.in" "$ROOT/packaging/arch/sv.install.in" \
  "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install" \
  "$WORK/render/postrm" "$WORK/rpm-postun.sh" "$WORK/sv.install"; do
  grep -Fq 'rm -f /etc/sv/mode || fail "cannot remove /etc/sv/mode"' "$f" || fail "uninstall /etc/sv/mode removal missing: $f"
done
bash "$ROOT/scripts/render-packaging.sh" --check >/dev/null || fail "render-packaging.sh --check failed"
echo "PASS uninstall fail-closed/active-guard/mode-removal consistency (three formats, templates + rendered outputs, render-packaging --check)"
echo "P6 VERSION/CLEANUP TESTS: OK"
