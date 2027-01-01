#!/usr/bin/env bash
set -euo pipefail
TAG="${1:?usage: stageB_stop.sh ac|battery}"
OUT=/tmp/opencode
TR=/sys/kernel/debug/tracing
PIDFILE="$OUT/stageB_${TAG}_wrapper.pid"
TRACE="$OUT/stageB_${TAG}_trace.txt"
POST="$OUT/stageB_${TAG}_post.txt"
STOPMETA="$OUT/stageB_${TAG}_stop_meta.txt"
META="$OUT/stageB_${TAG}_meta.txt"

python3 - "$STOPMETA" <<'PY'
import sys, time
with open(sys.argv[1], "w") as f:
    f.write("stop_time_wall=%.6f\n" % time.time())
    f.write("stop_monotonic=%.6f\n" % time.monotonic())
PY

if [ -f "$PIDFILE" ]; then
  kill "$(cat "$PIDFILE")" 2>/dev/null || true
fi
pkill -x arecord 2>/dev/null || true
sleep 0.5

cd "$TR"
echo 0 > tracing_on
cp trace "$TRACE"
echo 0 > events/panasonic/enable 2>/dev/null || true
echo 0 > events/power/suspend_resume/enable 2>/dev/null || true
for p in exec_op exec_op_ret pm_notify; do
  echo "-:panasonic/$p" >> kprobe_events 2>/dev/null || true
done
echo > trace

START_WALL=$(awk -F= '$1=="start_time_wall"{print $2}' "$META")
START_ISO=$(python3 -c 'import datetime,sys; print(datetime.datetime.fromtimestamp(float(sys.argv[1])).astimezone().isoformat(timespec="seconds"))' "$START_WALL")
HWM=$(ls -d /sys/devices/panasonic_ec/hwmon/hwmon* | head -1)
{
  echo "=== post $TAG $(date -Is) ==="
  echo "AC=$(cat /sys/class/power_supply/AC/online) BAT=$(cat /sys/class/power_supply/BAT1/status) CAP=$(cat /sys/class/power_supply/BAT1/capacity)"
  echo "HWM=$HWM"
  for f in panasonic_ownership panasonic_heartbeat panasonic_curve pwm1 pwm1_enable power1_cap panasonic_pl1_w panasonic_pl2_w panasonic_vendor_perf panasonic_eple panasonic_cefm panasonic_pen1 panasonic_pen2 panasonic_errors; do
    printf '%s=' "$f"
    cat "$HWM/$f" 2>/dev/null | tr '\n' ' '
    echo
  done
  echo "sv_state=$(cat /run/sv/state.json)"
  echo "module=$(grep '^panasonic_ec ' /proc/modules)"
  echo "=== journal kernel since $START_ISO ==="
  journalctl -k --since "$START_ISO" --no-pager -o short-iso-precise
  echo "=== journal logind since $START_ISO ==="
  journalctl -u systemd-logind --since "$START_ISO" --no-pager -o short-iso-precise
} > "$POST"

rm -f "$OUT/stageB_active_wrapper.pid" "$OUT/stageB_active_tag"
echo "=== stopped $TAG ==="
cat "$STOPMETA"
echo "tracing_on=$(cat "$TR/tracing_on") kprobe_lines=$(wc -l < "$TR/kprobe_events")"
pgrep -a arecord || echo "arecord: stopped"
ls -l "$TRACE" "$OUT/stageB_${TAG}_mic.raw" "$POST"
