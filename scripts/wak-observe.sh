#!/usr/bin/env bash
# WAK observation capture tool (strategy A).
#
# tracefs instances isolate trace buffers and event enable state, but dynamic
# kprobe definitions are global via the top-level kprobe_events file. This
# script never clears global trace, never changes global trace_clock, and only
# removes probe definitions it successfully created under its own wakobs_*
# group. --dry-run is purely static/read-only and does not claim kprobe
# registration is possible; use --probe-self-test for an explicit temporary
# registration + format check + cleanup pass (no tracing enabled, no suspend).
set -euo pipefail

TRACE_ROOT="${WAK_TRACE_ROOT:-/sys/kernel/debug/tracing}"
MODE=""
OUT=""
TAG=""

usage() {
  cat <<'EOF'
usage:
  wak-observe.sh --dry-run [--out DIR] [--tag TAG]
  wak-observe.sh --probe-self-test [--tag TAG]
  wak-observe.sh --enable --out DIR [--tag TAG]
  wak-observe.sh --stop --out DIR

Modes:
  --dry-run          static read-only path/arch/symbol/output checks only
  --probe-self-test  temporarily register this run's own probes, check format
                     fields, delete them, verify cleanup; no tracing enabled
  --enable           arm an isolated wakobs tracefs instance and probes
  --stop             copy instance trace, remove only created probes, verify

Environment:
  WAK_TRACE_ROOT     tracefs mount root (default /sys/kernel/debug/tracing)
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run|--probe-self-test|--enable|--stop)
      if [ -n "$MODE" ]; then
        echo "wak-observe: only one mode may be given" >&2
        exit 2
      fi
      MODE="${1#--}"
      shift
      ;;
    --out)
      [ $# -ge 2 ] || { echo "wak-observe: --out needs a directory" >&2; exit 2; }
      OUT="$2"
      shift 2
      ;;
    --tag)
      [ $# -ge 2 ] || { echo "wak-observe: --tag needs a value" >&2; exit 2; }
      TAG="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "wak-observe: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [ -z "$MODE" ]; then
  usage >&2
  exit 2
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RUNID="$(date +%Y%m%d_%H%M%S)_$$"
INSTANCE="wakobs_${RUNID}"
GROUP="wakobs_${RUNID}"
EVENTS=(ec_space ec_space_ret exec_op exec_op_ret pm_notify)
CREATED=()
STATE=""

state_get() {
  local key="$1" file="$2"
  awk -F= -v k="$key" '$1 == k { sub(/^[^=]*=/, ""); v = $0 } END { print v }' "$file"
}

# Atomically replace one key in the state file (never append duplicate keys).
state_set() {
  local key="$1" val="$2" tmp
  tmp="${STATE}.tmp.$$"
  if [ -f "$STATE" ]; then
    awk -F= -v k="$key" -v v="$val" '
      $1 == k { if (!done) { print k "=" v; done = 1 }; next }
      { print }
      END { if (!done) print k "=" v }
    ' "$STATE" > "$tmp"
  else
    printf '%s=%s\n' "$key" "$val" > "$tmp"
  fi
  mv "$tmp" "$STATE"
}

is_tracefs() {
  [ "$(stat -f -c %T "$TRACE_ROOT" 2>/dev/null || true)" = "tracefs" ]
}

load_state() {
  [ -n "$OUT" ] || { echo "wak-observe: --stop requires --out" >&2; exit 2; }
  STATE="$OUT/wakobs_state.env"
  [ -f "$STATE" ] || { echo "wak-observe: state file missing: $STATE" >&2; exit 1; }
  INSTANCE="$(state_get INSTANCE "$STATE")"
  GROUP="$(state_get GROUP "$STATE")"
  OUT="$(state_get OUT_DIR "$STATE")"
  STATE="$OUT/wakobs_state.env"
  CREATED=()
  local line
  line="$(state_get CREATED_PROBES "$STATE")"
  if [ -n "$line" ]; then
    read -r -a CREATED <<< "$line"
  fi
  if [ -z "$INSTANCE" ] || [ -z "$GROUP" ] || [ -z "$OUT" ]; then
    echo "wak-observe: malformed state file: $STATE" >&2
    exit 1
  fi
  case "$INSTANCE" in wakobs_*) ;; *) echo "wak-observe: refusing unexpected instance: $INSTANCE" >&2; exit 1 ;; esac
  case "$GROUP" in wakobs_*) ;; *) echo "wak-observe: refusing unexpected group: $GROUP" >&2; exit 1 ;; esac
}

probe_defs() {
  local group="$1"
  printf '%s\n' \
    "p:${group}/ec_space acpi_ec_space_handler function=%di:u32 addr=%si:u64 bits=%dx:u32 val=+0(%cx):u64" \
    "r:${group}/ec_space_ret acpi_ec_space_handler ret=\$retval:s32" \
    "p:${group}/exec_op panasonic_ec_exec_op kind=+0(%di):s32 arg=+4(%di):s32 reg=+8(%di):s32 lo=+12(%di):s32 hi=+16(%di):s32" \
    "r:${group}/exec_op_ret panasonic_ec_exec_op ret=\$retval:s32" \
    "p:${group}/pm_notify panasonic_ec_pm_notify action=%si:u64"
}

check_symbol() {
  local sym="$1"
  if [ ! -r "$TRACE_ROOT/available_filter_functions" ]; then
    echo "missing readable available_filter_functions" >&2
    return 1
  fi
  if ! grep -Eq "^${sym}( |$)" "$TRACE_ROOT/available_filter_functions"; then
    echo "symbol not probeable: $sym" >&2
    return 1
  fi
}

dry_run() {
  local ok=1
  [ -n "$OUT" ] || OUT="/tmp/opencode/wakobs-dryrun"
  echo "WAK OBSERVE DRY-RUN (static read-only checks; does not test kprobe registration)"
  echo "tracefs_root=$TRACE_ROOT"
  echo "instance=$INSTANCE"
  echo "probe_group=$GROUP"
  echo "out=$OUT"

  local arch
  arch="$(uname -m)"
  echo "arch=$arch"
  if [ "$arch" != "x86_64" ]; then
    echo "ERROR: %di/%si/%dx/%cx probe syntax is x86_64-specific" >&2
    ok=0
  fi
  if [ ! -d "$TRACE_ROOT" ]; then
    echo "ERROR: tracefs root missing: $TRACE_ROOT" >&2
    ok=0
  fi
  if [ ! -w "$TRACE_ROOT/kprobe_events" ]; then
    echo "ERROR: kprobe_events not writable: $TRACE_ROOT/kprobe_events" >&2
    ok=0
  fi
  if [ ! -d "$TRACE_ROOT/instances" ] || [ ! -w "$TRACE_ROOT/instances" ]; then
    echo "ERROR: instances directory missing/not writable: $TRACE_ROOT/instances" >&2
    ok=0
  fi
  if [ -e "$TRACE_ROOT/instances/$INSTANCE" ]; then
    echo "ERROR: instance already exists: $INSTANCE" >&2
    ok=0
  fi
  if [ -r "$TRACE_ROOT/available_filter_functions" ]; then
    for sym in acpi_ec_space_handler panasonic_ec_exec_op panasonic_ec_pm_notify; do
      if ! check_symbol "$sym"; then
        ok=0
      fi
    done
  else
    echo "ERROR: available_filter_functions not readable" >&2
    ok=0
  fi
  if [ ! -d "$TRACE_ROOT/events/power/suspend_resume" ]; then
    echo "ERROR: power/suspend_resume event missing" >&2
    ok=0
  fi
  if [ -r "$TRACE_ROOT/trace_clock" ]; then
    echo "global_trace_clock=$(cat "$TRACE_ROOT/trace_clock") (will not be modified)"
  else
    echo "ERROR: trace_clock not readable" >&2
    ok=0
  fi
  if [ -e "$TRACE_ROOT/kprobe_events" ] && grep -q "${GROUP}/" "$TRACE_ROOT/kprobe_events" 2>/dev/null; then
    echo "ERROR: probe group already present: $GROUP" >&2
    ok=0
  fi

  if [ -e "$OUT" ]; then
    if [ ! -d "$OUT" ] || [ ! -w "$OUT" ]; then
      echo "ERROR: output path not a writable directory: $OUT" >&2
      ok=0
    fi
  else
    local parent
    parent="$(dirname "$OUT")"
    if [ ! -d "$parent" ] || [ ! -w "$parent" ]; then
      echo "ERROR: output parent missing/not writable: $parent" >&2
      ok=0
    fi
  fi

  echo "planned_probes:"
  probe_defs "$GROUP" | sed 's/^/  /'
  echo "note: --enable briefly modifies global kprobe_events for the wakobs_* group only"
  echo "dry_run_status=$([ "$ok" -eq 1 ] && echo OK || echo FAILED)"
  [ "$ok" -eq 1 ]
}

format_has_fields() {
  local file="$1"; shift
  local field
  [ -r "$file" ] || return 1
  for field in "$@"; do
    if ! grep -Eq "^[[:space:]]*field:.*[[:space:]]${field};" "$file"; then
      echo "missing format field '$field' in $file" >&2
      return 1
    fi
  done
}

# Fake tracefs roots are used only by offline tests. Real tracefs manages event
# directories and kprobe_events lines itself, so simulation is never used there.
fake_event_register() {
  local ev="$1"
  local evdir="$TRACE_ROOT/events/$GROUP/$ev"
  mkdir -p "$evdir"
  printf '1\n' > "$evdir/id"
  : > "$evdir/enable"
  case "$ev" in
    ec_space)
      printf 'field:u32 function; offset:16; size:4; signed:0;\nfield:u64 addr; offset:24; size:8; signed:0;\nfield:u32 bits; offset:32; size:4; signed:0;\nfield:u64 val; offset:40; size:8; signed:0;\n' > "$evdir/format"
      ;;
    ec_space_ret|exec_op_ret)
      printf 'field:s32 ret; offset:16; size:4; signed:1;\n' > "$evdir/format"
      ;;
    exec_op)
      printf 'field:s32 kind; offset:16; size:4; signed:1;\nfield:s32 arg; offset:20; size:4; signed:1;\nfield:s32 reg; offset:24; size:4; signed:1;\nfield:s32 lo; offset:28; size:4; signed:1;\nfield:s32 hi; offset:32; size:4; signed:1;\n' > "$evdir/format"
      ;;
    pm_notify)
      printf 'field:u64 action; offset:16; size:8; signed:0;\n' > "$evdir/format"
      ;;
  esac
}

delete_probe() {
  local ev="$1"
  if ! grep -q "${GROUP}/${ev}[: ]" "$TRACE_ROOT/kprobe_events" 2>/dev/null; then
    return 0
  fi
  if is_tracefs; then
    echo "-:${GROUP}/${ev}" >> "$TRACE_ROOT/kprobe_events" 2>/dev/null || true
  else
    local tmp
    tmp="$(mktemp "${TMPDIR:-/tmp}/wakobs-kprobe.XXXXXX")"
    awk -v pat="[pr]:${GROUP}/${ev} " '$0 !~ ("^" pat) { print }' \
      "$TRACE_ROOT/kprobe_events" > "$tmp"
    if ! mv "$tmp" "$TRACE_ROOT/kprobe_events"; then
      rm -f "$tmp"
      return 1
    fi
    rm -rf "$TRACE_ROOT/events/$GROUP/$ev"
    rmdir "$TRACE_ROOT/events/$GROUP" 2>/dev/null || true
  fi
}

remove_instance() {
  local itr="$TRACE_ROOT/instances/$1"
  [ -d "$itr" ] || return 0
  if is_tracefs; then
    rmdir "$itr"
  else
    rm -f "$itr/trace" "$itr/trace_clock" "$itr/tracing_on" "$itr/trace_marker" 2>/dev/null || true
    if [ -L "$itr/events" ]; then
      rm -f "$itr/events"
    fi
    rmdir "$itr"
  fi
}

probe_self_test() {
  local ok=1
  echo "WAK OBSERVE PROBE SELF-TEST: temporary own probes only; no tracing, no suspend"
  if [ ! -w "$TRACE_ROOT/kprobe_events" ]; then
    echo "ERROR: kprobe_events not writable: $TRACE_ROOT/kprobe_events" >&2
    return 1
  fi
  if [ -e "$TRACE_ROOT/kprobe_events" ] && grep -q "${GROUP}/" "$TRACE_ROOT/kprobe_events" 2>/dev/null; then
    echo "ERROR: probe group already present: $GROUP" >&2
    return 1
  fi
  for sym in acpi_ec_space_handler panasonic_ec_exec_op panasonic_ec_pm_notify; do
    if ! check_symbol "$sym"; then
      return 1
    fi
  done

  local -a defs
  mapfile -t defs < <(probe_defs "$GROUP")
  local i ev def
  for i in "${!EVENTS[@]}"; do
    ev="${EVENTS[$i]}"
    def="${defs[$i]}"
    if grep -q "${GROUP}/${ev}[: ]" "$TRACE_ROOT/kprobe_events" 2>/dev/null; then
      echo "ERROR: probe already exists, refusing to overwrite: ${GROUP}/${ev}" >&2
      ok=0
      break
    fi
    if ! echo "$def" >> "$TRACE_ROOT/kprobe_events"; then
      echo "ERROR: failed to create probe: ${GROUP}/${ev}" >&2
      ok=0
      break
    fi
    CREATED+=("$ev")
    if ! is_tracefs; then
      fake_event_register "$ev"
    fi
    echo "created: ${GROUP}/${ev}"
  done

  if [ "$ok" -eq 1 ]; then
    format_has_fields "$TRACE_ROOT/events/$GROUP/ec_space/format" function addr bits val || ok=0
    format_has_fields "$TRACE_ROOT/events/$GROUP/ec_space_ret/format" ret || ok=0
    format_has_fields "$TRACE_ROOT/events/$GROUP/exec_op/format" kind arg reg lo hi || ok=0
    format_has_fields "$TRACE_ROOT/events/$GROUP/exec_op_ret/format" ret || ok=0
    format_has_fields "$TRACE_ROOT/events/$GROUP/pm_notify/format" action || ok=0
    for ev in "${CREATED[@]}"; do
      [ -r "$TRACE_ROOT/events/$GROUP/$ev/id" ] || { echo "missing event id: $ev" >&2; ok=0; }
    done
  fi

  for ev in "${CREATED[@]}"; do
    delete_probe "$ev"
  done
  local remain=0
  for ev in "${CREATED[@]}"; do
    if grep -q "${GROUP}/${ev}[: ]" "$TRACE_ROOT/kprobe_events" 2>/dev/null; then
      echo "ERROR: cleanup failed, probe still present: ${GROUP}/${ev}" >&2
      remain=1
    fi
  done
  if [ "$remain" -ne 0 ]; then
    ok=0
  fi
  echo "created_probes=${CREATED[*]}"
  echo "cleanup_verified=$([ "$remain" -eq 0 ] && echo yes || echo no)"
  echo "trace_enabled=no suspend_triggered=no"
  echo "probe_self_test_status=$([ "$ok" -eq 1 ] && echo OK || echo FAILED)"
  [ "$ok" -eq 1 ]
}

snapshot_state() {
  local file="$1" label="$2"
  local hwm=""
  local d
  for d in /sys/devices/panasonic_ec/hwmon/hwmon*; do
    if [ -r "$d/name" ] && [ "$(cat "$d/name" 2>/dev/null || true)" = "panasonic_ec" ]; then
      hwm="$d"
      break
    fi
  done
  {
    echo "=== $label $(date -Is) ==="
    if [ -r /sys/class/power_supply/AC/online ]; then
      echo "AC=$(cat /sys/class/power_supply/AC/online)"
    fi
    if [ -r /sys/class/power_supply/BAT1/status ]; then
      echo "BAT=$(cat /sys/class/power_supply/BAT1/status)"
    fi
    if [ -r /sys/class/power_supply/BAT1/capacity ]; then
      echo "CAP=$(cat /sys/class/power_supply/BAT1/capacity)"
    fi
    echo "HWM=$hwm"
    if [ -n "$hwm" ]; then
      local f
      for f in panasonic_ownership panasonic_heartbeat panasonic_curve pwm1 pwm1_enable power1_cap panasonic_pl1_w panasonic_pl2_w panasonic_vendor_perf panasonic_eple panasonic_cefm panasonic_pen1 panasonic_pen2 panasonic_errors; do
        printf '%s=' "$f"
        cat "$hwm/$f" 2>/dev/null | tr '\n' ' '
        echo
      done
    fi
    if [ -r /run/sv/state.json ]; then
      echo "sv_state=$(cat /run/sv/state.json)"
    fi
    if [ -r /proc/modules ]; then
      echo "module=$(grep '^panasonic_ec ' /proc/modules || true)"
    fi
    if [ -r /proc/kallsyms ]; then
      echo "new_symbol=$(grep 'panasonic_ec_suspend_handback' /proc/kallsyms | head -2 | tr '\n' ' ' || true)"
    fi
  } > "$file"
}

write_daemon_meta() {
  local meta="$1"
  local daemon_bin daemon_version daemon_sha daemon_pkg module_file module_version module_srcversion module_vermagic
  daemon_bin="$(command -v sv || true)"
  daemon_version=""
  daemon_sha=""
  daemon_pkg=""
  if [ -n "$daemon_bin" ] && [ -x "$daemon_bin" ]; then
    daemon_version="$("$daemon_bin" --version 2>/dev/null | head -1 || true)"
    daemon_sha="$(sha256sum "$daemon_bin" 2>/dev/null | awk '{print $1}' || true)"
  fi
  if command -v dpkg-query >/dev/null 2>&1; then
    daemon_pkg="$(dpkg-query -W -f='${Version}' sv 2>/dev/null || true)"
  fi
  module_file="$(modinfo -n panasonic_ec 2>/dev/null || true)"
  module_version="$(modinfo -F version panasonic_ec 2>/dev/null || true)"
  module_srcversion="$(modinfo -F srcversion panasonic_ec 2>/dev/null || true)"
  module_vermagic="$(modinfo -F vermagic panasonic_ec 2>/dev/null || true)"
  {
    echo "tag=${TAG}"
    echo "start_time_wall=$(date +%s.%N)"
    echo "start_monotonic=$(python3 -c 'import time; print("%.6f" % time.monotonic())')"
    echo "kernel_release=$(uname -r)"
    echo "tracefs_root=${TRACE_ROOT}"
    echo "instance=${INSTANCE}"
    echo "probe_group=${GROUP}"
    echo "daemon_bin=${daemon_bin}"
    echo "daemon_version=${daemon_version}"
    echo "daemon_bin_sha256=${daemon_sha}"
    echo "daemon_package_version=${daemon_pkg}"
    echo "daemon_source_head=$(git -C "$REPO_ROOT" rev-parse HEAD 2>/dev/null || true)"
    echo "module_file=${module_file}"
    echo "module_version=${module_version}"
    echo "module_srcversion=${module_srcversion}"
    echo "module_vermagic=${module_vermagic}"
  } >> "$meta"
}

cleanup_partial() {
  local ev
  for ev in "${CREATED[@]}"; do
    delete_probe "$ev" || true
  done
  if [ -n "$STATE" ] && [ -f "$STATE" ]; then
    state_set "STOPPED" "1"
  fi
  if [ -n "${INSTANCE:-}" ]; then
    remove_instance "$INSTANCE" 2>/dev/null || true
  fi
}

register_probe() {
  local ev="$1" def="$2"
  if grep -q "${GROUP}/${ev}[: ]" "$TRACE_ROOT/kprobe_events" 2>/dev/null; then
    echo "wak-observe: probe already exists, refusing to overwrite: ${GROUP}/${ev}" >&2
    return 1
  fi
  if ! echo "$def" >> "$TRACE_ROOT/kprobe_events"; then
    echo "wak-observe: failed to create probe: ${GROUP}/${ev}" >&2
    return 1
  fi
  CREATED+=("$ev")
  state_set "CREATED_PROBES" "${CREATED[*]}"
  if ! is_tracefs; then
    fake_event_register "$ev"
  fi
}

enable_capture() {
  [ -n "$OUT" ] || { echo "wak-observe: --enable requires --out" >&2; exit 2; }
  STATE="$OUT/wakobs_state.env"
  if [ -e "$STATE" ]; then
    echo "wak-observe: state already exists (use a new --out): $STATE" >&2
    exit 1
  fi
  if [ -e "$TRACE_ROOT/instances/$INSTANCE" ]; then
    echo "wak-observe: instance already exists: $INSTANCE" >&2
    exit 1
  fi

  mkdir -p "$OUT"
  : > "$STATE"
  state_set OUT_DIR "$OUT"
  state_set INSTANCE "$INSTANCE"
  state_set GROUP "$GROUP"
  state_set CREATED_PROBES ""
  state_set STOPPED 0

  trap 'rc=$?; trap - ERR; if [ "$rc" -ne 0 ]; then echo "wak-observe: enable failed; cleaning up created probes/instance" >&2; cleanup_partial; fi; exit "$rc"' ERR

  mkdir "$TRACE_ROOT/instances/$INSTANCE"
  local itr="$TRACE_ROOT/instances/$INSTANCE"
  if ! is_tracefs; then
    ln -s "$TRACE_ROOT/events" "$itr/events"
  fi
  local meta="$OUT/meta.txt"
  snapshot_state "$OUT/pre.txt" "pre $TAG"
  write_daemon_meta "$meta"

  local -a defs
  mapfile -t defs < <(probe_defs "$GROUP")
  local i ev def
  for i in "${!EVENTS[@]}"; do
    ev="${EVENTS[$i]}"
    def="${defs[$i]}"
    register_probe "$ev" "$def"
  done

  echo boot > "$itr/trace_clock"
  for ev in "${EVENTS[@]}"; do
    echo 1 > "$itr/events/$GROUP/$ev/enable"
  done
  if [ -d "$itr/events/power/suspend_resume" ]; then
    if ! echo 'action == "machine"' > "$itr/events/power/suspend_resume/filter" 2>/dev/null; then
      echo > "$itr/events/power/suspend_resume/filter" 2>/dev/null || true
    fi
    echo 1 > "$itr/events/power/suspend_resume/enable"
  fi
  echo > "$itr/trace"
  echo 1 > "$itr/tracing_on"

  local cal_wall cal_boot
  cal_wall="$(date +%s.%N)"
  cal_boot="$(python3 -c 'import time; print("%.6f" % time.clock_gettime(time.CLOCK_BOOTTIME))')"
  {
    echo "trace_clock=$(cat "$itr/trace_clock")"
    echo "cal_wall=${cal_wall}"
    echo "cal_boot=${cal_boot}"
  } >> "$meta"
  echo "cal wall=${cal_wall} boot=${cal_boot}" > "$itr/trace_marker"

  trap - ERR
  echo "=== armed WAK observation ==="
  echo "out=$OUT"
  echo "instance=$INSTANCE"
  echo "probe_group=$GROUP"
  echo "created_probes=${CREATED[*]}"
  echo "tracing_on=$(cat "$itr/tracing_on")"
  echo "trace_clock=$(cat "$itr/trace_clock")"
  echo "note: kprobe definitions were added to global kprobe_events under ${GROUP} only"
  echo "next: suspend/resume as authorized, then run: $0 --stop --out $OUT"
}

stop_capture() {
  load_state
  STATE="$OUT/wakobs_state.env"
  if [ "$(state_get STOPPED "$STATE")" = "1" ]; then
    echo "wak-observe: already stopped: $OUT"
    return 0
  fi

  local itr="$TRACE_ROOT/instances/$INSTANCE"
  local meta="$OUT/meta.txt"
  local stop_wall
  stop_wall="$(date +%s.%N)"
  if ! grep -q '^stop_time_wall=' "$meta" 2>/dev/null; then
    {
      echo "stop_time_wall=${stop_wall}"
      echo "stop_monotonic=$(python3 -c 'import time; print("%.6f" % time.monotonic())')"
    } >> "$meta"
  fi

  if [ -d "$itr" ]; then
    echo "stop wall=${stop_wall}" > "$itr/trace_marker" 2>/dev/null || true
    echo 0 > "$itr/tracing_on" 2>/dev/null || true
    cp "$itr/trace" "$OUT/trace.txt" 2>/dev/null || : > "$OUT/trace.txt"
  else
    # Retry after partial cleanup: keep the already-captured trace.
    [ -f "$OUT/trace.txt" ] || : > "$OUT/trace.txt"
  fi

  local ev
  for ev in "${CREATED[@]}"; do
    if [ -d "$itr/events/$GROUP/$ev" ]; then
      echo 0 > "$itr/events/$GROUP/$ev/enable" 2>/dev/null || true
    fi
  done
  if [ -d "$itr/events/power/suspend_resume" ]; then
    echo 0 > "$itr/events/power/suspend_resume/enable" 2>/dev/null || true
  fi

  # kprobe definitions are global; delete only definitions recorded as created.
  local cleanup_ok=1
  for ev in "${CREATED[@]}"; do
    delete_probe "$ev" || true
    if grep -q "${GROUP}/${ev}[: ]" "$TRACE_ROOT/kprobe_events" 2>/dev/null; then
      echo "wak-observe: cleanup failed, probe still present: ${GROUP}/${ev}" >&2
      cleanup_ok=0
    fi
  done
  if ! remove_instance "$INSTANCE" 2>/dev/null; then
    echo "wak-observe: warning: could not remove instance $INSTANCE" >&2
    cleanup_ok=0
  fi

  snapshot_state "$OUT/post.txt" "post $TAG"
  state_set CLEANUP_VERIFIED "$([ "$cleanup_ok" -eq 1 ] && echo yes || echo no)"
  if [ "$cleanup_ok" -eq 1 ]; then
    state_set STOPPED 1
  else
    # Keep STOPPED=0 so a later --stop can retry leftover probe/instance cleanup.
    state_set STOPPED 0
  fi
  echo "=== stopped WAK observation ==="
  echo "out=$OUT"
  echo "instance=$INSTANCE"
  echo "probe_group=$GROUP"
  echo "created_probes=${CREATED[*]}"
  echo "cleanup_verified=$([ "$cleanup_ok" -eq 1 ] && echo yes || echo no)"
  echo "trace=$OUT/trace.txt"
  [ "$cleanup_ok" -eq 1 ]
}

case "$MODE" in
  dry-run) dry_run ;;
  probe-self-test) probe_self_test ;;
  enable) enable_capture ;;
  stop) stop_capture ;;
esac
