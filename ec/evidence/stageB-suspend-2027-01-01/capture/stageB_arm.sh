#!/usr/bin/env bash
set -euo pipefail
TAG="${1:?usage: stageB_arm.sh ac|battery}"
OUT=/tmp/opencode
TR=/sys/kernel/debug/tracing
RAW="$OUT/stageB_${TAG}_mic.raw"
LOG="$OUT/stageB_${TAG}_arecord.log"
META="$OUT/stageB_${TAG}_meta.txt"
PRE="$OUT/stageB_${TAG}_pre.txt"
PIDFILE="$OUT/stageB_${TAG}_wrapper.pid"
WRAPPER="$OUT/stageB_mic_wrapper.py"
ACTIVE="$OUT/stageB_active_tag"

if [ -f "$OUT/stageB_active_wrapper.pid" ]; then
  kill "$(cat "$OUT/stageB_active_wrapper.pid")" 2>/dev/null || true
fi
pkill -x arecord 2>/dev/null || true
sleep 0.2
rm -f "$RAW"

cd "$TR"
echo 0 > tracing_on
[ -e events/panasonic/enable ] && echo 0 > events/panasonic/enable || true
[ -e events/power/suspend_resume/enable ] && echo 0 > events/power/suspend_resume/enable || true
for p in exec_op exec_op_ret pm_notify; do
  echo "-:panasonic/$p" >> kprobe_events 2>/dev/null || true
done
echo > trace

echo 'p:panasonic/exec_op panasonic_ec_exec_op kind=+0(%di):s32 arg=+4(%di):s32 reg=+8(%di):s32 lo=+12(%di):s32 hi=+16(%di):s32' >> kprobe_events
echo 'r:panasonic/exec_op_ret panasonic_ec_exec_op ret=$retval:s32' >> kprobe_events
echo 'p:panasonic/pm_notify panasonic_ec_pm_notify action=%si:u64' >> kprobe_events
if ! echo 'action == "machine"' > events/power/suspend_resume/filter 2>/dev/null; then
  echo > events/power/suspend_resume/filter 2>/dev/null || true
fi

python3 - "$META" "$TAG" <<'PY'
import sys, time
with open(sys.argv[1], "w") as f:
    f.write(f"tag={sys.argv[2]}\n")
    f.write("start_time_wall=%.6f\n" % time.time())
    f.write("start_monotonic=%.6f\n" % time.monotonic())
PY

setsid python3 -u "$WRAPPER" "$RAW" >"$LOG" 2>&1 </dev/null &
echo $! > "$PIDFILE"
cp "$PIDFILE" "$OUT/stageB_active_wrapper.pid"
echo "$TAG" > "$ACTIVE"

( cd "$TR" && echo boot > trace_clock && echo 1 > events/panasonic/enable && echo 1 > events/power/suspend_resume/enable && echo 0 > trace && echo 1 > tracing_on )
python3 - "$META" "$TR" <<'PY2'
import subprocess, sys, time
meta, tr = sys.argv[1], sys.argv[2]
w = time.time(); b = time.clock_gettime(time.CLOCK_BOOTTIME)
with open(meta, 'a') as f:
    f.write(f"cal_wall={w:.6f}\ncal_boot={b:.6f}\n")
subprocess.run(f"echo 'cal wall={w:.6f} boot={b:.6f}' > {tr}/trace_marker", shell=True, check=True)
PY2

HWM=$(ls -d /sys/devices/panasonic_ec/hwmon/hwmon* | head -1)
{
  echo "=== pre $TAG $(date -Is) ==="
  echo "AC=$(cat /sys/class/power_supply/AC/online) BAT=$(cat /sys/class/power_supply/BAT1/status) CAP=$(cat /sys/class/power_supply/BAT1/capacity)"
  echo "HWM=$HWM"
  for f in panasonic_ownership panasonic_heartbeat panasonic_curve pwm1 pwm1_enable power1_cap panasonic_pl1_w panasonic_pl2_w panasonic_vendor_perf panasonic_eple panasonic_cefm panasonic_pen1 panasonic_pen2 panasonic_errors; do
    printf '%s=' "$f"
    cat "$HWM/$f" 2>/dev/null | tr '\n' ' '
    echo
  done
  echo "sv_state=$(cat /run/sv/state.json)"
  echo "module=$(grep '^panasonic_ec ' /proc/modules)"
  echo "new_symbol=$(grep 'panasonic_ec_suspend_handback' /proc/kallsyms | head -2 | tr '\n' ' ')"
  echo "trace_clock=$(cat "$TR/trace_clock")"
  echo "lid_close_ac=$(sudo -u mint DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus gsettings get org.cinnamon.settings-daemon.plugins.power lid-close-ac-action 2>/dev/null || true)"
  echo "lid_close_battery=$(sudo -u mint DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus gsettings get org.cinnamon.settings-daemon.plugins.power lid-close-battery-action 2>/dev/null || true)"
} > "$PRE"

sleep 0.5
echo "=== armed $TAG ==="
cat "$META"
echo "wrapper_pid=$(cat "$PIDFILE") alive=$(kill -0 "$(cat "$PIDFILE")" 2>/dev/null && echo yes || echo no)"
pgrep -a arecord || true
echo "tracing_on=$(cat "$TR/tracing_on")"
echo "kprobes:"
cat "$TR/kprobe_events"
echo "enabled events:"
grep . "$TR/events/panasonic/"*/enable "$TR/events/power/suspend_resume/enable"
echo "suspend_resume filter: $(cat "$TR/events/power/suspend_resume/filter")"
ls -l "$RAW"
