#!/usr/bin/env bash
# Offline permission simulation for ordinary users in group sv-ctl vs
# root-only management commands. Runs in a private mount namespace with tmpfs
# over /etc, /var/lib and /run (config 0644 root, /etc/sv/mode 0644 root:root,
# /var/lib/sv and /run/sv-sentinel 2775 setgid sv:sv-ctl) and drops to UID
# 1000 with only supplementary group sv-ctl. No real /etc, /var/lib, /run or
# daemon writes.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() {
  echo "P6 PERMISSION TESTS: FAIL: $*" >&2
  exit 1
}
[ "$(id -u)" -eq 0 ] || fail "requires root for private mount namespace isolation"
WORK="$(mktemp -d /tmp/p6-perm.XXXXXX)"
chmod 0755 "$WORK"
trap 'rm -rf "$WORK"' EXIT HUP INT TERM
SV="$WORK/sv"
if [ ! -x "$ROOT/userspace/target/release/sv" ]; then
  ( cd "$ROOT/userspace" && CARGO_NET_OFFLINE=true cargo build --offline --locked --release )
fi
install -m 0755 "$ROOT/userspace/target/release/sv" "$SV"
cp "$ROOT/systemd/config.toml" "$WORK/config.toml"
SVCTL_GID="$(getent group sv-ctl | cut -d: -f3)"
[ -n "$SVCTL_GID" ] || fail "sv-ctl group not found on host (read-only lookup)"
REAL_CHOWN="$(command -v chown)"
REAL_CHMOD="$(command -v chmod)"
REAL_STAT="$(command -v stat)"
REAL_SHA256="$(command -v sha256sum)"
mkdir -p "$WORK/fakebin"
printf '#!/bin/sh\nexit 0\n' > "$WORK/fakebin/systemctl"
chmod 0755 "$WORK/fakebin/systemctl"
export WORK SV SVCTL_GID REAL_CHOWN REAL_CHMOD REAL_STAT REAL_SHA256

cat > "$WORK/driver.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
WORK="$1"; SV="$2"; SVCTL_GID="$3"; REAL_CHOWN="$4"; REAL_CHMOD="$5"; REAL_STAT="$6"; REAL_SHA256="$7"; FAKEBIN="$8"
fail() { echo "DRIVER FAIL: $*" >&2; exit 1; }
mount --make-rprivate /
for d in /etc/sv /var/lib/sv /run; do
  mount -t tmpfs -o mode=0755 tmpfs "$d"
done
mkdir -p /run/sv /run/sv-sentinel
cp "$WORK/config.toml" /etc/sv/config.toml
"$REAL_CHOWN" 0:0 /etc/sv
"$REAL_CHOWN" 0:0 /etc/sv/config.toml
"$REAL_CHMOD" 0755 /etc/sv
"$REAL_CHMOD" 0644 /etc/sv/config.toml
printf 'sv\n' > /etc/sv/mode
"$REAL_CHOWN" 0:0 /etc/sv/mode
"$REAL_CHMOD" 0644 /etc/sv/mode
"$REAL_CHOWN" "0:$SVCTL_GID" /var/lib/sv
"$REAL_CHMOD" 2775 /var/lib/sv
"$REAL_CHOWN" "0:$SVCTL_GID" /run/sv-sentinel
"$REAL_CHMOD" 2775 /run/sv-sentinel
"$REAL_CHOWN" 0:0 /run/sv
"$REAL_CHMOD" 0755 /run/sv
CONFIG_SHA="$("$REAL_SHA256" /etc/sv/config.toml | cut -d' ' -f1)"
config_unchanged() { [ "$("$REAL_SHA256" /etc/sv/config.toml | cut -d' ' -f1)" = "$CONFIG_SHA" ] || fail "$1 changed /etc/sv/config.toml"; }
canonical_mode_unchanged() { # NAME
  [ "$(cat /etc/sv/mode)" = "sv" ] || fail "$1 changed /etc/sv/mode content: $(cat /etc/sv/mode)"
  [ "$("$REAL_STAT" -c '%a %u:%g' /etc/sv/mode)" = "644 0:0" ] || fail "$1 changed /etc/sv/mode mode/owner"
}
sv_dir_clean() { # NAME
  local names
  names="$(find /etc/sv -mindepth 1 -maxdepth 1 -printf '%f\n' | sort | tr '\n' ' ')"
  [ "$names" = "config.toml mode " ] || fail "$1 left unexpected entries in /etc/sv: $names"
}
[ "$("$REAL_STAT" -c '%a %U:%G' /etc/sv/config.toml)" = "644 root:root" ] || fail "fixture config mode/owner unexpected"
[ "$("$REAL_STAT" -c '%a' /var/lib/sv)" = "2775" ] || fail "fixture /var/lib/sv mode unexpected"
[ "$("$REAL_STAT" -c '%a' /run/sv-sentinel)" = "2775" ] || fail "fixture /run/sv-sentinel mode unexpected"
[ "$("$REAL_STAT" -c '%a %u:%g' /etc/sv/mode)" = "644 0:0" ] || fail "fixture /etc/sv/mode mode/owner unexpected"

run_user() { # name expected_rc cmd args...
  local name=$1 expected=$2; shift 2
  local rc=0 out
  out="$(setpriv --reuid=1000 --regid=1000 --groups="$SVCTL_GID" -- \
      env PATH="/usr/bin:/bin" HOME=/tmp "$SV" "$@" 2>&1)" || rc=$?
  printf '%s\n' "$out" > "$WORK/out-$name.log"
  [ "$rc" = "$expected" ] || { echo "$out"; fail "$name rc=$rc expected $expected"; }
  echo "PASS $name (rc=$rc)"
  LAST_OUT="$WORK/out-$name.log"; LAST_NAME=$name
}
out_has() { grep -Fq -- "$1" "$LAST_OUT" || { cat "$LAST_OUT"; fail "$LAST_NAME missing: $1"; }; }

# Identity: ordinary UID 1000 with supplementary sv-ctl group and no capabilities.
id_out="$(setpriv --reuid=1000 --regid=1000 --groups="$SVCTL_GID" -- sh -c 'id -u; id -G; grep CapEff /proc/self/status')"
printf '%s\n' "$id_out" | grep -Fqx '1000' || fail "identity uid check"
printf '%s\n' "$id_out" | grep -Fq "$SVCTL_GID" || fail "identity group check"
printf '%s\n' "$id_out" | grep -Eq '^CapEff:[[:space:]]+0000000000000000$' || fail "identity capability check"
echo "PASS identity (uid 1000, supplementary sv-ctl $SVCTL_GID, CapEff=0)"

# Ordinary user: intent writes succeed, config (/etc/sv/config.toml 0644 root) is not updated -> rc0.
run_user tier-intent 0 tier performance --json
out_has '"intent_written":true'
out_has '"config_updated":false'
[ "$(cat /var/lib/sv/tier)" = "performance" ] || fail "tier intent content"
config_unchanged tier

# firmware/mode are safety-critical: non-root config write failure must error (no intent write, no reload).
run_user firmware-intent 3 firmware off --json
out_has '"code":"io_error"'
out_has 'root'
[ ! -e /var/lib/sv/mode ] || fail "legacy mode intent must not be written on config failure: $(cat /var/lib/sv/mode)"
canonical_mode_unchanged firmware
config_unchanged firmware

run_user firmware-on-intent 3 firmware on --json
out_has '"code":"io_error"'
out_has 'root'
[ ! -e /var/lib/sv/mode ] || fail "legacy mode intent must not be written on config failure: $(cat /var/lib/sv/mode)"
canonical_mode_unchanged firmware
config_unchanged firmware-on

run_user turbo-intent 0 turbo off --json
out_has '"intent_written":true'
out_has '"config_updated":false'
[ "$(cat /var/lib/sv/turbo)" = "off" ] || fail "turbo intent content"
config_unchanged turbo

# Ordinary user: fan-speed marker write/remove in setgid /run/sv-sentinel.
run_user fan-speed-write 0 fan-speed 50 --json
out_has '"state":"written"'
[ -f /run/sv-sentinel/manual-fan ] || fail "manual-fan marker missing"
grep -Fq 'speed=50' /run/sv-sentinel/manual-fan || fail "marker content missing speed=50"
[ "$("$REAL_STAT" -c '%a' /run/sv-sentinel)" = "2775" ] || fail "sentinel dir mode changed"
run_user fan-speed-clear 0 fan-speed 0 --json
out_has '"marker":"removed"'
[ ! -e /run/sv-sentinel/manual-fan ] || fail "manual-fan marker not removed"
echo "PASS fan-speed marker write/clear"

# The group-writable dirs are not config dirs: direct config writes fail.
rc=0
setpriv --reuid=1000 --regid=1000 --groups="$SVCTL_GID" -- env PATH="/usr/bin:/bin" \
  sh -c 'echo "# x" >> /etc/sv/config.toml' >/dev/null 2>&1 || rc=$?
[ "$rc" -ne 0 ] || fail "ordinary user could write /etc/sv/config.toml"
rc=0
setpriv --reuid=1000 --regid=1000 --groups="$SVCTL_GID" -- env PATH="/usr/bin:/bin" \
  sh -c 'touch /etc/sv/newfile' >/dev/null 2>&1 || rc=$?
[ "$rc" -ne 0 ] || fail "ordinary user could write /etc/sv"
config_unchanged direct-write
echo "PASS config dir protected from ordinary user"

# Canonical root-only /etc/sv/mode: sv-ctl group cannot write/append/replace/
# delete/rename it or create files in /etc/sv (including via symlink).
try_user_shell() { # NAME CMD...
  local name=$1; shift
  local rc=0
  setpriv --reuid=1000 --regid=1000 --groups="$SVCTL_GID" -- env PATH="/usr/bin:/bin" HOME=/tmp \
    sh -c "$*" >/dev/null 2>&1 || rc=$?
  [ "$rc" -ne 0 ] || fail "$name unexpectedly succeeded as ordinary sv-ctl user"
  canonical_mode_unchanged "$name"
  sv_dir_clean "$name"
  echo "PASS $name rejected (rc=$rc)"
}
try_user_shell mode-append 'printf x >> /etc/sv/mode'
try_user_shell mode-truncate 'printf x > /etc/sv/mode'
try_user_shell mode-remove 'rm -f /etc/sv/mode'
try_user_shell mode-rename 'mv /etc/sv/mode /etc/sv/mode-moved'
try_user_shell mode-symlink-replace 'ln -sf /etc/passwd /etc/sv/mode'
try_user_shell mode-create-dir 'touch /etc/sv/newfile'
try_user_shell mode-mv-in 'printf x > /tmp/p6-perm-src && mv /tmp/p6-perm-src /etc/sv/mode'
rm -f /tmp/p6-perm-src 2>/dev/null || true

# Legacy group-writable /var/lib/sv/mode can still be created/modified by
# sv-ctl members, but CLI/daemon ignore it (canonical /etc/sv/mode wins and
# missing canonical falls back to trusted config, never legacy).
rc=0
setpriv --reuid=1000 --regid=1000 --groups="$SVCTL_GID" -- env PATH="/usr/bin:/bin" \
  sh -c 'printf "system\n" > /var/lib/sv/mode' || rc=$?
[ "$rc" -eq 0 ] || fail "sv-ctl user should be able to create legacy /var/lib/sv/mode fixture (rc=$rc)"
[ "$(cat /var/lib/sv/mode)" = "system" ] || fail "legacy fixture content wrong"
run_user firmware-status-ignores-legacy 0 firmware status --json
out_has '"mode":"sv"'
out_has '"firmware":"off"'
out_has '"source":"file"'
run_user policy-ignores-legacy 0 policy --json
out_has '"control":"sv"'
out_has '"control_source":"file"'
echo "PASS legacy /var/lib/sv/mode=system ignored while /etc/sv/mode=sv"

printf 'system\n' > /etc/sv/mode
"$REAL_CHOWN" 0:0 /etc/sv/mode
"$REAL_CHMOD" 0644 /etc/sv/mode
setpriv --reuid=1000 --regid=1000 --groups="$SVCTL_GID" -- env PATH="/usr/bin:/bin" \
  sh -c 'printf "sv\n" > /var/lib/sv/mode' || fail "legacy rewrite failed"
run_user firmware-system-canonical 0 firmware status --json
out_has '"mode":"system"'
out_has '"firmware":"on"'
run_user policy-system-canonical 0 policy --json
out_has '"control":"system"'
out_has '"control_source":"file"'
echo "PASS legacy /var/lib/sv/mode=sv ignored while /etc/sv/mode=system"

rm -f /etc/sv/mode
setpriv --reuid=1000 --regid=1000 --groups="$SVCTL_GID" -- env PATH="/usr/bin:/bin" \
  sh -c 'printf "system\n" > /var/lib/sv/mode' || fail "legacy system rewrite failed"
run_user firmware-missing-canonical 0 firmware status --json
out_has '"mode":"sv"'
out_has '"firmware":"off"'
out_has '"source":"missing"'
run_user policy-missing-canonical 0 policy --json
out_has '"control":"sv"'
out_has '"control_source":"missing"'
echo "PASS missing /etc/sv/mode ignores legacy and uses config default (sv)"
printf 'sv\n' > /etc/sv/mode
"$REAL_CHOWN" 0:0 /etc/sv/mode
"$REAL_CHMOD" 0644 /etc/sv/mode
rm -f /var/lib/sv/mode
sv_dir_clean canonical-restored

# Root-only management commands fail clearly for ordinary users and never
# update config (/etc/sv/config.toml stays 0644 root) nor reload.
check_rootonly() {
  local name=$1; shift
  run_user "rootonly-$name" 3 "$@"
  out_has 'config write failed'
  config_unchanged "rootonly-$name"
}
check_rootonly fan-profile fan-profile quiet
check_rootonly pl pl 12 15
check_rootonly fan fan percent 40
check_rootonly preset preset quiet
tier_before="$(cat /var/lib/sv/tier)"
mode_before="$(cat /etc/sv/mode)"
mode_stat_before="$("$REAL_STAT" -c '%a %u:%g' /etc/sv/mode)"
check_rootonly restore restore
[ "$(cat /var/lib/sv/tier)" = "$tier_before" ] || fail "restore changed intent files before config failure"
[ "$(cat /etc/sv/mode)" = "$mode_before" ] || fail "restore changed /etc/sv/mode before config failure"
[ "$("$REAL_STAT" -c '%a %u:%g' /etc/sv/mode)" = "$mode_stat_before" ] || fail "restore changed /etc/sv/mode mode/owner"
[ ! -e /var/lib/sv/mode ] || fail "restore wrote legacy /var/lib/sv/mode before config failure"
echo "PASS root-only commands rejected for ordinary user (rc=3, config unchanged, no side effects)"

# Root CLI writes canonical /etc/sv/mode as 0644 root:root (private namespace,
# fake reload only; no real system writes).
PATH="$FAKEBIN:/usr/bin:/bin" "$SV" firmware off --json > "$WORK/out-root-firmware-off.log" 2>&1 \
  || fail "root CLI firmware off failed: $(cat "$WORK/out-root-firmware-off.log")"
[ "$(cat /etc/sv/mode)" = "sv" ] || fail "root CLI firmware off mode content wrong: $(cat /etc/sv/mode)"
[ "$("$REAL_STAT" -c '%a %u:%g' /etc/sv/mode)" = "644 0:0" ] || fail "root CLI firmware off mode/owner wrong: $("$REAL_STAT" -c '%a %u:%g' /etc/sv/mode)"
rm -f /etc/sv/mode
PATH="$FAKEBIN:/usr/bin:/bin" "$SV" firmware on --json > "$WORK/out-root-firmware-on.log" 2>&1 \
  || fail "root CLI firmware on failed: $(cat "$WORK/out-root-firmware-on.log")"
[ "$(cat /etc/sv/mode)" = "system" ] || fail "root CLI firmware on mode content wrong"
[ "$("$REAL_STAT" -c '%a %u:%g' /etc/sv/mode)" = "644 0:0" ] || fail "root CLI firmware on mode/owner wrong"
[ ! -e /var/lib/sv/mode ] || fail "root CLI wrote legacy /var/lib/sv/mode"
[ -z "$(find /etc/sv -mindepth 1 -maxdepth 1 -name '.*' -print -quit)" ] || fail "root CLI left temp files in /etc/sv"
echo "PASS root CLI writes /etc/sv/mode 0644 root:root without legacy/temp leftovers"

echo "DRIVER: all permission scenarios passed"
EOF
chmod 0755 "$WORK/driver.sh"
unshare -m bash "$WORK/driver.sh" "$WORK" "$SV" "$SVCTL_GID" "$REAL_CHOWN" "$REAL_CHMOD" "$REAL_STAT" "$REAL_SHA256" "$WORK/fakebin"
echo "P6 PERMISSION TESTS: OK"
