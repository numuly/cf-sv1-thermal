#!/usr/bin/env bash
# Offline tests for the Debian fresh-install bootstrap (reboot-only safety
# rewrite): /etc/default/sv AUTO_ENABLE_CLOSED_LOOP parsing boundaries
# (missing file/variable, leading whitespace, export, matching quotes,
# empty/invalid/unknown values, comments/blank/CRLF, trailing spaces/garbage),
# DMI CFSV1* gate, ordinary user sv-ctl membership, first-install
# root-only /etc/sv/mode write + safe legacy /var/lib/sv/mode migration/cleanup,
# preset/enable, and explicit reboot-required output
# WITHOUT any module load, service start/stop, or active/managed polling.
# Module/DKMS failure handling still enables + defers to reboot (rc0);
# upgrade choice preservation (mode/disabled/force-confnew) and non-module
# hard failures are unchanged. Runs in a private mount namespace with tmpfs
# over system paths and fake tools; no real system writes, no real
# modprobe/systemctl/daemon.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() {
  echo "P6 FRESH-INSTALL TESTS: FAIL: $*" >&2
  exit 1
}
[ "$(id -u)" -eq 0 ] || fail "requires root for private mount namespace isolation"
WORK="$(mktemp -d /tmp/p6-fresh.XXXXXX)"
trap 'rm -rf "$WORK"' EXIT HUP INT TERM
bash "$ROOT/packaging/deb/build-deb.sh" --render-dir "$WORK/render" >/dev/null
mkdir -p "$WORK/src"
for f in Makefile panasonic-ec.c panasonic-ec-core.h; do
  cp "$ROOT/kernel/panasonic-ec/$f" "$WORK/src/$f"
done
cp "$ROOT/packaging/dkms/dkms.conf" "$WORK/src/dkms.conf"
cp "$ROOT/packaging/dkms/source.sha256" "$WORK/src/source.sha256"
cp "$ROOT/systemd/config.toml" "$WORK/config.toml"
printf 'fixture-module\n' > "$WORK/fixture-module.ko.zst"
KVER="$(uname -r)"
REAL_CHMOD="$(command -v chmod)"
REAL_CHOWN="$(command -v chown)"
REAL_STAT="$(command -v stat)"
REAL_MKTEMP="$(command -v mktemp)"
REAL_CAT="$(command -v cat)"
REAL_MV="$(command -v mv)"
export WORK KVER REAL_CHMOD REAL_CHOWN REAL_STAT REAL_MKTEMP REAL_CAT REAL_MV

FAKE="$WORK/bin"
FAKE_STATE="$WORK/state"
mkdir -p "$FAKE" "$FAKE_STATE"
export FAKE_STATE
cat > "$WORK/passwd.default" <<'EOF'
root:x:0:0:root:/root:/bin/bash
daemon:x:1:1:daemon:/usr/sbin:/usr/sbin/nologin
sv:x:974:974::/run/sv:/usr/sbin/nologin
sv-hw:x:975:975::/var/lib/sv-hw:/usr/sbin/nologin
syshigh:x:999:999::/home/z:/bin/sh
alice:x:1000:1000:Alice:/home/alice:/bin/bash
bob:x:1001:1001:Bob:/home/bob:/usr/bin/zsh
nologinuser:x:1002:1002::/home/x:/usr/sbin/nologin
falseuser:x:1003:1003::/home/y:/bin/false
highuid:x:70000:70000::/home/w:/bin/bash
EOF

cat > "$FAKE/systemctl" <<'EOF'
#!/bin/sh
echo "systemctl $*" >> "$CALL_LOG"
st="$FAKE_STATE"
case "$1" in
  daemon-reload) exit 0 ;;
  preset)
    [ "${PRESET_FAIL:-0}" = 1 ] && exit 1
    [ "${PRESET_IGNORE:-0}" = 1 ] || echo 1 > "$st/enabled"
    exit 0 ;;
  is-enabled)
    [ -f "$st/enabled" ] && exit 0 || exit 1 ;;
  enable)
    [ "${ENABLE_FAIL:-0}" = 1 ] && exit 1
    echo 1 > "$st/enabled"
    exit 0 ;;
  is-active)
    [ -f "$st/active" ] && exit 0 || exit 3 ;;
  start)
    [ "${START_FAIL:-0}" = 1 ] && exit 1
    echo 1 > "$st/active"
    [ "${START_NOT_ACTIVE:-0}" = 1 ] && rm -f "$st/active"
    mkdir -p /run/sv
    if [ "${START_NOT_MANAGED:-0}" = 1 ]; then
      printf '{"schema_version":1,"phase":"firmware"}\n' > /run/sv/state.json
    else
      printf '{"schema_version":1,"phase":"managed","ownership":"managed"}\n' > /run/sv/state.json
    fi
    exit 0 ;;
  stop)
    [ "${STOP_FAIL:-0}" = 1 ] && exit 1
    rm -f "$st/active"
    exit 0 ;;
  disable)
    [ "${DISABLE_FAIL:-0}" = 1 ] && exit 1
    exit 0 ;;
  try-restart)
    [ "${TRY_RESTART_FAIL:-0}" = 1 ] && exit 1
    exit 0 ;;
  *) exit 99 ;;
esac
EOF
cat > "$FAKE/dkms" <<'EOF'
#!/bin/sh
echo "dkms $*" >> "$CALL_LOG"
st="$FAKE_STATE"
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
    if [ -n "$kver" ]; then
      if [ -f "$st/installed" ]; then echo "$pkg/$ver, $kver, x86_64: installed"
      elif [ -f "$st/built" ]; then echo "$pkg/$ver, $kver, x86_64: built"
      fi
    elif [ -n "$ver" ] && [ -d "/var/lib/dkms/$pkg/$ver" ]; then
      echo "$pkg/$ver, $kver, x86_64: installed"
    elif [ -z "$ver" ]; then
      for d in "/var/lib/dkms/$pkg"/*; do
        [ -d "$d" ] || continue
        n=${d##*/}
        case "$n" in kernel-*) continue ;; esac
        echo "$pkg/$n, $kver, x86_64: installed"
      done
    fi
    exit 0 ;;
  add)
    [ "${DKMS_FAIL:-}" = "add" ] && exit 1
    shift; pkg=""; ver=""
    while [ "$#" -gt 0 ]; do
      case "$1" in -m) shift; pkg=$1 ;; -v) shift; ver=$1 ;; esac
      shift
    done
    mkdir -p "/var/lib/dkms/$pkg/$ver"
    exit 0 ;;
  build)
    [ "${DKMS_FAIL:-}" = "build" ] && exit 1
    : > "$st/built"
    exit 0 ;;
  install)
    [ "${DKMS_FAIL:-}" = "install" ] && exit 1
    : > "$st/installed"
    exit 0 ;;
  remove) exit 0 ;;
  *) exit 0 ;;
esac
EOF
cat > "$FAKE/modinfo" <<'EOF'
#!/bin/sh
echo "modinfo $*" >> "$CALL_LOG"
field=""
while [ "$#" -gt 0 ]; do
  case "$1" in -F) shift; field=$1 ;; esac
  shift
done
if [ -n "${MODINFO_FAIL:-}" ]; then
  case ",${MODINFO_FAIL}," in *",all,"*|*",$field,"*) exit 1 ;; esac
fi
case "$field" in
  filename) printf '%s\n' "${MODINFO_FILE:-/lib/modules/$KVER/updates/dkms/panasonic-ec.ko.zst}" ;;
  srcversion) printf '%s\n' "${MODINFO_SRC-DISKSRC}" ;;
  name) printf '%s\n' "${MODINFO_NAME-panasonic_ec}" ;;
  vermagic) printf '%s\n' "${MODINFO_VERMAGIC-${KVER} SMP mod_unload}" ;;
  *) echo "" ;;
esac
exit 0
EOF
cat > "$FAKE/modprobe" <<'EOF'
#!/bin/sh
echo "modprobe $*" >> "$CALL_LOG"
[ "${MODPROBE_FAIL:-0}" = 1 ] && exit 1
[ "${MODPROBE_NO_LOAD:-0}" = 1 ] && exit 0
mkdir -p /sys/module/panasonic_ec
printf '7B7E06B9BE1E882C9734FB3\n' > /sys/module/panasonic_ec/srcversion
exit 0
EOF
cat > "$FAKE/getent" <<'EOF'
#!/bin/sh
echo "getent $*" >> "$CALL_LOG"
st="$FAKE_STATE"
if [ "$1" = "group" ] && [ -n "${2:-}" ]; then
  case "$2" in
    sv-ctl)
      printf 'sv-ctl:x:973:%s\n' "$(cat "$st/group_members" 2>/dev/null)"
      exit 0 ;;
    sv) echo "sv:x:974:"; exit 0 ;;
  esac
  exit 2
fi
if [ "$1" = "passwd" ] && [ -z "${2:-}" ]; then
  cat "$st/passwd"
  exit 0
fi
exit 2
EOF
cat > "$FAKE/usermod" <<'EOF'
#!/bin/sh
echo "usermod $*" >> "$CALL_LOG"
user=""
for a in "$@"; do user=$a; done
if [ "${USERMOD_FAIL:-}" = "$user" ]; then exit 1; fi
members="$(cat "$FAKE_STATE/group_members" 2>/dev/null || true)"
case ",$members," in
  *",$user,"*) ;;
  *) if [ -z "$members" ]; then printf '%s' "$user" > "$FAKE_STATE/group_members"; else printf '%s,%s' "$members" "$user" > "$FAKE_STATE/group_members"; fi ;;
esac
exit 0
EOF
cat > "$FAKE/adduser" <<'EOF'
#!/bin/sh
echo "adduser $*" >> "$CALL_LOG"
user=$1
members="$(cat "$FAKE_STATE/group_members" 2>/dev/null || true)"
case ",$members," in
  *",$user,"*) ;;
  *) if [ -z "$members" ]; then printf '%s' "$user" > "$FAKE_STATE/group_members"; else printf '%s,%s' "$members" "$user" > "$FAKE_STATE/group_members"; fi ;;
esac
exit 0
EOF
cat > "$FAKE/chown" <<'EOF'
#!/bin/sh
echo "chown $*" >> "$CALL_LOG"
if [ "${CHOWN_FAIL_MODE:-0}" = 1 ]; then
  case "$*" in *"/etc/sv/.sv-mode."*|*"/etc/sv/mode"*|*"/var/lib/sv/mode"*|*"/var/lib/.sv-mode-quarantine."*) exit 1 ;; esac
fi
if [ "${CHOWN_FAIL_STAGE:-0}" = 1 ]; then
  case "$*" in *"/etc/sv/.sv-mode."*) exit 1 ;; esac
fi
if [ "${CHOWN_FAIL_QUARANTINE:-0}" = 1 ]; then
  case "$*" in *"/var/lib/.sv-mode-quarantine."*) exit 1 ;; esac
fi
exit 0
EOF
cat > "$FAKE/chmod" <<EOF
#!/bin/sh
echo "chmod \$*" >> "\$CALL_LOG"
if [ "\${CHMOD_FAIL_MODE:-0}" = 1 ]; then
  case "\$*" in *"/etc/sv/.sv-mode."*|*"/etc/sv/mode"*|*"/var/lib/sv/mode"*|*"/var/lib/.sv-mode-quarantine."*) exit 1 ;; esac
fi
if [ "\${CHMOD_FAIL_STAGE:-0}" = 1 ]; then
  case "\$*" in *"/etc/sv/.sv-mode."*) exit 1 ;; esac
fi
if [ "\${CHMOD_FAIL_QUARANTINE:-0}" = 1 ]; then
  case "\$*" in *"/var/lib/.sv-mode-quarantine."*) exit 1 ;; esac
fi
exec "$REAL_CHMOD" "\$@"
EOF
cat > "$FAKE/mktemp" <<EOF
#!/bin/sh
echo "mktemp \$*" >> "\$CALL_LOG"
if [ "\${MKTEMP_FAIL_MODE:-0}" = 1 ]; then
  case "\$*" in *".sv-mode."*) exit 1 ;; esac
fi
if [ "\${MKTEMP_FAIL_QUARANTINE:-0}" = 1 ]; then
  case "\$*" in *".sv-mode-quarantine."*) exit 1 ;; esac
fi
exec "$REAL_MKTEMP" "\$@"
EOF
cat > "$FAKE/stat" <<EOF
#!/bin/sh
if [ -n "\${CALL_LOG:-}" ]; then echo "stat \$*" >> "\$CALL_LOG"; fi
exec "$REAL_STAT" "\$@"
EOF
cat > "$FAKE/cat" <<EOF
#!/bin/sh
if [ -n "\${CALL_LOG:-}" ]; then echo "cat \$*" >> "\$CALL_LOG"; fi
exec "$REAL_CAT" "\$@"
EOF
cat > "$FAKE/mv" <<EOF
#!/bin/sh
if [ -n "\${CALL_LOG:-}" ]; then echo "mv \$*" >> "\$CALL_LOG"; fi
last=""
for a in "\$@"; do last=\$a; done
case "\$*" in
  *".sv-mode-quarantine."*"/var/lib/sv/mode"*)
    if [ "\${MV_BLOCK_RESTORE:-0}" = 1 ] && [ "\$last" = "/var/lib/sv/mode" ]; then
      printf 'attacker\n' > /var/lib/sv/mode
      exit 1
    fi
    if [ "\${MV_FAIL_QUARANTINE_RESTORE:-0}" = 1 ]; then exit 1; fi
    ;;
  *"/var/lib/sv/mode"*".sv-mode-quarantine."*)
    if [ "\${MV_FAIL_LEGACY_MOVE:-0}" = 1 ]; then exit 1; fi
    ;;
esac
exec "$REAL_MV" "\$@"
EOF
cat > "$FAKE/sleep" <<'EOF'
#!/bin/sh
echo "sleep $*" >> "$CALL_LOG"
exit 0
EOF
for t in systemd-sysusers systemd-tmpfiles depmod udevadm; do
  cat > "$FAKE/$t" <<EOF
#!/bin/sh
echo "$t \$*" >> "\$CALL_LOG"
exit 0
EOF
done
cat > "$FAKE/systemd-tmpfiles" <<'EOF'
#!/bin/sh
echo "systemd-tmpfiles $*" >> "$CALL_LOG"
[ "${TMPFILES_FAIL:-0}" = 1 ] && exit 1
exit 0
EOF
for t in rmmod insmod; do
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
RENDER="$1"; KVER="$2"; FAKE="$3"; WORK="$4"; FAKE_STATE="$5"; REAL_CHMOD="$6"; REAL_CHOWN="$7"; REAL_STAT="$8"
export WORK KVER FAKE FAKE_STATE REAL_CHMOD REAL_CHOWN REAL_STAT
export PATH="$FAKE:/usr/bin:/bin"
mount --make-rprivate /
for d in /sys /lib/modules /usr/src /var/lib /run /etc; do
  mount -t tmpfs -o mode=0755 tmpfs "$d"
done
fail() { echo "DRIVER FAIL: $*" >&2; exit 1; }
count_log() { local c; c="$(grep -c -- "$2" "$1" || true)"; echo "${c:-0}"; }
assert_no_trap() { # name log: no module load/unload/insert anywhere
  local name=$1 log=$2
  if grep -E 'TRAP-|(^| |=)(rmmod|insmod|modprobe)( |$)' "$log" >/dev/null; then cat "$log"; fail "$name executed forbidden module command"; fi
}
reset_env() { # dmi auto(maybe nofile or raw:...) mode_content(absent|text) [pre_active=0]
  local dmi="$1" auto="$2" mode_content="$3" pre_active="${4:-0}"
  rm -rf /sys/module /sys/class /lib/modules/* /usr/src/* /var/lib/* /var/lib/.[!.]* /run/* /etc/* 2>/dev/null || true
  "$REAL_CHOWN" 0:0 /var/lib
  "$REAL_CHMOD" 0755 /var/lib
  mkdir -p /etc/default /etc/sv /var/lib/dkms /var/lib/sv /run/sv /usr/src
  "$REAL_CHOWN" 0:0 /etc/sv
  "$REAL_CHMOD" 0755 /etc/sv
  if [ "$dmi" != "-" ]; then
    mkdir -p /sys/class/dmi/id
    printf '%s\n' "$dmi" > /sys/class/dmi/id/product_name
  fi
  if [ "$auto" != "nofile" ]; then
    case "$auto" in
      raw:*) printf '%b' "${auto#raw:}" > /etc/default/sv ;;
      *) { echo "# test default"; echo "AUTO_ENABLE_CLOSED_LOOP=$auto"; } > /etc/default/sv ;;
    esac
  fi
  cp "$WORK/config.toml" /etc/sv/config.toml
  "$REAL_CHOWN" 0:0 /etc/sv/config.toml
  "$REAL_CHMOD" 0644 /etc/sv/config.toml
  "$REAL_CHOWN" 0:0 /var/lib/sv
  "$REAL_CHMOD" 2775 /var/lib/sv
  mkdir -p "/lib/modules/$KVER/build" "/lib/modules/$KVER/updates/dkms"
  printf '# mock\n' > "/lib/modules/$KVER/build/Makefile"
  cp "$WORK/fixture-module.ko.zst" "/lib/modules/$KVER/updates/dkms/panasonic-ec.ko.zst"
  mkdir -p /usr/src/panasonic-ec-2.1.4
  cp "$WORK/src/Makefile" "$WORK/src/panasonic-ec.c" "$WORK/src/panasonic-ec-core.h" \
     "$WORK/src/dkms.conf" "$WORK/src/source.sha256" /usr/src/panasonic-ec-2.1.4/
  if [ "$mode_content" != "absent" ]; then
    printf '%s\n' "$mode_content" > /etc/sv/mode
    "$REAL_CHOWN" 0:0 /etc/sv/mode
    "$REAL_CHMOD" 0644 /etc/sv/mode
  fi
  rm -f "$FAKE_STATE"/* 2>/dev/null || true
  cp "$WORK/passwd.default" "$FAKE_STATE/passwd"
  : > "$FAKE_STATE/group_members"
  if [ "$pre_active" = 1 ]; then echo 1 > "$FAKE_STATE/active"; fi
  rm -rf /sys/module/panasonic_ec
}
legacy_write() { # raw_printf_content owner mode
  printf '%b' "$1" > /var/lib/sv/mode
  "$REAL_CHOWN" "$2" /var/lib/sv/mode
  "$REAL_CHMOD" "$3" /var/lib/sv/mode
}
run_postinst() { # name expected rc mode(fresh|upgrade) ENV...
  local name=$1 expected=$2 mode=$3; shift 3
  local log="$WORK/calls-$name.log"
  : > "$log"
  local rc=0 out
  if [ "$mode" = upgrade ]; then
    if out="$(env CALL_LOG="$log" "$@" sh "$RENDER/postinst" configure 0.2.0-4 2>&1)"; then rc=0; else rc=$?; fi
  else
    if out="$(env CALL_LOG="$log" "$@" sh "$RENDER/postinst" configure 2>&1)"; then rc=0; else rc=$?; fi
  fi
  printf '%s\n' "$out" > "$WORK/out-$name.log"
  if [ "$rc" != "$expected" ]; then echo "$out"; fail "$name rc=$rc expected $expected"; fi
  LAST_NAME=$name; LAST_LOG=$log; LAST_OUT="$WORK/out-$name.log"
  assert_no_trap "$name" "$log"
  if grep -Eq '^(stat|cat) .*/var/lib/sv/mode( |$)' "$log"; then
    grep -E '^(stat|cat) .*/var/lib/sv/mode( |$)' "$log" >&2
    fail "$name inspected/read legacy /var/lib/sv/mode before quarantining"
  fi
  local allow_q=0 a
  for a in "$@"; do
    if [ "$a" = "ALLOW_QUARANTINE_RESIDUE=1" ]; then allow_q=1; fi
  done
  if [ "$allow_q" = 0 ]; then
    no_quarantine_residue "$name"
  fi
}
out_has() { grep -Fq -- "$1" "$LAST_OUT" || { cat "$LAST_OUT"; fail "$LAST_NAME missing output: $1"; }; }
out_lacks() { if grep -Fq -- "$1" "$LAST_OUT"; then cat "$LAST_OUT"; fail "$LAST_NAME unexpected output: $1"; fi; }
log_has() { grep -Fq -- "$1" "$LAST_LOG" || { cat "$LAST_LOG"; fail "$LAST_NAME missing call: $1"; }; }
log_lacks() { if grep -Fq -- "$1" "$LAST_LOG"; then cat "$LAST_LOG"; fail "$LAST_NAME unexpected call: $1"; fi; }
log_count() { count_log "$LAST_LOG" "$1"; }
non_try_calls_forbidden() {
  if [ "$(log_count 'systemctl try-restart')" != 0 ]; then cat "$LAST_LOG"; fail "$LAST_NAME called try-restart on fresh install"; fi
}
fresh_no_start_or_poll() {
  log_lacks 'modprobe'
  log_lacks 'systemctl start'
  log_lacks 'systemctl stop'
  log_lacks 'systemctl disable'
  log_lacks 'systemctl is-active'
  log_lacks 'sleep '
  [ ! -f "$FAKE_STATE/active" ] || fail "$LAST_NAME must not mark service active"
  [ ! -f /run/sv/state.json ] || fail "$LAST_NAME must not create/inspect managed state"
  out_lacks 'started sv.service (closed loop managed'
  out_lacks 'phase":"managed'
}
mode_content() { cat /etc/sv/mode; }
mode_mode() { "$REAL_STAT" -c '%a' /etc/sv/mode; }
mode_owner() { "$REAL_STAT" -c '%u:%g' /etc/sv/mode; }
no_mode_temp() {
  local leftovers
  leftovers="$(find /etc/sv -maxdepth 1 -name '.sv-mode.*' -print 2>/dev/null || true)"
  [ -z "$leftovers" ] || fail "$1 left mode temp files: $leftovers"
}
no_quarantine_residue() { # name
  local leftovers
  leftovers="$(find /var/lib -maxdepth 1 -name '.sv-mode-quarantine.*' -print 2>/dev/null || true)"
  [ -z "$leftovers" ] || fail "$1 left quarantine residue: $leftovers"
}
assert_new_mode() { # name content
  [ -f /etc/sv/mode ] && [ ! -L /etc/sv/mode ] || fail "$1 missing regular /etc/sv/mode"
  [ "$(mode_content)" = "$2" ] || fail "$1 /etc/sv/mode content: $(mode_content)"
  [ "$(mode_mode)" = "644" ] || fail "$1 /etc/sv/mode mode: $(mode_mode)"
  [ "$(mode_owner)" = "0:0" ] || fail "$1 /etc/sv/mode owner: $(mode_owner)"
  no_mode_temp "$1"
}
assert_no_new_mode() { # name
  [ ! -e /etc/sv/mode ] && [ ! -L /etc/sv/mode ] || fail "$1 unexpectedly wrote /etc/sv/mode"
  no_mode_temp "$1"
}
assert_legacy_absent() { # name
  [ ! -e /var/lib/sv/mode ] && [ ! -L /var/lib/sv/mode ] || fail "$1 left legacy /var/lib/sv/mode"
}

# ============ fresh install: supported hardware + auto=yes ============
reset_env "CFSV1-2" yes absent
run_postinst fresh-success 0 fresh
out_has 'fresh install complete: sv.service enabled; reboot required'
out_has 'panasonic_ec will load via modules-load.d and sv.service will start after reboot (not started now)'
out_has 'add desktop user(s) to group sv-ctl'
log_lacks 'usermod -aG sv-ctl alice'
log_lacks 'usermod -aG sv-ctl bob'
log_lacks 'adduser alice sv-ctl'
log_lacks 'adduser bob sv-ctl'
[ "$(cat "$FAKE_STATE/group_members")" = "" ] || fail "group members unexpected: $(cat "$FAKE_STATE/group_members")"
assert_new_mode fresh-success sv
assert_legacy_absent fresh-success
[ "$("$REAL_STAT" -c '%a %u:%g' /etc/sv)" = "755 0:0" ] || fail "fresh-success changed /etc/sv"
# root-only staging in /etc/sv; never chown/chmod mode to sv-ctl/0664 or write legacy
log_has 'chown root:root /etc/sv/.sv-mode.'
log_has 'chmod 0600 -- /etc/sv/.sv-mode.'
log_has 'chmod 0644 -- /etc/sv/.sv-mode.'
log_lacks 'chown sv:sv-ctl /etc/sv/mode'
log_lacks 'chmod 0664 /etc/sv/mode'
log_lacks 'chown sv:sv-ctl /var/lib/sv/mode'
log_lacks 'chmod 0664 /var/lib/sv/mode'
log_has 'systemctl daemon-reload'
log_has 'systemctl preset sv.service'
log_lacks 'systemctl enable sv.service'
fresh_no_start_or_poll
non_try_calls_forbidden
[ -f "$FAKE_STATE/enabled" ] || fail "fresh-success service not enabled"
[ ! -f "$FAKE_STATE/active" ] || fail "fresh-success service must not be started"
echo "PASS fresh-success"

# stop/disable failure injection: fresh install never calls stop/disable and
# remains rc0 with the same reboot-required/enabled output.
reset_env "CFSV1-2" yes absent
run_postinst fresh-stop-disable-fail-env 0 fresh "STOP_FAIL=1" "DISABLE_FAIL=1"
out_has 'fresh install complete: sv.service enabled; reboot required'
log_lacks 'systemctl stop'
log_lacks 'systemctl disable'
fresh_no_start_or_poll
non_try_calls_forbidden
[ -f "$FAKE_STATE/enabled" ] || fail "fresh-stop-disable-fail-env should still enable"
[ "$(mode_content)" = "sv" ] || fail "fresh-stop-disable-fail-env changed mode"
echo "PASS fresh-stop-disable-fail-env"

# repeat first-install call: idempotent, keeps mode, no duplicate user add
run_postinst fresh-repeat 0 fresh
out_has 'keeping existing mode intent'
out_has 'fresh install complete: sv.service enabled; reboot required'
log_lacks 'usermod -aG sv-ctl'
log_has 'systemctl preset sv.service'
fresh_no_start_or_poll
assert_new_mode fresh-repeat sv
non_try_calls_forbidden
echo "PASS fresh-repeat"

# ============ module/DKMS failures: enable + defer to reboot + rc0 ============
reset_env "CFSV1-2" yes absent
rm -rf "/lib/modules/$KVER/build"
run_postinst fresh-headers-missing 0 fresh
out_has 'kernel headers/build tree missing'
out_has 'kernel module not confirmed ready during install'
out_has 'reboot required'
out_has 'fresh install complete: sv.service enabled; reboot required'
fresh_no_start_or_poll
log_has 'systemctl preset sv.service'
assert_new_mode fresh-headers-missing sv
[ -f "$FAKE_STATE/enabled" ] || fail "headers-missing should still enable"
non_try_calls_forbidden
echo "PASS fresh-headers-missing"

for failmode in add build install; do
  reset_env "CFSV1-2" yes absent
  run_postinst "fresh-dkms-$failmode-fail" 0 fresh "DKMS_FAIL=$failmode"
  out_has 'DKMS add/build/install failed'
  out_has 'reboot required'
  fresh_no_start_or_poll
  [ -f "$FAKE_STATE/enabled" ] || fail "dkms-$failmode-fail should still enable"
  non_try_calls_forbidden
  echo "PASS fresh-dkms-$failmode-fail"
done

reset_env "CFSV1-2" yes absent
run_postinst fresh-modinfo-file-missing 0 fresh "MODINFO_FILE=$WORK/no-such-module.ko.zst"
out_has 'on-disk module file not confirmed'
out_has 'reboot required'
fresh_no_start_or_poll
[ -f "$FAKE_STATE/enabled" ] || fail "modinfo-missing should still enable"
non_try_calls_forbidden
echo "PASS fresh-modinfo-file-missing"

# preloaded module present: still never start/hot-operate; require reboot
reset_env "CFSV1-2" yes absent
mkdir -p /sys/module/panasonic_ec
printf '7B7E06B9BE1E882C9734FB3\n' > /sys/module/panasonic_ec/srcversion
run_postinst fresh-module-preloaded 0 fresh
out_has 'fresh install complete: sv.service enabled; reboot required'
fresh_no_start_or_poll
[ -f "$FAKE_STATE/enabled" ] || fail "preloaded module case should enable"
non_try_calls_forbidden
echo "PASS fresh-module-preloaded"

reset_env "CFSV1-2" yes absent
run_postinst fresh-preset-enable-fail 0 fresh "PRESET_FAIL=1" "ENABLE_FAIL=1"
out_has 'systemctl preset sv.service failed'
out_has 'systemctl enable sv.service failed'
out_has 'enabled_ok=0'
out_has 'reboot required'
out_lacks 'fresh install complete: sv.service enabled'
fresh_no_start_or_poll
[ ! -f "$FAKE_STATE/enabled" ] || fail "enable failure must not claim enabled"
non_try_calls_forbidden
echo "PASS fresh-preset-enable-fail"

reset_env "CFSV1-2" yes absent
run_postinst fresh-preset-noop-enable-fallback 0 fresh "PRESET_IGNORE=1"
log_has 'systemctl preset sv.service'
log_has 'systemctl enable sv.service'
out_has 'fresh install complete: sv.service enabled; reboot required'
[ -f "$FAKE_STATE/enabled" ] || fail "enable fallback not applied"
fresh_no_start_or_poll
non_try_calls_forbidden
echo "PASS fresh-preset-noop-enable-fallback"

# ============ /etc/default/sv parsing boundaries ============
assert_dormant() {
  [ ! -e /etc/sv/mode ] && [ ! -L /etc/sv/mode ] || fail "$LAST_NAME must not write /etc/sv/mode"
  [ ! -e /var/lib/sv/mode ] && [ ! -L /var/lib/sv/mode ] || fail "$LAST_NAME must not write /var/lib/sv/mode"
  log_lacks 'systemctl preset sv.service'
  log_lacks 'systemctl enable sv.service'
  log_lacks 'systemctl start'
  log_lacks 'systemctl stop'
  log_lacks 'systemctl is-active'
  log_lacks 'modprobe'
  log_lacks 'sleep '
  [ ! -f "$FAKE_STATE/enabled" ] || fail "$LAST_NAME must not enable service"
  [ ! -f "$FAKE_STATE/active" ] || fail "$LAST_NAME must not activate service"
  non_try_calls_forbidden
}
assert_fresh_yes() {
  assert_new_mode "$LAST_NAME" sv
  assert_legacy_absent "$LAST_NAME"
  [ -f "$FAKE_STATE/enabled" ] || fail "$LAST_NAME should enable for yes"
  [ -f "$FAKE_STATE/active" ] && fail "$LAST_NAME must not start service"
  out_has 'fresh install complete: sv.service enabled; reboot required'
  fresh_no_start_or_poll
  non_try_calls_forbidden
}
assert_invalid_dormant() {
  out_has 'invalid/empty AUTO_ENABLE_CLOSED_LOOP value'
  out_has 'closed loop left dormant'
  assert_dormant
}
reset_env "OtherModel-1" yes absent
run_postinst fresh-dmi-unsupported 0 fresh
out_has 'unsupported hardware (OtherModel-1); closed loop left dormant'
assert_dormant
echo "PASS fresh-dmi-unsupported"

reset_env "-" yes absent
run_postinst fresh-dmi-absent 0 fresh
out_has 'unsupported hardware (unknown); closed loop left dormant'
assert_dormant
echo "PASS fresh-dmi-absent"

reset_env "CFSV1-2" no absent
run_postinst fresh-auto-no 0 fresh
out_has 'AUTO_ENABLE_CLOSED_LOOP=no in /etc/default/sv; closed loop left dormant'
assert_dormant
echo "PASS defaults-no"

reset_env "CFSV1-2" maybe absent
run_postinst fresh-auto-maybe 0 fresh
assert_invalid_dormant
echo "PASS defaults-invalid"

reset_env "CFSV1-2" 'raw:AUTO_ENABLE_CLOSED_LOOP=""\r\n' absent
run_postinst defaults-empty-double 0 fresh
assert_invalid_dormant
echo "PASS defaults-empty-double"

reset_env "CFSV1-2" "raw:AUTO_ENABLE_CLOSED_LOOP=''\r\n" absent
run_postinst defaults-empty-single 0 fresh
assert_invalid_dormant
echo "PASS defaults-empty-single"

reset_env "CFSV1-2" 'raw:AUTO_ENABLE_CLOSED_LOOP=\r\n' absent
run_postinst defaults-empty-bare 0 fresh
assert_invalid_dormant
echo "PASS defaults-empty-bare"

reset_env "CFSV1-2" 'raw:AUTO_ENABLE_CLOSED_LOOP="yes"\r\n' absent
run_postinst defaults-quoted-yes 0 fresh
assert_fresh_yes
echo "PASS defaults-quoted-yes"

reset_env "CFSV1-2" "raw:AUTO_ENABLE_CLOSED_LOOP='yes'\n" absent
run_postinst defaults-singlequoted-yes 0 fresh
assert_fresh_yes
echo "PASS defaults-singlequoted-yes"

reset_env "CFSV1-2" 'raw:AUTO_ENABLE_CLOSED_LOOP="no"\n' absent
run_postinst fresh-auto-quoted-no 0 fresh
out_has 'AUTO_ENABLE_CLOSED_LOOP=no in /etc/default/sv; closed loop left dormant'
assert_dormant
echo "PASS defaults-quoted-no"

reset_env "CFSV1-2" 'raw:   AUTO_ENABLE_CLOSED_LOOP=yes\n' absent
run_postinst defaults-leading-space 0 fresh
assert_fresh_yes
echo "PASS defaults-leading-space"

reset_env "CFSV1-2" 'raw:export AUTO_ENABLE_CLOSED_LOOP=yes\n' absent
run_postinst defaults-export-yes 0 fresh
assert_fresh_yes
echo "PASS defaults-export-yes"

reset_env "CFSV1-2" 'raw:  export   AUTO_ENABLE_CLOSED_LOOP = yes  \r\n' absent
run_postinst defaults-export-spaces-crlf 0 fresh
assert_fresh_yes
echo "PASS defaults-export-spaces-crlf"

reset_env "CFSV1-2" 'raw:# comment line\n\n   # indented comment\nAUTO_ENABLE_CLOSED_LOOP=yes\n' absent
run_postinst defaults-comments-blank 0 fresh
assert_fresh_yes
echo "PASS defaults-comments-blank"

reset_env "CFSV1-2" nofile absent
run_postinst fresh-auto-missing-file 0 fresh
assert_fresh_yes
echo "PASS defaults-missing-file"

reset_env "CFSV1-2" 'raw:# comment only; variable absent\nOTHER=1\n' absent
run_postinst defaults-missing-variable 0 fresh
assert_fresh_yes
echo "PASS defaults-missing-variable"

reset_env "CFSV1-2" 'raw:AUTO_ENABLE_CLOSED_LOOP=yes # trailing comment\n' absent
run_postinst defaults-trailing-garbage 0 fresh
assert_invalid_dormant
echo "PASS defaults-trailing-garbage"

reset_env "CFSV1-2" 'raw:AUTO_ENABLE_CLOSED_LOOP=yesfoo\n' absent
run_postinst defaults-unknown-value 0 fresh
assert_invalid_dormant
echo "PASS defaults-unknown-value"

reset_env "CFSV1-2" 'raw:AUTO_ENABLE_CLOSED_LOOP="yes\n' absent
run_postinst defaults-unmatched-quote 0 fresh
assert_invalid_dormant
echo "PASS defaults-unmatched-quote"

# existing mode marker is never overwritten; preset/enable still done
reset_env "CFSV1-2" yes "auto"
run_postinst fresh-mode-exists 0 fresh
[ "$(mode_content)" = "auto" ] || fail "existing mode marker overwritten"
[ "$(mode_mode)" = "644" ] || fail "existing mode marker mode changed"
[ "$(mode_owner)" = "0:0" ] || fail "existing mode marker owner changed"
out_has '/etc/sv/mode already exists; keeping existing mode intent'
out_has 'fresh install complete: sv.service enabled; reboot required'
fresh_no_start_or_poll
echo "PASS fresh-mode-exists"

# ============ opt-in sv-ctl: no automatic user-group modification ============
reset_env "CFSV1-2" yes absent
run_postinst fresh-no-auto-svctl 0 fresh "USERMOD_FAIL=bob"
out_has 'add desktop user(s) to group sv-ctl'
log_lacks 'usermod -aG sv-ctl alice'
log_lacks 'usermod -aG sv-ctl bob'
log_lacks 'adduser alice sv-ctl'
[ "$(cat "$FAKE_STATE/group_members")" = "" ] || fail "sv-ctl must not be auto-granted: $(cat "$FAKE_STATE/group_members")"
out_has 'fresh install complete: sv.service enabled; reboot required'
fresh_no_start_or_poll
echo "PASS fresh-no-auto-svctl"

# ============ non-module hard failure still fails the package configure ============
reset_env "CFSV1-2" yes absent
run_postinst fresh-tmpfiles-hard-fail 1 fresh "TMPFILES_FAIL=1"
out_has 'systemd-tmpfiles failed'
assert_no_new_mode fresh-tmpfiles-hard-fail
assert_legacy_absent fresh-tmpfiles-hard-fail
out_lacks 'fresh install complete'
echo "PASS fresh-tmpfiles-hard-fail"

# ============ mode write/chown/chmod failures: visible, enable still done, no start ============
reset_env "CFSV1-2" yes absent
mkdir -p /etc/sv/mode
run_postinst fresh-mode-nonregular 0 fresh
[ -d /etc/sv/mode ] || fail "mode dir replaced"
out_has '/etc/sv/mode exists but is not a regular file'
out_has 'mode_ok=0 enabled_ok=1'
out_has 'reboot required'
fresh_no_start_or_poll
non_try_calls_forbidden
[ -f "$FAKE_STATE/enabled" ] || fail "mode-nonregular should still enable"
assert_legacy_absent fresh-mode-nonregular
no_mode_temp fresh-mode-nonregular
echo "PASS fresh-mode-nonregular"

reset_env "CFSV1-2" yes absent
cfg_before="$(cat /etc/sv/config.toml)"
ln -s /etc/sv/config.toml /etc/sv/mode
run_postinst fresh-mode-symlink 0 fresh
[ -L /etc/sv/mode ] || fail "mode symlink replaced"
[ "$(cat /etc/sv/config.toml)" = "$cfg_before" ] || fail "mode symlink victim modified"
out_has '/etc/sv/mode exists but is not a regular file'
out_has 'mode_ok=0 enabled_ok=1'
out_has 'reboot required'
fresh_no_start_or_poll
non_try_calls_forbidden
[ -f "$FAKE_STATE/enabled" ] || fail "mode-symlink should still enable"
assert_legacy_absent fresh-mode-symlink
no_mode_temp fresh-mode-symlink
echo "PASS fresh-mode-symlink"

reset_env "CFSV1-2" yes absent
run_postinst fresh-mode-chown-fail 0 fresh "CHOWN_FAIL_MODE=1"
out_has 'mode_ok=0 enabled_ok=1'
out_has 'reboot required'
fresh_no_start_or_poll
non_try_calls_forbidden
assert_no_new_mode fresh-mode-chown-fail
assert_legacy_absent fresh-mode-chown-fail
[ -f "$FAKE_STATE/enabled" ] || fail "mode-chown-fail should still enable"
echo "PASS fresh-mode-chown-fail"

reset_env "CFSV1-2" yes absent
run_postinst fresh-mode-chmod-fail 0 fresh "CHMOD_FAIL_MODE=1"
out_has 'mode_ok=0 enabled_ok=1'
out_has 'reboot required'
fresh_no_start_or_poll
non_try_calls_forbidden
assert_no_new_mode fresh-mode-chmod-fail
assert_legacy_absent fresh-mode-chmod-fail
echo "PASS fresh-mode-chmod-fail"

reset_env "CFSV1-2" yes absent
run_postinst fresh-mode-mktemp-fail 0 fresh "MKTEMP_FAIL_MODE=1"
out_has 'cannot create temporary mode intent file in /etc/sv'
out_has 'mode_ok=0 enabled_ok=1'
out_has 'reboot required'
fresh_no_start_or_poll
non_try_calls_forbidden
assert_no_new_mode fresh-mode-mktemp-fail
assert_legacy_absent fresh-mode-mktemp-fail
echo "PASS fresh-mode-mktemp-fail"

reset_env "CFSV1-2" yes absent
"$REAL_CHMOD" 0777 /etc/sv
run_postinst fresh-mode-dir-noncompliant 0 fresh
out_has '/etc/sv is not a root-owned non-symlink directory with group/other write disabled'
out_has 'mode_ok=0 enabled_ok=1'
assert_no_new_mode fresh-mode-dir-noncompliant
assert_legacy_absent fresh-mode-dir-noncompliant
"$REAL_CHMOD" 0755 /etc/sv
echo "PASS fresh-mode-dir-noncompliant"

# ============ upgrade path: never writes mode / never preset-enable-start ============
setup_upgrade_fixture() { # enabled(0|1) active(0|1) mode_content loaded_src
  reset_env "CFSV1-2" yes "$3" "$2"
  if [ "$1" = 1 ]; then echo 1 > "$FAKE_STATE/enabled"; else rm -f "$FAKE_STATE/enabled"; fi
  mkdir -p /sys/module/panasonic_ec
  printf '%s\n' "$4" > /sys/module/panasonic_ec/srcversion
  mkdir -p "/var/lib/dkms/panasonic-ec/2.1.4/$KVER/x86_64/module"
  cp "$WORK/fixture-module.ko.zst" "/var/lib/dkms/panasonic-ec/2.1.4/$KVER/x86_64/module/panasonic-ec.ko.zst"
}
assert_upgrade_no_enable_start() {
  log_lacks 'systemctl preset sv.service'
  log_lacks 'systemctl enable sv.service'
  log_lacks 'systemctl start'
  log_lacks 'systemctl stop'
  log_lacks 'modprobe'
}

# disabled service stays disabled even though /etc/default/sv says yes (as after --force-confnew)
setup_upgrade_fixture 0 0 "sv" "DISKSRC"
run_postinst upgrade-disabled-forceconfnew 0 upgrade MODINFO_SRC=DISKSRC
assert_upgrade_no_enable_start
[ "$(mode_content)" = "sv" ] || fail "upgrade-disabled changed mode"
[ ! -f "$FAKE_STATE/enabled" ] || fail "upgrade-disabled force-confnew auto-enabled service"
[ ! -f "$FAKE_STATE/active" ] || fail "upgrade-disabled started service"
out_has 'not active; skipping upgrade try-restart'
[ "$(log_count 'systemctl try-restart sv.service')" = 0 ] || fail "inactive upgrade must not try-restart"
echo "PASS upgrade-disabled-forceconfnew"

# upgrade with existing mode marker absent: still never writes the marker
setup_upgrade_fixture 1 1 "absent" "DISKSRC"
run_postinst upgrade-mode-absent 0 upgrade MODINFO_SRC=DISKSRC
assert_upgrade_no_enable_start
assert_no_new_mode upgrade-mode-absent
assert_legacy_absent upgrade-mode-absent
[ "$(log_count 'systemctl try-restart sv.service')" = 1 ] || fail "active consistent upgrade must try-restart once"
out_has 'upgrade try-restart of active sv.service completed'
if ! ( cd /usr/src/panasonic-ec-2.1.4 && sha256sum -c --quiet source.sha256 ); then fail "source manifest does not match fixture kernel source"; fi
echo "PASS upgrade-mode-absent"

# upgrade with existing mode marker: kept unchanged, active consistent try-restart
setup_upgrade_fixture 1 1 "firmware" "DISKSRC"
run_postinst upgrade-mode-kept 0 upgrade MODINFO_SRC=DISKSRC
assert_upgrade_no_enable_start
[ "$(mode_content)" = "firmware" ] || fail "upgrade overwrote existing mode marker"
[ "$(log_count 'systemctl try-restart sv.service')" = 1 ] || fail "active consistent upgrade must try-restart once"
[ -f "$FAKE_STATE/enabled" ] || fail "upgrade-mode-kept: pre-enabled fixture should stay enabled"
echo "PASS upgrade-mode-kept"

# upgrade module mismatch: skip try-restart + reboot required + rc0, no enable/start/mode
setup_upgrade_fixture 0 1 "sv" "OLDSRC"
run_postinst upgrade-src-mismatch 0 upgrade MODINFO_SRC=NEWSRC
assert_upgrade_no_enable_start
[ "$(log_count 'systemctl try-restart sv.service')" = 0 ] || fail "mismatch upgrade must not try-restart"
out_has 'reboot required'
[ "$(mode_content)" = "sv" ] || fail "mismatch upgrade changed mode"
[ ! -f "$FAKE_STATE/enabled" ] || fail "mismatch upgrade enabled service"
echo "PASS upgrade-src-mismatch"

# upgrade DKMS source missing: skip try-restart + reboot required + rc0
setup_upgrade_fixture 0 1 "sv" "DISKSRC"
rm -rf /usr/src/panasonic-ec-2.1.4
run_postinst upgrade-dkms-source-missing 0 upgrade MODINFO_SRC=DISKSRC
assert_upgrade_no_enable_start
[ "$(log_count 'systemctl try-restart sv.service')" = 0 ] || fail "source-missing upgrade must not try-restart"
out_has 'reboot required'
echo "PASS upgrade-dkms-source-missing"

# upgrade inactive consistent: no try-restart, no enable
setup_upgrade_fixture 0 0 "sv" "DISKSRC"
run_postinst upgrade-inactive 0 upgrade MODINFO_SRC=DISKSRC
assert_upgrade_no_enable_start
[ "$(log_count 'systemctl try-restart sv.service')" = 0 ] || fail "inactive upgrade must not try-restart"
out_has 'not active; skipping upgrade try-restart'
echo "PASS upgrade-inactive"

# upgrade with missing kernel headers/build tree: warn+skip DKMS, rc0, no enable/start/mode write
# (parallels fresh-headers-missing; upgrade must not fail the package install)
setup_upgrade_fixture 0 0 "sv" "DISKSRC"
rm -rf "/lib/modules/$KVER/build"
run_postinst upgrade-headers-missing 0 upgrade MODINFO_SRC=DISKSRC
out_has 'kernel headers/build tree missing'
out_has 'skipping DKMS'
out_has 'reboot required'
log_lacks 'dkms add'
log_lacks 'dkms build'
log_lacks 'dkms install'
assert_upgrade_no_enable_start
[ "$(mode_content)" = "sv" ] || fail "upgrade-headers-missing changed mode"
[ ! -f "$FAKE_STATE/enabled" ] || fail "upgrade-headers-missing enabled service"
[ "$(log_count 'systemctl try-restart sv.service')" = 0 ] || fail "upgrade-headers-missing must not try-restart"
echo "PASS upgrade-headers-missing"

# ============ legacy /var/lib/sv/mode migration / cleanup (upgrade + fresh) ============
reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 0:0 0644
run_postinst upgrade-legacy-trusted-sv 0 upgrade MODINFO_SRC=DISKSRC
assert_new_mode upgrade-legacy-trusted-sv sv
assert_legacy_absent upgrade-legacy-trusted-sv
out_has 'migrated legacy /var/lib/sv/mode -> /etc/sv/mode (sv)'
echo "PASS upgrade-legacy-trusted-sv"

reset_env "CFSV1-2" yes absent
legacy_write 'system\n\n' 0:0 0644
run_postinst upgrade-legacy-trusted-system 0 upgrade MODINFO_SRC=DISKSRC
assert_new_mode upgrade-legacy-trusted-system system
assert_legacy_absent upgrade-legacy-trusted-system
out_has 'migrated legacy /var/lib/sv/mode -> /etc/sv/mode (system)'
echo "PASS upgrade-legacy-trusted-system-normalized"

reset_env "CFSV1-2" yes absent
legacy_write 'system\n' 0:0 0664
run_postinst upgrade-legacy-group-writable 0 upgrade MODINFO_SRC=DISKSRC
assert_no_new_mode upgrade-legacy-group-writable
assert_legacy_absent upgrade-legacy-group-writable
out_has 'is not trusted (mode 664 is group/other writable); not migrating'
echo "PASS upgrade-legacy-group-writable-not-promoted"

reset_env "CFSV1-2" yes absent
legacy_write 'bogus\n' 0:0 0644
run_postinst upgrade-legacy-bad-content 0 upgrade MODINFO_SRC=DISKSRC
assert_no_new_mode upgrade-legacy-bad-content
assert_legacy_absent upgrade-legacy-bad-content
out_has 'is not trusted (content is not exactly sv or system); not migrating'
echo "PASS upgrade-legacy-bad-content-not-promoted"

reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 1000:1000 0644
run_postinst upgrade-legacy-bad-owner 0 upgrade MODINFO_SRC=DISKSRC
assert_no_new_mode upgrade-legacy-bad-owner
assert_legacy_absent upgrade-legacy-bad-owner
out_has 'is not trusted (owner uid=1000 is not root); not migrating'
echo "PASS upgrade-legacy-bad-owner-not-promoted"

reset_env "CFSV1-2" yes absent
printf 'sv\n' > /var/lib/sv/legacy-victim
"$REAL_CHOWN" 0:0 /var/lib/sv/legacy-victim
"$REAL_CHMOD" 0644 /var/lib/sv/legacy-victim
ln -s /var/lib/sv/legacy-victim /var/lib/sv/mode
run_postinst upgrade-legacy-symlink 0 upgrade MODINFO_SRC=DISKSRC
assert_no_new_mode upgrade-legacy-symlink
[ ! -e /var/lib/sv/mode ] && [ ! -L /var/lib/sv/mode ] || fail "legacy symlink not removed"
[ "$(cat /var/lib/sv/legacy-victim)" = "sv" ] || fail "legacy symlink victim changed"
out_has 'legacy /var/lib/sv/mode is a symlink; not following, not migrating; removed legacy symlink'
echo "PASS upgrade-legacy-symlink-not-followed"

reset_env "CFSV1-2" yes absent
mkdir -p /var/lib/sv/mode
printf 'keep\n' > /var/lib/sv/mode/keep
run_postinst upgrade-legacy-directory 0 upgrade MODINFO_SRC=DISKSRC
assert_no_new_mode upgrade-legacy-directory
[ -d /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode/keep)" = "keep" ] || fail "legacy dir/contents not preserved"
out_has 'legacy /var/lib/sv/mode is not a regular file; not reading/removing; restoring legacy entry'
echo "PASS upgrade-legacy-directory-preserved"

reset_env "CFSV1-2" yes system
legacy_write 'sv\n' 0:0 0644
run_postinst upgrade-new-mode-wins 0 upgrade MODINFO_SRC=DISKSRC
assert_new_mode upgrade-new-mode-wins system
assert_legacy_absent upgrade-new-mode-wins
out_has '/etc/sv/mode already exists; keeping existing mode intent; removing legacy /var/lib/sv/mode'
echo "PASS upgrade-existing-new-mode-kept-legacy-removed"

reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 0:0 0644
run_postinst upgrade-migrate-publish-chown-fail 0 upgrade MODINFO_SRC=DISKSRC "CHOWN_FAIL_STAGE=1"
assert_no_new_mode upgrade-migrate-publish-chown-fail
[ -f /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode)" = "sv" ] || fail "trusted legacy should be restored on publish failure"
out_has 'chown root:root /etc/sv/.sv-mode.'
out_has 'migration of legacy /var/lib/sv/mode to /etc/sv/mode failed; restoring legacy for retry; no partial /etc/sv/mode left'
run_postinst upgrade-migrate-retry-after-chown 0 upgrade MODINFO_SRC=DISKSRC
assert_new_mode upgrade-migrate-retry-after-chown sv
assert_legacy_absent upgrade-migrate-retry-after-chown
out_has 'migrated legacy /var/lib/sv/mode -> /etc/sv/mode (sv)'
echo "PASS upgrade-legacy-migration-publish-failure-restored-retryable"

reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 0:0 0644
run_postinst upgrade-quarantine-chown-fail 0 upgrade MODINFO_SRC=DISKSRC "CHOWN_FAIL_QUARANTINE=1"
assert_no_new_mode upgrade-quarantine-chown-fail
[ -f /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode)" = "sv" ] || fail "trusted legacy should remain on quarantine chown failure"
out_has 'failed; legacy retained; not migrating'
log_has 'chown root:root /var/lib/.sv-mode-quarantine.'
echo "PASS upgrade-quarantine-chown-failure-no-move"

reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 0:0 0644
run_postinst upgrade-quarantine-chmod-fail 0 upgrade MODINFO_SRC=DISKSRC "CHMOD_FAIL_QUARANTINE=1"
assert_no_new_mode upgrade-quarantine-chmod-fail
[ -f /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode)" = "sv" ] || fail "trusted legacy should remain on quarantine chmod failure"
out_has 'failed; legacy retained; not migrating'
log_has 'chmod 0700 -- /var/lib/.sv-mode-quarantine.'
echo "PASS upgrade-quarantine-chmod-failure-no-move"

reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 0:0 0644
run_postinst upgrade-quarantine-mktemp-fail 0 upgrade MODINFO_SRC=DISKSRC "MKTEMP_FAIL_QUARANTINE=1"
assert_no_new_mode upgrade-quarantine-mktemp-fail
[ -f /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode)" = "sv" ] || fail "trusted legacy should remain on quarantine mktemp failure"
out_has 'cannot create quarantine directory for legacy /var/lib/sv/mode; legacy retained; not migrating'
echo "PASS upgrade-quarantine-mktemp-failure-no-move"

reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 0:0 0644
run_postinst upgrade-quarantine-mv-fail 0 upgrade MODINFO_SRC=DISKSRC "MV_FAIL_LEGACY_MOVE=1"
assert_no_new_mode upgrade-quarantine-mv-fail
[ -f /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode)" = "sv" ] || fail "trusted legacy should remain on quarantine mv failure"
out_has 'cannot move legacy /var/lib/sv/mode into quarantine; legacy retained; not migrating'
run_postinst upgrade-quarantine-mv-retry 0 upgrade MODINFO_SRC=DISKSRC
assert_new_mode upgrade-quarantine-mv-retry sv
assert_legacy_absent upgrade-quarantine-mv-retry
echo "PASS upgrade-quarantine-mv-failure-retryable"

reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 0:0 0644
"$REAL_CHMOD" 0777 /var/lib
run_postinst upgrade-var-lib-writable 0 upgrade MODINFO_SRC=DISKSRC
assert_no_new_mode upgrade-var-lib-writable
[ -f /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode)" = "sv" ] || fail "legacy should be retained when /var/lib is writable"
out_has 'not a root-owned non-symlink directory with group/other write disabled'
echo "PASS upgrade-var-lib-writable-refused"

reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 0:0 0644
"$REAL_CHOWN" 1000:1000 /var/lib
run_postinst upgrade-var-lib-owner 0 upgrade MODINFO_SRC=DISKSRC
assert_no_new_mode upgrade-var-lib-owner
[ -f /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode)" = "sv" ] || fail "legacy should be retained when /var/lib not owned by root"
out_has 'not a root-owned non-symlink directory with group/other write disabled'
echo "PASS upgrade-var-lib-owner-refused"

reset_env "CFSV1-2" yes absent
mkfifo /var/lib/sv/mode
run_postinst upgrade-legacy-fifo 0 upgrade MODINFO_SRC=DISKSRC
assert_no_new_mode upgrade-legacy-fifo
[ -p /var/lib/sv/mode ] || fail "legacy FIFO should be restored without blocking/reading"
out_has 'legacy /var/lib/sv/mode is not a regular file; not reading/removing; restoring legacy entry'
echo "PASS upgrade-legacy-fifo-not-read-restored"

reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 0:0 0644
run_postinst upgrade-restore-blocked 0 upgrade MODINFO_SRC=DISKSRC "CHOWN_FAIL_STAGE=1" "MV_BLOCK_RESTORE=1" "ALLOW_QUARANTINE_RESIDUE=1"
assert_no_new_mode upgrade-restore-blocked
[ -f /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode)" = "attacker" ] || fail "restore-blocked injection target missing"
out_has 'cannot restore quarantined legacy mode to /var/lib/sv/mode (target exists); retained at /var/lib/.sv-mode-quarantine.'
[ -n "$(find /var/lib -maxdepth 1 -name '.sv-mode-quarantine.*' -print -quit)" ] || fail "restore-blocked quarantine path should be retained with warning"
echo "PASS upgrade-restore-blocked-warns-quarantine-path"

reset_env "CFSV1-2" yes absent
legacy_write 'system\n' 0:0 0644
run_postinst upgrade-migrate-mktemp-fail 0 upgrade MODINFO_SRC=DISKSRC "MKTEMP_FAIL_MODE=1"
assert_no_new_mode upgrade-migrate-mktemp-fail
[ -f /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode)" = "system" ] || fail "trusted legacy should be retained on mktemp failure"
out_has 'cannot create temporary mode intent file in /etc/sv'
echo "PASS upgrade-legacy-migration-mktemp-failure-no-partial"

reset_env "CFSV1-2" yes absent
legacy_write 'sv\n' 0:0 0644
"$REAL_CHMOD" 0777 /etc/sv
run_postinst upgrade-migrate-dir-noncompliant 0 upgrade MODINFO_SRC=DISKSRC
assert_no_new_mode upgrade-migrate-dir-noncompliant
[ -f /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode)" = "sv" ] || fail "trusted legacy should be retained on noncompliant /etc/sv"
out_has 'restoring legacy for retry'
"$REAL_CHMOD" 0755 /etc/sv
run_postinst upgrade-migrate-dir-retry 0 upgrade MODINFO_SRC=DISKSRC
assert_new_mode upgrade-migrate-dir-retry sv
assert_legacy_absent upgrade-migrate-dir-retry
echo "PASS upgrade-legacy-migration-dir-noncompliant-retryable"

# idempotent repeat after migration: content/mode/owner unchanged, no temp residue
reset_env "CFSV1-2" yes absent
legacy_write 'system\n' 0:0 0644
run_postinst upgrade-legacy-idempotent-1 0 upgrade MODINFO_SRC=DISKSRC
assert_new_mode upgrade-legacy-idempotent-1 system
assert_legacy_absent upgrade-legacy-idempotent-1
run_postinst upgrade-legacy-idempotent-2 0 upgrade MODINFO_SRC=DISKSRC
assert_new_mode upgrade-legacy-idempotent-2 system
assert_legacy_absent upgrade-legacy-idempotent-2
echo "PASS upgrade-legacy-migration-idempotent"

# fresh install + legacy cleanup/promotion matrix
reset_env "CFSV1-2" yes absent
legacy_write 'system\n' 0:0 0644
run_postinst fresh-legacy-trusted 0 fresh
assert_new_mode fresh-legacy-trusted system
assert_legacy_absent fresh-legacy-trusted
out_has 'migrated legacy /var/lib/sv/mode -> /etc/sv/mode (system)'
out_has 'fresh install complete: sv.service enabled; reboot required'
echo "PASS fresh-legacy-trusted-migrated-kept"

reset_env "CFSV1-2" yes absent
legacy_write 'system\n' 0:0 0664
run_postinst fresh-legacy-group-writable 0 fresh
assert_new_mode fresh-legacy-group-writable sv
assert_legacy_absent fresh-legacy-group-writable
out_has 'is not trusted (mode 664 is group/other writable); not migrating'
echo "PASS fresh-legacy-untrusted-removed-default-written"

reset_env "CFSV1-2" yes absent
printf 'sv\n' > /var/lib/sv/legacy-victim
"$REAL_CHOWN" 0:0 /var/lib/sv/legacy-victim
"$REAL_CHMOD" 0644 /var/lib/sv/legacy-victim
ln -s /var/lib/sv/legacy-victim /var/lib/sv/mode
run_postinst fresh-legacy-symlink 0 fresh
assert_new_mode fresh-legacy-symlink sv
[ ! -e /var/lib/sv/mode ] && [ ! -L /var/lib/sv/mode ] || fail "fresh legacy symlink not removed"
[ "$(cat /var/lib/sv/legacy-victim)" = "sv" ] || fail "fresh legacy symlink victim changed"
out_has 'legacy /var/lib/sv/mode is a symlink; not following, not migrating; removed legacy symlink'
echo "PASS fresh-legacy-symlink-not-followed"

reset_env "CFSV1-2" yes absent
mkdir -p /var/lib/sv/mode
printf 'keep\n' > /var/lib/sv/mode/keep
run_postinst fresh-legacy-directory 0 fresh
assert_new_mode fresh-legacy-directory sv
[ -d /var/lib/sv/mode ] && [ "$(cat /var/lib/sv/mode/keep)" = "keep" ] || fail "fresh legacy dir not preserved"
out_has 'legacy /var/lib/sv/mode is not a regular file; not reading/removing; restoring legacy entry'
echo "PASS fresh-legacy-directory-preserved"

echo "DRIVER: all fresh-install/upgrade/defaults-parsing scenarios passed"
EOF
chmod 0755 "$WORK/driver.sh"
unshare -m bash "$WORK/driver.sh" "$WORK/render" "$KVER" "$FAKE" "$WORK" "$FAKE_STATE" "$REAL_CHMOD" "$REAL_CHOWN" "$REAL_STAT"
echo "P6 FRESH-INSTALL TESTS: OK"
