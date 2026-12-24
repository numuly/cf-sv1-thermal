#!/usr/bin/env bash
# P6-CLI-1 Phase 2 onsite checks draft for C-class waiting-for-user items.
# DEFAULT IS READ-ONLY: prints the plan/checklist. Never triggers suspend, RTC,
# battery plug/unplug, reboot, full-load soak, or any hardware-affecting action.
# Usage:
#   scripts/p6-onsite-checks.sh [--plan]            print plan (default)
#   scripts/p6-onsite-checks.sh --preflight         read-only live preflight
#   scripts/p6-onsite-checks.sh --show <case>       print steps + stoplines for a case
# Cases: rtc | battery | edge | soak
# Any other invocation is refused (exit 2). Dangerous C cases are executed
# manually only with the user physically onsite and explicit authorization.
set -u

CASE=""
MODE="plan"
case "${1:-}" in
  ""|--plan) MODE="plan" ;;
  --preflight) MODE="preflight" ;;
  --show)
    [ $# -eq 2 ] || { echo "usage: $0 --show <rtc|battery|edge|soak>" >&2; exit 2; }
    MODE="show"; CASE="$2"
    case "$CASE" in rtc|battery|edge|soak) ;; *) echo "unknown case: $CASE" >&2; exit 2 ;; esac
    ;;
  -h|--help) MODE="help" ;;
  *) echo "refused: this draft never auto-executes hardware-affecting tests (read-only plan/preflight/show only); args: $*" >&2; exit 2 ;;
esac

EXPECTED_CONFIG_SHA="8648d4a953d1c8dc290356f90120bfb66b6203c096e925805e82c40310ba0126"
HWM="/sys/devices/panasonic_ec/hwmon/hwmon6"

print_plan() {
  cat <<'EOF'
P6-CLI-1 Phase 2 onsite C-class plan (DRAFT; NOT EXECUTED; NOT PASSED)
=====================================================================
Status: C-class items wait for the user to be physically onsite.
This draft only prints a plan or read-only checks. It never starts suspend,
RTC alarm, battery plug/unplug, reboot, full-load soak, or any EC/sysfs write.

Waiting-for-user items (all NOT passed / waivers retained):
  C1 rtc      : M6-4 RTC self-wake / suspend/resume (RTC self-wake unconfirmed)
  C2 battery  : true battery-powered cold boot policy values
  C3 edge     : AC<->battery live edge handling
  C4 soak     : 30-60 min full-load soak (M6-3 waiver remains open)

Shared preconditions (all cases):
  - user physically onsite, local monitoring ready, explicit authorization;
  - baseline healthy: sv 0.2.0-4, config sha 8648d4a9.../150 B/0644,
    /var/lib/sv empty, service active/running, doctor 18/18, AC state as needed;
  - no external load (llama/stress/yes/bench/strings/opencode model), no 8080/18080;
  - no acpi_call, no EBUSY, errors clean, thermal_trips=0, heartbeat_ok=true;
  - stoplines (never relaxed): errors growth, thermal_trips>0, phase!=managed,
    heartbeat_ok=false, EBUSY/ACPI anomaly, service not active/running or
    NRestarts>0, skin/VR/die >= 40/49/84 C (conservative early stop; strict
    42/51/88 C and hardware critical 43/52/90 C also absolute), rise10 stoplines,
    external load/high CPU.
  - recovery: stop own load/cleanup, restore config backup 8648d4a9... + SIGHUP,
    verify managed/balanced/17/17/fan=pi/no_turbo=0/vendor off/doctor 18/18;
    on unsafe state stop sv / fall back to FIRMWARE and keep user onsite.

Run `scripts/p6-onsite-checks.sh --preflight` (read-only) before any case.
Run `scripts/p6-onsite-checks.sh --show <case>` for exact steps and stoplines.
Detailed commands/recovery: ec/evidence/p6/live-onsite-plan.txt and docs/gates.md.
EOF
}

print_case() {
  case "$CASE" in
    rtc) cat <<'EOF'
C1 rtc (M6-4 waiver; NOT passed): RTC self-wake / suspend/resume
- User onsite + local monitoring + explicit authorization required.
- Backup config; snapshot baseline state/doctor/temps/AC/wake sources.
- Optional: temporarily disable input wake sources (i8042/serio), record originals.
- Arm RTC alarm (+90 s), read back wakealarm, then single `systemctl suspend`.
- Expect: suspend entry/exit in journal, wakealarm consumed, IRQ8/rtc0 wakeup_count
  and /sys/class/wakeup/rtc* wakeup_count increment, pm_wakeup_irq proves RTC.
- After wake: daemon/hwmon stays FIRMWARE (safety hold); verify no managed writes;
  explicit `systemctl reload sv` returns to managed baseline; restore wake sources.
- Stoplines: no wake within window (user manually wakes with power key), errors,
  thermal_trips, temps >= 40/49/84 C (strict 42/51/88, hw 43/52/90), EBUSY, service
  anomaly, external load. Recovery: manual wake, keep/return FIRMWARE, restore
  config backup 8648d4a9... + SIGHUP, verify doctor 18/18; record result honestly.
EOF
      ;;
    battery) cat <<'EOF'
C2 battery (NOT passed): true battery-powered cold boot policy values
- User onsite required (physically unplug AC before cold boot; no remote attempt).
- Backup config; baseline healthy on AC first.
- With user present: poweroff; unplug AC; cold boot on battery; wait for boot and
  sample the battery window promptly (before plugging AC) for: on_battery=true,
  phase=managed, effective policy power-saver, PL 10/10 W, no_turbo=1, EPP power,
  vendor off, errors clean, thermal_trips=0, doctor 18/18, temps safe.
- Then plug AC back and verify AC policy balanced/17/17/no_turbo=0/EPP
  balance_performance/errors clean/doctor 18/18.
- Stoplines: errors/thermal_trips/EBUSY/service anomaly/temps >= 40/49/84 C
  (strict 42/51/88, hw 43/52/90)/external load -> plug AC, recover/keep FIRMWARE.
- Recovery: restore config backup 8648d4a9... + SIGHUP if needed; verify baseline.
EOF
      ;;
    edge) cat <<'EOF'
C3 edge (NOT passed): AC<->battery live edge handling
- User onsite required for real AC plug/unplug while running (no remote power cut).
- Backup config; baseline healthy on AC (AC=1, on_battery=false).
- Unplug AC with user present; within short window verify AC edge switches to
  battery policy (power-saver/PL10/10/no_turbo=1/EPP power/vendor off, errors clean);
  plug AC back; verify return to balanced/17/17/no_turbo=0/EPP balance_performance.
- Record timings and both state snapshots; do not extend load or heat.
- Stoplines: errors/thermal_trips/EBUSY/service anomaly/temps >= 40/49/84 C
  (strict 42/51/88, hw 43/52/90)/external load -> stop, restore AC, recover.
- Recovery: restore config backup 8648d4a9... + SIGHUP; verify doctor 18/18.
EOF
      ;;
    soak) cat <<'EOF'
C4 soak (M6-3 waiver; NOT passed): 30-60 min full-load soak
- User physically onsite + local monitoring + explicit authorization required;
  never unattended. AC only.
- Backup config; baseline healthy; self-contained transient unit/script with
  1 s sampling and automatic stoplines + cleanup of own load.
- Target 30-60 min full load (M6-3); record fan duty/PI response, temps, errors,
  thermal_trips, EBUSY, service/PID, RAPL; stop early on any stopline.
- Stoplines (never relaxed): skin/VR/die >= 40/49/84 C (strict 42/51/88, hardware
  critical 43/52/90), rise10 stoplines, errors growth, thermal_trips>0, EBUSY,
  phase!=managed, hb=false, vendor != off, no_turbo != 0, service anomaly,
  external load or user abort.
- Recovery: auto-stop own load, cleanup unit/children; restore config backup
  8648d4a9... + SIGHUP; verify managed/balanced/17/17/pi/no_turbo=0/vendor off/
  errors clean/doctor 18/18; if unsafe keep FIRMWARE; record actual duration.
EOF
      ;;
  esac
}

preflight() {
  local fail=0
  local pid svc sha ac state_json doctor_json ext load temps
  pid=$(systemctl show sv -p MainPID --value 2>/dev/null)
  svc=$(systemctl show sv -p ActiveState --value)/$(systemctl show sv -p SubState --value)/$(systemctl show sv -p UnitFileState --value) 2>/dev/null
  sha=$(sha256sum /etc/sv/config.toml 2>/dev/null | awk '{print $1}')
  ac=$(cat /sys/class/power_supply/AC/online 2>/dev/null || echo "?")
  state_json=$(cat /run/sv/state.json 2>/dev/null || echo "{}")
  doctor_json=$(/usr/bin/sv doctor --json 2>/dev/null || true)
  ext=$(ps -eo pid,pcpu,args 2>/dev/null | grep -Ei 'llama-server|llama-bench|llama-cli|llama.cpp|/root/models|stress|cpuburn' | grep -v grep || true)
  load=$(cat /proc/loadavg 2>/dev/null || echo "?")
  temps=$(for f in /sys/class/hwmon/hwmon6/temp*_input; do [ -e "$f" ] && printf '%s=%s ' "$(basename "$f")" "$(cat "$f" 2>/dev/null)"; done)
  echo "P6 onsite read-only preflight ($(date --iso-8601=seconds))"
  echo "service=$svc pid=$pid"
  echo "config_sha=$sha expected=$EXPECTED_CONFIG_SHA config_stat=$(stat -c '%s %a %U:%G' /etc/sv/config.toml 2>/dev/null) etc_sv_conf=$(test -e /etc/sv.conf && echo yes || echo no)"
  echo "var_lib_sv=[$(ls -A /var/lib/sv 2>/dev/null | tr '\n' ' ')] run_sentinel=[$(ls -A /run/sv-sentinel 2>/dev/null | tr '\n' ' ')]"
  echo "ac_online=$ac battery=$(cat /sys/class/power_supply/BAT1/status 2>/dev/null):$(cat /sys/class/power_supply/BAT1/capacity 2>/dev/null)"
  echo "state=$state_json"
  echo "doctor_healthy=$(printf '%s' "$doctor_json" | python3 -c "import sys,json
try:
 d=json.load(sys.stdin); print('%s passed=%d/%d' % (d.get('data',{}).get('healthy'), sum(d.get('data',{}).get('checks',{}).values()), len(d.get('data',{}).get('checks',{}))))
except Exception as e: print('parse_error')" 2>/dev/null)"
  echo "temps_mC=$temps"
  echo "hwmon_errors=$(cat "$HWM/panasonic_errors" 2>/dev/null | tr '\n' ' ')"
  echo "ownership=$(cat "$HWM/panasonic_ownership" 2>/dev/null) heartbeat=$(cat "$HWM/panasonic_heartbeat" 2>/dev/null) vendor=$(cat "$HWM/panasonic_vendor_perf" 2>/dev/null) no_turbo=$(cat /sys/devices/system/cpu/intel_pstate/no_turbo 2>/dev/null)"
  echo "external=[$ext] loadavg=$load listeners=[$(ss -ltnp 2>/dev/null | grep -E ':8080|:18080' || true)]"
  echo "old_repo_head=$(git -C /root/sv1/sv rev-parse HEAD 2>/dev/null) old_repo_clean=$(test -z "$(git -C /root/sv1/sv status --porcelain 2>/dev/null)" && echo yes || echo no)"
  [ "$svc" = "active/running/enabled" ] || { echo "CHECK_FAIL service"; fail=1; }
  [ "$sha" = "$EXPECTED_CONFIG_SHA" ] || { echo "CHECK_FAIL config_sha"; fail=1; }
  [ "$ac" = "1" ] || { echo "CHECK_FAIL ac_online"; fail=1; }
  [ -z "$(ls -A /var/lib/sv 2>/dev/null)" ] || { echo "CHECK_FAIL var_lib_sv_not_empty"; fail=1; }
  [ -z "$ext" ] || { echo "CHECK_FAIL external_load"; fail=1; }
  [ -z "$(ss -ltnp 2>/dev/null | grep -E ':8080|:18080' || true)" ] || { echo "CHECK_FAIL listeners"; fail=1; }
  printf '%s' "$doctor_json" | python3 -c "import sys,json; d=json.load(sys.stdin); sys.exit(0 if d.get('ok') and d.get('data',{}).get('healthy') and all(d.get('data',{}).get('checks',{}).values()) else 1)" 2>/dev/null || { echo "CHECK_FAIL doctor"; fail=1; }
  if printf '%s' "$state_json" | python3 -c "import sys,json; s=json.load(sys.stdin); e=s.get('errors',{}); ok=(s.get('phase')=='managed' and s.get('heartbeat_ok') is True and e.get('acpi_errors')==0 and e.get('invalid_temp')==0 and e.get('watchdog_timeouts')==0 and e.get('thermal_trips')==0 and e.get('last_reason')=='none' and (s.get('skin_c') or 99)<40 and (s.get('vr_c') or 99)<49 and (s.get('die_c') or 999)<84); sys.exit(0 if ok else 1)" 2>/dev/null; then :; else echo "CHECK_FAIL state/temps"; fail=1; fi
  if [ "$fail" -eq 0 ]; then echo "PREFLIGHT: OK"; else echo "PREFLIGHT: FAIL"; fi
  return "$fail"
}

case "$MODE" in
  plan) print_plan ;;
  help) sed -n '2,9p' "$0" ;;
  show) print_case ;;
  preflight) preflight ;;
esac
