#!/usr/bin/env bash
# Offline permission simulation for ordinary users in group sv-ctl vs
# root-only management commands. Runs in a private mount namespace with tmpfs
# over /etc, /var/lib and /run (config 0644 root, /var/lib/sv and
# /run/sv-sentinel 2775 setgid sv:sv-ctl) and drops to UID 1000 with only
# supplementary group sv-ctl. No real /etc, /var/lib, /run or daemon writes.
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
export WORK SV SVCTL_GID REAL_CHOWN REAL_CHMOD REAL_STAT REAL_SHA256

cat > "$WORK/driver.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
WORK="$1"; SV="$2"; SVCTL_GID="$3"; REAL_CHOWN="$4"; REAL_CHMOD="$5"; REAL_STAT="$6"; REAL_SHA256="$7"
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
"$REAL_CHOWN" "0:$SVCTL_GID" /var/lib/sv
"$REAL_CHMOD" 2775 /var/lib/sv
"$REAL_CHOWN" "0:$SVCTL_GID" /run/sv-sentinel
"$REAL_CHMOD" 2775 /run/sv-sentinel
"$REAL_CHOWN" 0:0 /run/sv
"$REAL_CHMOD" 0755 /run/sv
CONFIG_SHA="$("$REAL_SHA256" /etc/sv/config.toml | cut -d' ' -f1)"
config_unchanged() { [ "$("$REAL_SHA256" /etc/sv/config.toml | cut -d' ' -f1)" = "$CONFIG_SHA" ] || fail "$1 changed /etc/sv/config.toml"; }
[ "$("$REAL_STAT" -c '%a %U:%G' /etc/sv/config.toml)" = "644 root:root" ] || fail "fixture config mode/owner unexpected"
[ "$("$REAL_STAT" -c '%a' /var/lib/sv)" = "2775" ] || fail "fixture /var/lib/sv mode unexpected"
[ "$("$REAL_STAT" -c '%a' /run/sv-sentinel)" = "2775" ] || fail "fixture /run/sv-sentinel mode unexpected"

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
[ ! -e /var/lib/sv/mode ] || fail "mode intent must not be written on config failure: $(cat /var/lib/sv/mode)"
config_unchanged firmware

run_user firmware-on-intent 3 firmware on --json
out_has '"code":"io_error"'
out_has 'root'
[ ! -e /var/lib/sv/mode ] || fail "mode intent must not be written on config failure: $(cat /var/lib/sv/mode)"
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
mode_before=""
[ -f /var/lib/sv/mode ] && mode_before="$(cat /var/lib/sv/mode)"
check_rootonly restore restore
[ "$(cat /var/lib/sv/tier)" = "$tier_before" ] || fail "restore changed intent files before config failure"
mode_after=""
[ -f /var/lib/sv/mode ] && mode_after="$(cat /var/lib/sv/mode)"
[ "$mode_after" = "$mode_before" ] || fail "restore changed mode intent before config failure"
echo "PASS root-only commands rejected for ordinary user (rc=3, config unchanged, no side effects)"

echo "DRIVER: all permission scenarios passed"
EOF
chmod 0755 "$WORK/driver.sh"
unshare -m bash "$WORK/driver.sh" "$WORK" "$SV" "$SVCTL_GID" "$REAL_CHOWN" "$REAL_CHMOD" "$REAL_STAT" "$REAL_SHA256"
echo "P6 PERMISSION TESTS: OK"
