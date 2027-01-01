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
set -Eeuo pipefail
umask 077

TRACE_ROOT=""
TRACE_MODE=""
FAKE_TRACE_ROOT=""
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
  wak-observe.sh <mode> --fake-trace-root DIR ...   (offline tests only)

Modes:
  --dry-run          static read-only path/arch/symbol/output checks only
  --probe-self-test  temporarily register this run's own probes, check format
                     fields, delete them, verify cleanup; no tracing enabled
  --enable           arm an isolated wakobs tracefs instance and probes
  --stop             copy instance trace, remove only created probes, verify

Options:
  --fake-trace-root  explicit offline fake tracefs root (never combined with
                     WAK_TRACE_ROOT; validated as a safe directory tree)

Environment:
  WAK_TRACE_ROOT     real tracefs mount root (default /sys/kernel/debug/tracing);
                     must be a real tracefs mount. For offline tests use
                     --fake-trace-root instead.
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
    --fake-trace-root)
      [ $# -ge 2 ] || { echo "wak-observe: --fake-trace-root needs a directory" >&2; exit 2; }
      if [ -n "$FAKE_TRACE_ROOT" ]; then
        echo "wak-observe: --fake-trace-root may only be given once" >&2
        exit 2
      fi
      FAKE_TRACE_ROOT="$2"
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

if [ -n "$FAKE_TRACE_ROOT" ]; then
  if [ -n "${WAK_TRACE_ROOT:-}" ]; then
    echo "wak-observe: --fake-trace-root cannot be combined with WAK_TRACE_ROOT" >&2
    exit 2
  fi
  TRACE_ROOT="$FAKE_TRACE_ROOT"
  TRACE_MODE="fake"
else
  TRACE_ROOT="${WAK_TRACE_ROOT:-/sys/kernel/debug/tracing}"
  TRACE_MODE="normal"
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RUNID="$(date +%Y%m%d_%H%M%S)_$$"
INSTANCE="wakobs_${RUNID}"
GROUP="wakobs_${RUNID}"
EVENTS=(ec_space ec_space_ret exec_op exec_op_ret pm_notify)
CREATED=()
STATE=""
TEMP_FILES=()

cleanup_temp_files() {
  local f
  for f in "${TEMP_FILES[@]}"; do
    [ -n "$f" ] || continue
    rm -f -- "$f" 2>/dev/null || true
  done
}
trap cleanup_temp_files EXIT

check_trace_path_components() {
  local p="$1" label="$2" prefix="" comp
  case "$p" in
    *$'\n'*) echo "wak-observe: $label contains newline" >&2; return 1 ;;
    /*) ;;
    *) echo "wak-observe: $label must be an absolute path: $p" >&2; return 1 ;;
  esac
  if [ "$p" = "/" ]; then
    echo "wak-observe: refusing filesystem root as $label: $p" >&2
    return 1
  fi
  local rest="${p#/}"
  local -a parts
  local IFS='/'
  read -r -a parts <<< "$rest"
  for comp in "${parts[@]}"; do
    [ -n "$comp" ] || continue
    case "$comp" in
      "."|"..") echo "wak-observe: refusing $label path containing '$comp': $p" >&2; return 1 ;;
    esac
    prefix="$prefix/$comp"
    if [ -L "$prefix" ]; then
      echo "wak-observe: refusing symlink in $label path: $prefix" >&2
      return 1
    fi
    if [ -e "$prefix" ]; then
      if [ ! -d "$prefix" ]; then
        echo "wak-observe: $label path component is not a directory: $prefix" >&2
        return 1
      fi
    else
      break
    fi
  done
  if [ ! -e "$p" ]; then
    echo "wak-observe: $label missing: $p" >&2
    return 1
  fi
  if [ -L "$p" ]; then
    echo "wak-observe: refusing symlink $label: $p" >&2
    return 1
  fi
  return 0
}

trace_path_owner_mode_ok() {
  local p="$1" label="$2" want_owner="$3" mode owner perm
  owner="$(stat -c %u -- "$p" 2>/dev/null)" || {
    echo "wak-observe: cannot stat $label owner: $p" >&2
    return 1
  }
  if [ "$owner" != "$want_owner" ]; then
    echo "wak-observe: $label must be owned by uid $want_owner (got $owner): $p" >&2
    return 1
  fi
  mode="$(stat -c %a -- "$p" 2>/dev/null)" || {
    echo "wak-observe: cannot stat $label mode: $p" >&2
    return 1
  }
  perm=$((8#$mode))
  if (( perm & 8#022 )); then
    echo "wak-observe: $label must not be group/other writable (mode=$mode): $p" >&2
    return 1
  fi
  return 0
}

validate_trace_entries() {
  local want_owner="$1" label="$2" kp="$TRACE_ROOT/kprobe_events" dir d
  if [ -L "$kp" ]; then
    echo "wak-observe: refusing symlink $label kprobe_events: $kp" >&2
    return 1
  fi
  if [ ! -f "$kp" ]; then
    echo "wak-observe: $label kprobe_events missing or not a regular file: $kp" >&2
    return 1
  fi
  trace_path_owner_mode_ok "$kp" "$label kprobe_events" "$want_owner" || return 1
  for d in instances events; do
    dir="$TRACE_ROOT/$d"
    if [ -L "$dir" ]; then
      echo "wak-observe: refusing symlink $label $d directory: $dir" >&2
      return 1
    fi
    if [ ! -d "$dir" ]; then
      echo "wak-observe: $label $d directory missing: $dir" >&2
      return 1
    fi
    trace_path_owner_mode_ok "$dir" "$label $d directory" "$want_owner" || return 1
  done
  return 0
}

validate_trace_root() {
  local root="$TRACE_ROOT" fstype
  if [ "$TRACE_MODE" = "fake" ]; then
    check_trace_path_components "$root" "--fake-trace-root" || return 1
    if [ ! -d "$root" ]; then
      echo "wak-observe: --fake-trace-root is not a directory: $root" >&2
      return 1
    fi
    trace_path_owner_mode_ok "$root" "--fake-trace-root" "$(id -u)" || return 1
    fstype="$(stat -f -c %T -- "$root" 2>/dev/null || true)"
    if [ "$fstype" = "tracefs" ]; then
      echo "wak-observe: --fake-trace-root must not point at a real tracefs mount: $root" >&2
      return 1
    fi
    validate_trace_entries "$(id -u)" "--fake-trace-root"
    return $?
  fi
  check_trace_path_components "$root" "TRACE_ROOT" || return 1
  if [ ! -d "$root" ]; then
    echo "wak-observe: TRACE_ROOT is not a directory: $root" >&2
    return 1
  fi
  trace_path_owner_mode_ok "$root" "TRACE_ROOT" 0 || return 1
  fstype="$(stat -f -c %T -- "$root" 2>/dev/null || true)"
  if [ "$fstype" != "tracefs" ]; then
    echo "wak-observe: TRACE_ROOT is not a real tracefs mount (type=${fstype:-unknown}): $root; use --fake-trace-root for offline tests" >&2
    return 1
  fi
  validate_trace_entries 0 "TRACE_ROOT"
}

resolve_out_path() {
  local raw="$1" p="" c resolved=""
  [ -n "$raw" ] || { echo "wak-observe: --out must not be empty" >&2; exit 2; }
  case "$raw" in
    *$'\n'*) echo "wak-observe: refusing --out path containing newline" >&2; exit 2 ;;
  esac
  if [ "${raw#/}" = "$raw" ]; then
    p="$(pwd)/${raw}"
  else
    p="$raw"
  fi
  local -a parts=()
  local -a raw_parts
  local IFS='/'
  read -r -a raw_parts <<< "$p"
  for c in "${raw_parts[@]}"; do
    case "$c" in
      ""|".") continue ;;
      "..") echo "wak-observe: refusing --out path containing '..': $raw" >&2; exit 2 ;;
      *) parts+=("$c") ;;
    esac
  done
  if [ "${#parts[@]}" -eq 0 ]; then
    echo "wak-observe: refusing filesystem root as --out: $raw" >&2
    exit 2
  fi
  for c in "${parts[@]}"; do
    resolved="$resolved/$c"
  done
  OUT="$resolved"
}

check_out_path_components() {
  local prefix="" comp
  local rest="${OUT#/}"
  local -a parts
  local IFS='/'
  read -r -a parts <<< "$rest"
  for comp in "${parts[@]}"; do
    [ -n "$comp" ] || continue
    prefix="$prefix/$comp"
    if [ -L "$prefix" ]; then
      echo "wak-observe: refusing symlink in --out path: $prefix" >&2
      return 1
    fi
    if [ -e "$prefix" ]; then
      if [ ! -d "$prefix" ]; then
        echo "wak-observe: --out path component is not a directory: $prefix" >&2
        return 1
      fi
    else
      break
    fi
  done
  return 0
}

validate_out_dir() {
  local d="${1:-$OUT}" mode owner
  if [ -L "$d" ]; then
    echo "wak-observe: refusing symlink output directory: $d" >&2
    return 1
  fi
  if [ ! -d "$d" ]; then
    echo "wak-observe: output path is not a directory: $d" >&2
    return 1
  fi
  mode="$(stat -c %a -- "$d" 2>/dev/null)" || {
    echo "wak-observe: cannot stat output directory: $d" >&2
    return 1
  }
  owner="$(stat -c %u -- "$d" 2>/dev/null)" || {
    echo "wak-observe: cannot stat output directory owner: $d" >&2
    return 1
  }
  if [ "$owner" != "$(id -u)" ]; then
    echo "wak-observe: output directory owner mismatch (owner=$owner): $d" >&2
    return 1
  fi
  if [ "$mode" != "700" ]; then
    echo "wak-observe: output directory must be 0700 (got $mode): $d" >&2
    return 1
  fi
  return 0
}

# Validate an existing output/state file without following symlinks.
# mode "600" requires exact 0600; mode "any" requires regular file, current
# owner, nlink==1, and no group/other permission bits. Missing files are
# accepted only in "any" mode so callers can decide whether creation is allowed.
check_output_file_safe() {
  local f="$1" need_mode="${2:-any}" owner nlink mode perm
  if [ -L "$f" ]; then
    echo "wak-observe: refusing symlink output file: $f" >&2
    return 1
  fi
  if [ ! -e "$f" ]; then
    if [ "$need_mode" = "600" ]; then
      echo "wak-observe: missing required state/output file: $f" >&2
      return 1
    fi
    return 0
  fi
  if [ ! -f "$f" ]; then
    echo "wak-observe: refusing non-regular output file: $f" >&2
    return 1
  fi
  owner="$(stat -c %u -- "$f" 2>/dev/null)" || {
    echo "wak-observe: cannot stat output file owner: $f" >&2
    return 1
  }
  nlink="$(stat -c %h -- "$f" 2>/dev/null)" || {
    echo "wak-observe: cannot stat output file link count: $f" >&2
    return 1
  }
  mode="$(stat -c %a -- "$f" 2>/dev/null)" || {
    echo "wak-observe: cannot stat output file mode: $f" >&2
    return 1
  }
  if [ "$owner" != "$(id -u)" ]; then
    echo "wak-observe: output file owner mismatch (owner=$owner): $f" >&2
    return 1
  fi
  if [ "$nlink" != "1" ]; then
    echo "wak-observe: refusing hard-linked output file (nlink=$nlink): $f" >&2
    return 1
  fi
  if [ "$need_mode" = "600" ]; then
    if [ "$mode" != "600" ]; then
      echo "wak-observe: output file must be 0600 (got $mode): $f" >&2
      return 1
    fi
  else
    perm=$((8#$mode))
    if (( (perm & 8#077) != 0 )); then
      echo "wak-observe: output file has group/other permissions (mode=$mode): $f" >&2
      return 1
    fi
  fi
  return 0
}

# Install an already-written 0600 temp file at target via atomic rename.
install_out_temp() {
  local tmp="$1" target="$2" need_mode="${3:-any}"
  if [ -L "$target" ]; then
    echo "wak-observe: refusing symlink output target: $target" >&2
    rm -f -- "$tmp"
    return 1
  fi
  if [ -e "$target" ]; then
    if ! check_output_file_safe "$target" "$need_mode"; then
      rm -f -- "$tmp"
      return 1
    fi
  fi
  if ! chmod 0600 -- "$tmp"; then
    rm -f -- "$tmp"
    return 1
  fi
  if ! mv -f -- "$tmp" "$target"; then
    echo "wak-observe: failed to install output file: $target" >&2
    rm -f -- "$tmp"
    return 1
  fi
  return 0
}

prepare_enable_out() {
  [ -n "$OUT" ] || { echo "wak-observe: --enable requires --out" >&2; exit 2; }
  check_out_path_components || exit 1
  if [ -e "$OUT" ] || [ -L "$OUT" ]; then
    validate_out_dir "$OUT" || exit 1
  else
    local parent
    parent="$(dirname -- "$OUT")"
    if [ -L "$parent" ] || [ ! -d "$parent" ]; then
      echo "wak-observe: refusing --out parent missing or unsafe: $parent" >&2
      exit 1
    fi
    if ! mkdir -m 0700 -- "$OUT"; then
      echo "wak-observe: failed to create output directory: $OUT" >&2
      exit 1
    fi
    validate_out_dir "$OUT" || exit 1
  fi
  local f
  for f in wakobs_state.env pre.txt meta.txt trace.txt post.txt; do
    if [ -L "$OUT/$f" ] || [ -e "$OUT/$f" ]; then
      echo "wak-observe: refusing existing output path for new capture: $OUT/$f" >&2
      exit 1
    fi
  done
}

prepare_stop_out() {
  [ -n "$OUT" ] || { echo "wak-observe: --stop requires --out" >&2; exit 2; }
  check_out_path_components || exit 1
  if [ ! -e "$OUT" ] && [ ! -L "$OUT" ]; then
    echo "wak-observe: output directory missing: $OUT" >&2
    exit 1
  fi
  validate_out_dir "$OUT" || exit 1
}

state_get() {
  local key="$1" file="$2"
  awk -F= -v k="$key" '$1 == k { sub(/^[^=]*=/, ""); v = $0 } END { print v }' "$file"
}

# Atomically replace one key in the state file using a verified 0600 temp file.
state_set() {
  local key="$1" val="$2" tmp
  if [ -L "$STATE" ]; then
    echo "wak-observe: refusing symlink state file: $STATE" >&2
    return 1
  fi
  if [ -e "$STATE" ]; then
    check_output_file_safe "$STATE" 600 || return 1
  fi
  if ! tmp="$(mktemp -- "$OUT/.wakobs.XXXXXX")"; then
    echo "wak-observe: failed to create secure temp state file in $OUT" >&2
    return 1
  fi
  TEMP_FILES+=("$tmp")
  if [ -e "$STATE" ]; then
    if ! awk -F= -v k="$key" -v v="$val" '
      $1 == k { if (!done) { print k "=" v; done = 1 }; next }
      { print }
      END { if (!done) print k "=" v }
    ' "$STATE" > "$tmp"; then
      rm -f -- "$tmp"
      return 1
    fi
  else
    if ! printf '%s=%s\n' "$key" "$val" > "$tmp"; then
      rm -f -- "$tmp"
      return 1
    fi
  fi
  if ! install_out_temp "$tmp" "$STATE" 600; then
    return 1
  fi
  return 0
}

is_tracefs() {
  [ "$(stat -f -c %T "$TRACE_ROOT" 2>/dev/null || true)" = "tracefs" ]
}

load_state() {
  STATE="$OUT/wakobs_state.env"
  if [ -L "$STATE" ]; then
    echo "wak-observe: refusing symlink state file: $STATE" >&2
    exit 1
  fi
  if [ ! -e "$STATE" ]; then
    echo "wak-observe: state file missing: $STATE" >&2
    exit 1
  fi
  check_output_file_safe "$STATE" 600 || exit 1
  local inst group outdir line tok
  inst="$(state_get INSTANCE "$STATE")"
  group="$(state_get GROUP "$STATE")"
  outdir="$(state_get OUT_DIR "$STATE")"
  if [ -z "$inst" ] || [ -z "$group" ] || [ -z "$outdir" ]; then
    echo "wak-observe: malformed state file: $STATE" >&2
    exit 1
  fi
  if [[ ! "$inst" =~ ^wakobs_[A-Za-z0-9_]+$ ]]; then
    echo "wak-observe: refusing unexpected instance: $inst" >&2
    exit 1
  fi
  if [[ ! "$group" =~ ^wakobs_[A-Za-z0-9_]+$ ]]; then
    echo "wak-observe: refusing unexpected group: $group" >&2
    exit 1
  fi
  if [ "$outdir" != "$OUT" ]; then
    echo "wak-observe: refusing state OUT_DIR mismatch: $outdir (expected $OUT)" >&2
    exit 1
  fi
  INSTANCE="$inst"
  GROUP="$group"
  CREATED=()
  line="$(state_get CREATED_PROBES "$STATE")"
  if [ -n "$line" ]; then
    read -r -a CREATED <<< "$line"
    for tok in "${CREATED[@]}"; do
      case "$tok" in
        ec_space|ec_space_ret|exec_op|exec_op_ret|pm_notify) ;;
        *) echo "wak-observe: refusing unexpected CREATED_PROBES token: $tok" >&2; exit 1 ;;
      esac
    done
  fi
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

  if ! check_out_path_components; then
    echo "ERROR: unsafe output path: $OUT" >&2
    ok=0
  fi
  if [ -L "$OUT" ]; then
    echo "ERROR: output path is a symlink: $OUT" >&2
    ok=0
  elif [ -e "$OUT" ]; then
    if ! validate_out_dir "$OUT"; then
      echo "ERROR: unsafe output directory: $OUT" >&2
      ok=0
    else
      local f
      for f in wakobs_state.env pre.txt meta.txt trace.txt post.txt; do
        if [ -L "$OUT/$f" ]; then
          echo "ERROR: output file is a symlink: $OUT/$f" >&2
          ok=0
        fi
      done
    fi
  else
    local parent
    parent="$(dirname -- "$OUT")"
    if [ -L "$parent" ] || [ ! -d "$parent" ] || [ ! -w "$parent" ]; then
      echo "ERROR: output parent missing/unsafe/not writable: $parent" >&2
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
  local d tmp
  for d in /sys/devices/panasonic_ec/hwmon/hwmon*; do
    if [ -r "$d/name" ] && [ "$(cat "$d/name" 2>/dev/null || true)" = "panasonic_ec" ]; then
      hwm="$d"
      break
    fi
  done
  if ! tmp="$(mktemp -- "$OUT/.wakobs.XXXXXX")"; then
    echo "wak-observe: failed to create temp snapshot file in $OUT" >&2
    return 1
  fi
  TEMP_FILES+=("$tmp")
  if ! {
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
  } > "$tmp"; then
    rm -f -- "$tmp"
    return 1
  fi
  install_out_temp "$tmp" "$file" any || return 1
  return 0
}

append_lines_to_out_file() {
  local target="$1" mode="$2"; shift 2
  if [ -L "$target" ]; then
    echo "wak-observe: refusing symlink output file: $target" >&2
    return 1
  fi
  if [ -e "$target" ]; then
    check_output_file_safe "$target" "$mode" || return 1
  fi
  local tmp line
  if ! tmp="$(mktemp -- "$OUT/.wakobs.XXXXXX")"; then
    echo "wak-observe: failed to create secure temp file in $OUT" >&2
    return 1
  fi
  TEMP_FILES+=("$tmp")
  if [ -e "$target" ]; then
    if ! cat -- "$target" > "$tmp"; then
      rm -f -- "$tmp"
      return 1
    fi
  fi
  for line in "$@"; do
    if ! printf '%s\n' "$line" >> "$tmp"; then
      rm -f -- "$tmp"
      return 1
    fi
  done
  install_out_temp "$tmp" "$target" "$mode" || return 1
  return 0
}

write_daemon_meta() {
  local meta="$1" tmp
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
  if ! tmp="$(mktemp -- "$OUT/.wakobs.XXXXXX")"; then
    echo "wak-observe: failed to create temp metadata file in $OUT" >&2
    return 1
  fi
  TEMP_FILES+=("$tmp")
  if ! {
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
  } > "$tmp"; then
    rm -f -- "$tmp"
    return 1
  fi
  install_out_temp "$tmp" "$meta" any || return 1
  return 0
}

instance_present() {
  local itr="$TRACE_ROOT/instances/$1"
  [ -e "$itr" ] || [ -L "$itr" ]
}

cleanup_error_summary() {
  printf '%s' "$1" | tr '\r\n' '  ' | cut -c1-300
}

# Cleanup after an initialization failure (ERR trap path). Always attempts both
# probe deletion and instance removal, verifies both, and records the verified
# result in state. STOPPED=1 is written only when both checks pass.
cleanup_partial() {
  local ev fail=0 errs="" summary
  for ev in "${CREATED[@]}"; do
    if ! delete_probe "$ev"; then
      echo "wak-observe: cleanup_partial: failed to delete probe: ${GROUP}/${ev}" >&2
      errs="${errs:+$errs; }delete_probe_failed:${ev}"
      fail=1
    fi
    if grep -q "${GROUP}/${ev}[: ]" "$TRACE_ROOT/kprobe_events" 2>/dev/null; then
      echo "wak-observe: cleanup_partial: probe still present: ${GROUP}/${ev}" >&2
      errs="${errs:+$errs; }probe_remaining:${ev}"
      fail=1
    fi
  done
  if [ -n "${INSTANCE:-}" ]; then
    if ! remove_instance "$INSTANCE" 2>/dev/null; then
      echo "wak-observe: cleanup_partial: failed to remove instance: $INSTANCE" >&2
      errs="${errs:+$errs; }remove_instance_failed:${INSTANCE}"
      fail=1
    fi
    if instance_present "$INSTANCE"; then
      echo "wak-observe: cleanup_partial: instance still present: $INSTANCE" >&2
      errs="${errs:+$errs; }instance_remaining:${INSTANCE}"
      fail=1
    fi
  fi
  if [ -n "$STATE" ] && { [ -e "$STATE" ] || [ -L "$STATE" ]; }; then
    if [ "$fail" -eq 0 ]; then
      if ! state_set CLEANUP_ERROR ""; then
        echo "wak-observe: cleanup_partial: failed to clear CLEANUP_ERROR" >&2
        fail=1
      fi
      if [ "$fail" -eq 0 ] && ! state_set CLEANUP_VERIFIED yes; then
        echo "wak-observe: cleanup_partial: failed to record CLEANUP_VERIFIED" >&2
        fail=1
      fi
      if [ "$fail" -eq 0 ] && ! state_set STOPPED 1; then
        echo "wak-observe: cleanup_partial: failed to record STOPPED=1" >&2
        fail=1
      fi
      if [ "$fail" -ne 0 ]; then
        state_set CLEANUP_VERIFIED no >/dev/null 2>&1 || true
        state_set STOPPED 0 >/dev/null 2>&1 || true
      fi
    else
      summary="$(cleanup_error_summary "$errs")"
      [ -n "$summary" ] || summary="cleanup_failed"
      if ! state_set CLEANUP_ERROR "$summary"; then
        echo "wak-observe: cleanup_partial: failed to record CLEANUP_ERROR" >&2
      fi
      if ! state_set CLEANUP_VERIFIED no; then
        echo "wak-observe: cleanup_partial: failed to record CLEANUP_VERIFIED=no" >&2
      fi
      if ! state_set STOPPED 0; then
        echo "wak-observe: cleanup_partial: failed to record STOPPED=0" >&2
      fi
    fi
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
  prepare_enable_out
  STATE="$OUT/wakobs_state.env"
  if [ -e "$TRACE_ROOT/instances/$INSTANCE" ] || [ -L "$TRACE_ROOT/instances/$INSTANCE" ]; then
    echo "wak-observe: instance already exists: $INSTANCE" >&2
    exit 1
  fi

  state_set OUT_DIR "$OUT" || exit 1
  state_set INSTANCE "$INSTANCE" || exit 1
  state_set GROUP "$GROUP" || exit 1
  state_set CREATED_PROBES "" || exit 1
  state_set STOPPED 0 || exit 1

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
  if ! append_lines_to_out_file "$meta" any \
    "trace_clock=$(cat "$itr/trace_clock")" \
    "cal_wall=${cal_wall}" \
    "cal_boot=${cal_boot}"; then
    echo "wak-observe: failed to append calibration metadata: $meta" >&2
    return 1
  fi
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

validate_stop_targets() {
  local f
  for f in meta.txt trace.txt post.txt; do
    check_output_file_safe "$OUT/$f" any || return 1
  done
  return 0
}

instance_trace_source_error() {
  local src="$1/trace"
  if [ -L "$src" ]; then
    printf 'refusing symlink instance trace: %s' "$src"
    return 0
  fi
  if [ ! -e "$src" ]; then
    printf 'instance trace missing: %s' "$src"
    return 0
  fi
  if [ ! -f "$src" ]; then
    printf 'instance trace is not a regular file: %s' "$src"
    return 0
  fi
  return 0
}

fail_capture() {
  local msg="$1" summary
  summary="$(cleanup_error_summary "$msg")"
  [ -n "$summary" ] || summary="capture_failed"
  echo "wak-observe: trace capture failed: $msg" >&2
  if ! state_set CAPTURE_ERROR "$summary"; then
    echo "wak-observe: failed to record CAPTURE_ERROR" >&2
  fi
  if ! state_set TRACE_CAPTURED no; then
    echo "wak-observe: failed to record TRACE_CAPTURED=no" >&2
  fi
  if ! state_set CLEANUP_VERIFIED no; then
    echo "wak-observe: failed to record CLEANUP_VERIFIED=no" >&2
  fi
  if ! state_set STOPPED 0; then
    echo "wak-observe: failed to record STOPPED=0" >&2
  fi
  return 1
}

stop_capture() {
  prepare_stop_out
  load_state
  STATE="$OUT/wakobs_state.env"
  validate_stop_targets || {
    echo "wak-observe: refusing unsafe output target(s) in $OUT" >&2
    exit 1
  }
  if [ "$(state_get STOPPED "$STATE")" = "1" ]; then
    echo "wak-observe: already stopped: $OUT"
    return 0
  fi

  local itr="$TRACE_ROOT/instances/$INSTANCE"
  local meta="$OUT/meta.txt"
  local trace_out="$OUT/trace.txt"
  local post_out="$OUT/post.txt"
  local source_err=""

  if [ -d "$itr" ]; then
    source_err="$(instance_trace_source_error "$itr")"
    if [ -n "$source_err" ]; then
      fail_capture "$source_err" || return 1
    fi
  fi

  local stop_wall
  stop_wall="$(date +%s.%N)"
  if ! grep -q '^stop_time_wall=' "$meta" 2>/dev/null; then
    if ! append_lines_to_out_file "$meta" any \
      "stop_time_wall=${stop_wall}" \
      "stop_monotonic=$(python3 -c 'import time; print("%.6f" % time.monotonic())')"; then
      echo "wak-observe: failed to update metadata: $meta" >&2
      return 1
    fi
  fi

  if [ -d "$itr" ]; then
    echo "stop wall=${stop_wall}" > "$itr/trace_marker" 2>/dev/null || true
    echo 0 > "$itr/tracing_on" 2>/dev/null || true
  fi

  local capture_status="no" tmp
  if [ -d "$itr" ]; then
    source_err="$(instance_trace_source_error "$itr")"
    if [ -n "$source_err" ]; then
      fail_capture "$source_err" || return 1
    fi
    if ! tmp="$(mktemp -- "$OUT/.wakobs.XXXXXX")"; then
      fail_capture "failed to create temp trace file in $OUT" || return 1
    fi
    TEMP_FILES+=("$tmp")
    if ! cat -- "$itr/trace" > "$tmp" 2>/dev/null; then
      rm -f -- "$tmp"
      fail_capture "failed to read instance trace: $itr/trace" || return 1
    fi
    if ! install_out_temp "$tmp" "$trace_out" any; then
      rm -f -- "$tmp" 2>/dev/null || true
      fail_capture "failed to install trace output: $trace_out" || return 1
    fi
    capture_status="yes"
  else
    if [ -e "$trace_out" ] || [ -L "$trace_out" ]; then
      # Retry after partial cleanup: keep the already-captured trace unchanged.
      capture_status="yes"
    else
      if ! tmp="$(mktemp -- "$OUT/.wakobs.XXXXXX")"; then
        fail_capture "failed to create temp trace file in $OUT" || return 1
      fi
      TEMP_FILES+=("$tmp")
      if ! install_out_temp "$tmp" "$trace_out" any; then
        rm -f -- "$tmp" 2>/dev/null || true
        fail_capture "failed to create empty trace output: $trace_out" || return 1
      fi
      capture_status="no"
    fi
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
  local cleanup_ok=1 cleanup_errs=""
  for ev in "${CREATED[@]}"; do
    if ! delete_probe "$ev"; then
      echo "wak-observe: cleanup failed to delete probe: ${GROUP}/${ev}" >&2
      cleanup_errs="${cleanup_errs:+$cleanup_errs; }delete_probe_failed:${ev}"
      cleanup_ok=0
    fi
    if grep -q "${GROUP}/${ev}[: ]" "$TRACE_ROOT/kprobe_events" 2>/dev/null; then
      echo "wak-observe: cleanup failed, probe still present: ${GROUP}/${ev}" >&2
      cleanup_errs="${cleanup_errs:+$cleanup_errs; }probe_remaining:${ev}"
      cleanup_ok=0
    fi
  done
  if ! remove_instance "$INSTANCE" 2>/dev/null; then
    echo "wak-observe: warning: could not remove instance $INSTANCE" >&2
    cleanup_errs="${cleanup_errs:+$cleanup_errs; }remove_instance_failed:${INSTANCE}"
    cleanup_ok=0
  fi
  if instance_present "$INSTANCE"; then
    echo "wak-observe: warning: instance still present: $INSTANCE" >&2
    cleanup_errs="${cleanup_errs:+$cleanup_errs; }instance_remaining:${INSTANCE}"
    cleanup_ok=0
  fi

  if ! snapshot_state "$post_out" "post $TAG"; then
    echo "wak-observe: failed to write post snapshot: $post_out" >&2
    return 1
  fi
  if ! state_set CAPTURE_ERROR ""; then
    return 1
  fi
  if ! state_set TRACE_CAPTURED "$capture_status"; then
    return 1
  fi
  if [ "$cleanup_ok" -eq 1 ]; then
    if ! state_set CLEANUP_ERROR ""; then
      return 1
    fi
    if ! state_set CLEANUP_VERIFIED yes; then
      return 1
    fi
    if ! state_set STOPPED 1; then
      return 1
    fi
  else
    local cleanup_summary
    cleanup_summary="$(cleanup_error_summary "$cleanup_errs")"
    [ -n "$cleanup_summary" ] || cleanup_summary="cleanup_failed"
    if ! state_set CLEANUP_ERROR "$cleanup_summary"; then
      return 1
    fi
    if ! state_set CLEANUP_VERIFIED no; then
      return 1
    fi
    # Keep STOPPED=0 so a later --stop can retry leftover probe/instance cleanup.
    if ! state_set STOPPED 0; then
      return 1
    fi
  fi
  echo "=== stopped WAK observation ==="
  echo "out=$OUT"
  echo "instance=$INSTANCE"
  echo "probe_group=$GROUP"
  echo "created_probes=${CREATED[*]}"
  echo "cleanup_verified=$([ "$cleanup_ok" -eq 1 ] && echo yes || echo no)"
  echo "trace_captured=$capture_status"
  echo "trace=$OUT/trace.txt"
  [ "$cleanup_ok" -eq 1 ]
}

validate_trace_root || exit 1

case "$MODE" in
  dry-run)
    [ -n "$OUT" ] || OUT="/tmp/opencode/wakobs-dryrun"
    resolve_out_path "$OUT"
    dry_run
    ;;
  probe-self-test) probe_self_test ;;
  enable)
    [ -n "$OUT" ] || { echo "wak-observe: --enable requires --out" >&2; exit 2; }
    resolve_out_path "$OUT"
    enable_capture
    ;;
  stop)
    [ -n "$OUT" ] || { echo "wak-observe: --stop requires --out" >&2; exit 2; }
    resolve_out_path "$OUT"
    stop_capture
    ;;
esac
