#!/usr/bin/env bash
# Offline behavior tests for package-upgrade try-restart skip/error semantics:
# Debian postinst (configure with $2 = upgrade), RPM %post ($1 >= 2),
# Arch post_upgrade. Private mount namespace with tmpfs over system paths and
# fake systemctl/modinfo/dkms/getent tools. No real system writes, no real
# module load/unload, no real service/systemctl/config changes.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() {
  echo "P6 TRY-RESTART TESTS: FAIL: $*" >&2
  exit 1
}
[ "$(id -u)" -eq 0 ] || fail "requires root for private mount namespace isolation"
WORK="$(mktemp -d /tmp/p6-try-restart.XXXXXX)"
trap 'rm -rf "$WORK"' EXIT HUP INT TERM

# Read-only host /etc isolation baseline (recorded before any namespace work).
host_path_state() {
  local p=$1
  if [ -L "$p" ]; then
    printf 'SYMLINK:%s\n' "$(readlink "$p")"
  elif [ -f "$p" ]; then
    printf 'FILE:%s\n' "$(sha256sum "$p" | awk '{print $1}')"
  elif [ -e "$p" ]; then
    printf 'OTHER\n'
  else
    printf 'ABSENT\n'
  fi
}
HOST_SV_CONF_STATE="$(host_path_state /etc/sv.conf)"
HOST_SV_CONF_BAK_STATE="$(host_path_state /etc/sv.conf.bak)"
HOST_PROBE_STATE="$(host_path_state /etc/.p6-try-restart-isolation-probe)"
HOST_HAD_SV_CONF=0
case "$HOST_SV_CONF_STATE" in ABSENT) ;; *) HOST_HAD_SV_CONF=1 ;; esac
HOST_HAD_SV_CONF_BAK=0
case "$HOST_SV_CONF_BAK_STATE" in ABSENT) ;; *) HOST_HAD_SV_CONF_BAK=1 ;; esac
export HOST_HAD_SV_CONF HOST_HAD_SV_CONF_BAK
echo "HOST /etc pre-state: /etc/sv.conf=$HOST_SV_CONF_STATE /etc/sv.conf.bak=$HOST_SV_CONF_BAK_STATE probe=$HOST_PROBE_STATE"

bash "$ROOT/packaging/deb/build-deb.sh" --render-dir "$WORK/render" >/dev/null
awk '/^%post -p \/bin\/sh/{f=1;next} /^%preun /{f=0} f' "$ROOT/packaging/rpm/sv.spec" \
  | sed 's/%{version}/2.1.4/g' > "$WORK/rpm-post.sh"
cp "$ROOT/packaging/arch/sv.install" "$WORK/sv.install"
mkdir -p "$WORK/src"
for f in Makefile panasonic-ec.c panasonic-ec-core.h; do
  cp "$ROOT/kernel/panasonic-ec/$f" "$WORK/src/$f"
done
cp "$ROOT/packaging/dkms/dkms.conf" "$WORK/src/dkms.conf"
cp "$ROOT/packaging/dkms/source.sha256" "$WORK/src/source.sha256"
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
  *) exit 99 ;;
esac
EOF
cat > "$FAKE/modinfo" <<'EOF'
#!/bin/sh
echo "modinfo $*" >> "$CALL_LOG"
field=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    -F) shift; field=$1 ;;
  esac
  shift
done
if [ -n "${MODINFO_FAIL:-}" ]; then
  case ",${MODINFO_FAIL}," in
    *",all,"*|*",$field,"*) exit 1 ;;
  esac
fi
case "$field" in
  filename) printf '%s\n' "${MODINFO_FILE:-$WORK/fixture-module.ko.zst}" ;;
  srcversion) printf '%s\n' "${MODINFO_SRC-DISKSRC}" ;;
  name) printf '%s\n' "${MODINFO_NAME-panasonic_ec}" ;;
  vermagic) printf '%s\n' "${MODINFO_VERMAGIC-${KVER} SMP mod_unload}" ;;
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
cat > "$FAKE/getent" <<'EOF'
#!/bin/sh
echo "getent $*" >> "$CALL_LOG"
if [ "$1" = "group" ] && [ "$2" = "sv-ctl" ]; then
  echo "sv-ctl:x:999:"
  exit 0
fi
if [ "$1" = "passwd" ]; then
  exit 0
fi
exit 2
EOF
cat > "$FAKE/sleep" <<'EOF'
#!/bin/sh
exit 0
EOF
for t in systemd-sysusers systemd-tmpfiles depmod udevadm chown chmod; do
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
for d in /sys /lib/modules /usr/src /var/lib/dkms /var/lib/sv /run; do
  mount -t tmpfs -o mode=0755 tmpfs "$d"
done
# Cover the entire /etc with a private tmpfs so host /etc/sv.conf and
# /etc/sv.conf.bak are not visible and any postinst/migrate write cannot reach
# the host. Subdirectories live inside this private tmpfs (no separate mounts).
mount -t tmpfs -o mode=0755 tmpfs /etc
mkdir -p /etc/sv /etc/default
fail() { echo "DRIVER FAIL: $*" >&2; exit 1; }
isolation_check() { # phase
  local phase=$1
  [ "$(stat -f -c %T /etc)" = "tmpfs" ] || fail "isolation $phase: /etc is not a tmpfs mount"
  grep -Eq ' /etc [^ ]+ - tmpfs ' /proc/self/mountinfo \
    || fail "isolation $phase: /etc tmpfs mount not found in mountinfo"
  if [ -e /etc/sv.conf ] || [ -L /etc/sv.conf ]; then
    fail "isolation $phase: /etc/sv.conf visible in namespace"
  fi
  if [ -e /etc/sv.conf.bak ] || [ -L /etc/sv.conf.bak ]; then
    fail "isolation $phase: /etc/sv.conf.bak visible in namespace"
  fi
  if [ ! -e /etc/.p6-try-restart-isolation-probe ] || [ -L /etc/.p6-try-restart-isolation-probe ]; then
    fail "isolation $phase: namespace probe missing"
  fi
  if [ -e /proc/1/root/etc/.p6-try-restart-isolation-probe ] || [ -L /proc/1/root/etc/.p6-try-restart-isolation-probe ]; then
    fail "isolation $phase: namespace probe leaked to host /etc"
  fi
  if [ "${HOST_HAD_SV_CONF:-0}" = 1 ]; then
    if [ ! -e /proc/1/root/etc/sv.conf ] && [ ! -L /proc/1/root/etc/sv.conf ]; then
      fail "isolation $phase: host /etc/sv.conf no longer present via /proc/1/root"
    fi
  else
    if [ -e /proc/1/root/etc/sv.conf ] || [ -L /proc/1/root/etc/sv.conf ]; then
      fail "isolation $phase: unexpected host /etc/sv.conf appeared"
    fi
  fi
  if [ "${HOST_HAD_SV_CONF_BAK:-0}" = 1 ]; then
    if [ ! -e /proc/1/root/etc/sv.conf.bak ] && [ ! -L /proc/1/root/etc/sv.conf.bak ]; then
      fail "isolation $phase: host /etc/sv.conf.bak no longer present via /proc/1/root"
    fi
  else
    if [ -e /proc/1/root/etc/sv.conf.bak ] || [ -L /proc/1/root/etc/sv.conf.bak ]; then
      fail "isolation $phase: unexpected host /etc/sv.conf.bak appeared"
    fi
  fi
  echo "ISOLATION OK ($phase): /etc is private tmpfs; /etc/sv.conf and /etc/sv.conf.bak absent in namespace; namespace probe not on host; host /etc/sv.conf* state matches baseline"
}
printf 'namespace-isolated\n' > /etc/.p6-try-restart-isolation-probe
isolation_check start
reset_fixtures() {
  local loaded_src="$1" loaded_dir="$2"
  rm -rf /sys/module /sys/devices /sys/class /lib/modules/* /usr/src/* /var/lib/dkms/* /var/lib/sv/* /etc/sv/* /etc/default/* /run/* 2>/dev/null || true
  mkdir -p /etc/sv /etc/default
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
  mkdir -p /usr/src/panasonic-ec-2.1.4
  cp "$WORK/src/Makefile" "$WORK/src/panasonic-ec.c" "$WORK/src/panasonic-ec-core.h" \
     "$WORK/src/dkms.conf" "$WORK/src/source.sha256" /usr/src/panasonic-ec-2.1.4/
  mkdir -p "/var/lib/dkms/panasonic-ec/2.1.4/$KVER/x86_64/module"
  cp "$WORK/fixture-module.ko.zst" "/var/lib/dkms/panasonic-ec/2.1.4/$KVER/x86_64/module/panasonic-ec.ko.zst"
}
try_count() { local c; c="$(grep -c '^systemctl try-restart sv.service$' "$1" || true)"; echo "${c:-0}"; }
assert_no_trap() { # name log
  local name=$1 log=$2
  if grep -E 'TRAP-|(^| |=)rmmod( |$)|(^| |=)modprobe( |$)|insmod' "$log" >/dev/null; then
    cat "$log"; fail "$name executed forbidden module/trap call"
  fi
  if grep -Fq 'sv-upgrade-restart' "$WORK/out-$name.log" "$log" >/dev/null; then
    fail "$name references complex helper"
  fi
}
assert_no_stop() { # name log
  local name=$1 log=$2
  if grep -q '^systemctl stop' "$log"; then cat "$log"; fail "$name must not stop sv.service"; fi
}
assert_only_allowed_systemctl() { # name log
  local name=$1 log=$2
  local bad="$WORK/bad-$name"
  grep '^systemctl ' "$log" | grep -Ev '^systemctl (is-active --quiet sv\.service|daemon-reload|try-restart sv\.service)$' > "$bad" || true
  if [ -s "$bad" ]; then cat "$bad"; fail "$name unexpected systemctl call"; fi
}
run_upgrade() { # impl name expected_rc ENV... (env pairs only)
  local impl=$1 name=$2 expected=$3; shift 3
  local log="$WORK/calls-$impl-$name.log"
  : > "$log"
  local rc=0 out
  case "$impl" in
    deb) if out="$(env CALL_LOG="$log" PATH="$FAKE:/usr/bin:/bin" "$@" sh "$RENDER/postinst" configure 0.2.0-4 2>&1)"; then rc=0; else rc=$?; fi ;;
    rpm) if out="$(env CALL_LOG="$log" PATH="$FAKE:/usr/bin:/bin" "$@" sh "$WORK/rpm-post.sh" 2 2>&1)"; then rc=0; else rc=$?; fi ;;
    arch) if out="$(env CALL_LOG="$log" PATH="$FAKE:/usr/bin:/bin" "$@" bash -c ". \"$WORK/sv.install\"; post_upgrade" 2>&1)"; then rc=0; else rc=$?; fi ;;
    *) fail "bad impl $impl" ;;
  esac
  printf '%s\n' "$out" > "$WORK/out-$impl-$name.log"
  [ "$rc" = "$expected" ] || { echo "$out"; fail "$impl-$name rc=$rc expected $expected"; }
  LAST_NAME="$impl-$name"; LAST_LOG="$log"; LAST_OUT="$WORK/out-$impl-$name.log"
}
assert_skip_case() { # description
  local desc=$1
  local n
  n="$(try_count "$LAST_LOG")"
  if [ "$n" != 0 ]; then cat "$LAST_LOG"; fail "$LAST_NAME ($desc): try-restart count $n expected 0"; fi
  if ! grep -Fq 'reboot required' "$LAST_OUT"; then cat "$LAST_OUT"; fail "$LAST_NAME ($desc): missing 'reboot required'"; fi
  assert_no_trap "$LAST_NAME" "$LAST_LOG"
  assert_only_allowed_systemctl "$LAST_NAME" "$LAST_LOG"
  echo "PASS $LAST_NAME ($desc) rc=0, try-restart=0, reboot required"
}
assert_try_success() { # description
  local desc=$1 n
  n="$(try_count "$LAST_LOG")"
  [ "$n" = 1 ] || { cat "$LAST_LOG"; fail "$LAST_NAME ($desc): try-restart count $n expected 1"; }
  grep -Fq 'upgrade try-restart of active sv.service completed' "$LAST_OUT" || { cat "$LAST_OUT"; fail "$LAST_NAME ($desc): missing success notice"; }
  assert_no_trap "$LAST_NAME" "$LAST_LOG"
  assert_only_allowed_systemctl "$LAST_NAME" "$LAST_LOG"
  echo "PASS $LAST_NAME ($desc) rc=0, try-restart=1"
}
run_skip_all() { # description env_groups...: runs deb/rpm/arch as upgrades, all must skip rc0
  local desc=$1; shift
  run_upgrade deb "$desc-deb" 0 "$@"; assert_skip_case "$desc deb"
  run_upgrade rpm "$desc-rpm" 0 "$@"; assert_skip_case "$desc rpm"
  run_upgrade arch "$desc-arch" 0 "$@"; assert_skip_case "$desc arch"
}

# 1. active + consistent => exactly one try-restart for each packaging format
reset_fixtures DISKSRC 1
run_upgrade deb active-match 0 SYST_ACTIVE=1; assert_try_success "active+consistent deb"
run_upgrade rpm active-match 0 SYST_ACTIVE=1; assert_try_success "active+consistent rpm"
run_upgrade arch active-match 0 SYST_ACTIVE=1; assert_try_success "active+consistent arch"

# 2. inactive => no try-restart, explicit note
reset_fixtures DISKSRC 1
for impl in deb rpm arch; do
  run_upgrade "$impl" inactive 0 SYST_ACTIVE=0
  [ "$(try_count "$LAST_LOG")" = 0 ] || { cat "$LAST_LOG"; fail "$impl-inactive must not try-restart"; }
  grep -Fq 'not active; skipping upgrade try-restart' "$LAST_OUT" || { cat "$LAST_OUT"; fail "missing $impl inactive notice"; }
  assert_no_trap "$impl-inactive" "$LAST_LOG"
  assert_only_allowed_systemctl "$impl-inactive" "$LAST_LOG"
  echo "PASS $impl-inactive"
done

# 3. fresh install / first installation never try-restarts
reset_fixtures DISKSRC 1
for impl in deb rpm arch; do
  log="$WORK/calls-$impl-fresh.log"; : > "$log"
  rc=0
  case "$impl" in
    deb) out="$(env CALL_LOG="$log" PATH="$FAKE:/usr/bin:/bin" sh "$RENDER/postinst" configure 2>&1)" || rc=$? ;;
    rpm) out="$(env CALL_LOG="$log" PATH="$FAKE:/usr/bin:/bin" sh "$WORK/rpm-post.sh" 1 2>&1)" || rc=$? ;;
    arch) out="$(env CALL_LOG="$log" PATH="$FAKE:/usr/bin:/bin" bash -c ". \"$WORK/sv.install\"; post_install" 2>&1)" || rc=$? ;;
  esac
  printf '%s\n' "$out" > "$WORK/out-$impl-fresh.log"
  [ "$rc" = 0 ] || { echo "$out"; fail "$impl-fresh rc=$rc"; }
  [ "$(try_count "$log")" = 0 ] || { cat "$log"; fail "$impl-fresh must not try-restart"; }
  assert_no_trap "$impl-fresh" "$log"
  assert_no_stop "$impl-fresh" "$log"
  echo "PASS $impl-fresh (no try-restart)"
done

# 4. srcversion mismatch / unknown
reset_fixtures OLDSRC 1
run_skip_all "srcversion-mismatch" SYST_ACTIVE=1 MODINFO_SRC=DISKSRC
reset_fixtures - 1
run_skip_all "loaded-src-unknown" SYST_ACTIVE=1 MODINFO_SRC=DISKSRC
reset_fixtures DISKSRC 1
run_skip_all "disk-src-unknown" SYST_ACTIVE=1 MODINFO_SRC=

# 5. vermagic mismatch
reset_fixtures DISKSRC 1
run_skip_all "vermagic-mismatch" SYST_ACTIVE=1 MODINFO_VERMAGIC="other-kernel SMP"

# 6. module file missing / module name mismatch
reset_fixtures DISKSRC 1
run_skip_all "module-file-missing" SYST_ACTIVE=1 MODINFO_FILE="$WORK/no-such-module.ko.zst"
reset_fixtures DISKSRC 1
run_skip_all "module-name-mismatch" SYST_ACTIVE=1 MODINFO_NAME=other_ec

# 7. modinfo failures (exit non-zero / unknown field values)
for field in srcversion filename vermagic name; do
  reset_fixtures DISKSRC 1
  run_skip_all "modinfo-fail-$field" SYST_ACTIVE=1 MODINFO_FAIL="$field"
done

# 8. loaded module not present
reset_fixtures - 0
run_skip_all "loaded-module-missing" SYST_ACTIVE=1

# 9. DKMS source missing / manifest missing / content mismatch / version mismatch
reset_fixtures DISKSRC 1
rm -f /usr/src/panasonic-ec-2.1.4/dkms.conf
run_skip_all "dkms-source-missing" SYST_ACTIVE=1

reset_fixtures DISKSRC 1
rm -rf /usr/src/panasonic-ec-2.1.4
run_skip_all "dkms-source-dir-missing" SYST_ACTIVE=1

reset_fixtures DISKSRC 1
rm -f /usr/src/panasonic-ec-2.1.4/source.sha256
run_skip_all "dkms-manifest-missing" SYST_ACTIVE=1

reset_fixtures DISKSRC 1
printf 'changed\n' >> /usr/src/panasonic-ec-2.1.4/panasonic-ec.c
run_skip_all "dkms-source-content-mismatch" SYST_ACTIVE=1

reset_fixtures DISKSRC 1
sed -i 's/PACKAGE_VERSION="2.1.4"/PACKAGE_VERSION="0.1.0"/' /usr/src/panasonic-ec-2.1.4/dkms.conf
run_skip_all "dkms-source-version-mismatch" SYST_ACTIVE=1

# 10. try-restart failure: one call, clear warning, no loop, rc0
reset_fixtures DISKSRC 1
for impl in deb rpm arch; do
  run_upgrade "$impl" try-fail 0 SYST_ACTIVE=1 SYST_TRY_FAIL=1
  [ "$(try_count "$LAST_LOG")" = 1 ] || { cat "$LAST_LOG"; fail "$impl-try-fail try count"; }
  grep -Fq 'try-restart of sv.service failed' "$LAST_OUT" || { cat "$LAST_OUT"; fail "$impl-try-fail warning"; }
  grep -Fq 'no restart loop' "$LAST_OUT" || { cat "$LAST_OUT"; fail "$impl-try-fail no-loop"; }
  assert_no_trap "$impl-try-fail" "$LAST_LOG"
  echo "PASS $impl-try-fail"
done

# 11. repeated invocation: each active+consistent run does exactly one try-restart
reset_fixtures DISKSRC 1
run_upgrade deb repeat-1 0 SYST_ACTIVE=1; assert_try_success "repeat 1"
run_upgrade deb repeat-2 0 SYST_ACTIVE=1; assert_try_success "repeat 2"

isolation_check end
echo "DRIVER: all try-restart scenarios passed"
EOF
chmod 0755 "$WORK/driver.sh"
FAKE="$FAKE" WORK="$WORK" HOST_HAD_SV_CONF="$HOST_HAD_SV_CONF" HOST_HAD_SV_CONF_BAK="$HOST_HAD_SV_CONF_BAK" \
  unshare -m bash "$WORK/driver.sh" "$WORK/render" "$KVER" "$FAKE" "$WORK"

verify_host_unchanged() { # PATH BEFORE LABEL
  local p=$1 before=$2 label=$3 after
  after="$(host_path_state "$p")"
  if [ "$after" != "$before" ]; then
    fail "host $label changed during test: before='$before' after='$after'"
  fi
  echo "ISOLATION OK host $label unchanged ($after)"
}
verify_host_unchanged /etc/sv.conf "$HOST_SV_CONF_STATE" /etc/sv.conf
verify_host_unchanged /etc/sv.conf.bak "$HOST_SV_CONF_BAK_STATE" /etc/sv.conf.bak
verify_host_unchanged /etc/.p6-try-restart-isolation-probe "$HOST_PROBE_STATE" /etc/.p6-try-restart-isolation-probe
echo "ISOLATION OK: host /etc/sv.conf and /etc/sv.conf.bak unchanged after namespace test (pre: sv.conf=$HOST_SV_CONF_STATE sv.conf.bak=$HOST_SV_CONF_BAK_STATE)"

# Static assertions on rendered scripts.
RPOST="$WORK/render/postinst"
if grep -En '(>>?[[:space:]]*/(sys|proc|dev)/|(^|[^[:alnum:]_])(rmmod|insmod)[[:space:]])' "$RPOST" | grep -v '/dev/null' >/dev/null; then
  grep -En '(>>?[[:space:]]*/(sys|proc|dev)/|(^|[^[:alnum:]_])(rmmod|insmod)[[:space:]])' "$RPOST" | grep -v '/dev/null'
  fail "rendered postinst contains forbidden sysfs/EC write or rmmod/insmod"
fi
if grep -En 'modprobe' "$RPOST" >/dev/null; then fail "rendered postinst must not contain modprobe (fresh install only enables + reboot required)"; fi
bad_sys="$(grep -En 'systemctl[[:space:]]+' "$RPOST" | grep -v 'for tool in' | grep -Ev 'systemctl (daemon-reload|is-active --quiet sv\.service|try-restart sv\.service|preset sv\.service|is-enabled --quiet sv\.service|enable sv\.service)' || true)"
if [ -n "$bad_sys" ]; then printf '%s\n' "$bad_sys"; fail "rendered postinst contains a disallowed systemctl action"; fi
if grep -En '\|\|[[:space:]]*(true|:)([[:space:]]|$)' "$RPOST" | grep -Ev 'rm -f -- "\$mode_tmp"' >/dev/null; then fail "rendered postinst silently ignores failures"; fi
for f in "$WORK/rpm-post.sh" "$WORK/sv.install"; do
  if grep -En '(>>?[[:space:]]*/(sys|proc|dev)/|(^|[^[:alnum:]_])(rmmod|insmod)[[:space:]])' "$f" | grep -v '/dev/null' >/dev/null; then
    fail "rendered $f contains forbidden sysfs/EC write or rmmod/insmod"
  fi
  if grep -En 'modprobe' "$f" >/dev/null; then fail "$f must not contain modprobe"; fi
  bad_sys="$(grep -En 'systemctl[[:space:]]+' "$f" | grep -v 'for tool in' | grep -Ev 'systemctl (daemon-reload|stop sv\.service|disable sv\.service|is-active --quiet sv\.service|try-restart sv\.service|preset sv\.service|is-enabled --quiet sv\.service|enable sv\.service)' || true)"
  [ -z "$bad_sys" ] || { printf '%s\n' "$bad_sys"; fail "$f contains a disallowed systemctl action"; }
done
for f in "$RPOST" "$WORK/rpm-post.sh" "$WORK/sv.install"; do
  grep -Fq 'migrate_legacy_mode' "$f" || fail "$f missing legacy mode migration"
  grep -Fq '/etc/sv/mode' "$f" || fail "$f missing /etc/sv/mode path"
  grep -Fq 'mktemp -- /etc/sv/.sv-mode.XXXXXX' "$f" || fail "$f missing unpredictable mode staging"
  grep -Fq 'chown root:root "$msp_tmp"' "$f" || fail "$f missing root:root mode staging chown"
  for bad in 'chown sv:sv-ctl /etc/sv/mode' 'chmod 0664 /etc/sv/mode' 'chown sv:sv-ctl /var/lib/sv/mode' 'chmod 0664 /var/lib/sv/mode'; do
    if grep -Fq "$bad" "$f"; then
      fail "$f grants sv-ctl/0664 mode write: $bad"
    fi
  done
done
echo "P6 TRY-RESTART TESTS: OK"
