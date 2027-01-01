#!/bin/sh
# Development-only offline .deb builder; not shipped in the package.
#
# Output safety: OUT and its parent path are validated with no-follow checks
# (symlink components, symlink/non-regular OUT are rejected). The package is
# built into a private mktemp directory in the output directory and published
# with an atomic rename (overwriting an existing regular file only).
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
# shellcheck disable=SC1091
. "$ROOT/packaging/version.env"
VERSION=${VERSION:?missing VERSION in packaging/version.env}
REVISION=${REVISION:?missing REVISION in packaging/version.env}
OUT=${1:-"$ROOT/ec/evidence/p6/menu-sv_${VERSION}_amd64.deb"}
RENDER="$ROOT/scripts/render-packaging.sh"

render_template() {
  src=$1
  dst=$2
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$src" > "$dst"
}

WORK=""
PUBTMPDIR=""
cleanup() {
  set +e
  if [ -n "$WORK" ]; then
    rm -rf -- "$WORK"
  fi
  if [ -n "$PUBTMPDIR" ]; then
    rm -rf -- "$PUBTMPDIR"
  fi
}
trap cleanup EXIT HUP INT TERM

normalize_abs_path() {
  nap=$1
  case "$nap" in
    /*) ;;
    *) nap="$(pwd)/$nap" ;;
  esac
  printf '%s\n' "$nap"
}

reject_symlink_components() {
  rsc=$1
  case "$rsc" in
    /*) ;;
    *) rsc="$(pwd)/$rsc" ;;
  esac
  rsc_rest=$rsc
  rsc_cur=""
  while [ -n "$rsc_rest" ]; do
    case "$rsc_rest" in
      /*)
        rsc_rest=${rsc_rest#/}
        rsc_cur=/
        continue
        ;;
    esac
    rsc_comp=${rsc_rest%%/*}
    if [ "$rsc_comp" = "$rsc_rest" ]; then
      rsc_rest=""
    else
      rsc_rest=${rsc_rest#*/}
    fi
    case "$rsc_comp" in
      ''|.) continue ;;
      ..)
        echo "build-deb: refusing parent-directory component in output path: $1" >&2
        return 1
        ;;
    esac
    if [ "$rsc_cur" = / ]; then
      rsc_cur="/$rsc_comp"
    else
      rsc_cur="$rsc_cur/$rsc_comp"
    fi
    if [ -L "$rsc_cur" ]; then
      echo "build-deb: refusing symlink path component: $rsc_cur" >&2
      return 1
    fi
  done
  return 0
}

validate_output_dir() {
  vod=$1
  reject_symlink_components "$vod" || return 1
  if [ -L "$vod" ] || { [ -e "$vod" ] && [ ! -d "$vod" ]; }; then
    echo "build-deb: refusing symlink or non-directory output directory: $vod" >&2
    return 1
  fi
  return 0
}

ensure_output_dir() {
  eod=$1
  validate_output_dir "$eod" || return 1
  if [ ! -d "$eod" ]; then
    (umask 022 && mkdir -p -- "$eod") || {
      echo "build-deb: cannot create output directory: $eod" >&2
      return 1
    }
    validate_output_dir "$eod" || return 1
  fi
  [ -d "$eod" ] || { echo "build-deb: output directory missing: $eod" >&2; return 1; }
  return 0
}

validate_output_file() {
  vof=$1
  reject_symlink_components "$vof" || return 1
  if [ -L "$vof" ] || { [ -e "$vof" ] && [ ! -f "$vof" ]; }; then
    echo "build-deb: refusing symlink or non-regular output file: $vof" >&2
    return 1
  fi
  return 0
}

if [ "${1:-}" = "--render-dir" ]; then
  dir=${2:?"usage: build-deb.sh --render-dir DIR"}
  # render-packaging.sh performs no-follow validation of DIR and each target
  # file and publishes atomically from private staging; failures leave targets
  # unchanged.
  sh "$RENDER" --render-deb "$dir"
  exit 0
fi

OUT_ABS=$(normalize_abs_path "$OUT")
validate_output_file "$OUT_ABS" || exit 1
ensure_output_dir "$(dirname -- "$OUT_ABS")" || exit 1
validate_output_file "$OUT_ABS" || exit 1

(
  cd "$ROOT/userspace"
  CARGO_NET_OFFLINE=true cargo build --offline --locked --release
)
WORK=$(mktemp -d) || { echo "build-deb: cannot create work directory" >&2; exit 1; }
STAGE="$WORK/pkg"
mkdir -p "$STAGE/DEBIAN"
install -D -m 0755 "$ROOT/userspace/target/release/sv" "$STAGE/usr/bin/sv"
for f in Makefile panasonic-ec.c panasonic-ec-core.h; do
  install -D -m 0644 "$ROOT/kernel/panasonic-ec/$f" "$STAGE/usr/src/panasonic-ec-$VERSION/$f"
done
install -D -m 0644 "$ROOT/packaging/dkms/dkms.conf" "$STAGE/usr/src/panasonic-ec-$VERSION/dkms.conf"
install -D -m 0644 "$ROOT/packaging/dkms/source.sha256" "$STAGE/usr/src/panasonic-ec-$VERSION/source.sha256"
install -D -m 0644 "$ROOT/systemd/sv.service" "$STAGE/usr/lib/systemd/system/sv.service"
install -D -m 0644 "$ROOT/systemd/sv.sysusers.conf" "$STAGE/usr/lib/sysusers.d/sv.conf"
install -D -m 0644 "$ROOT/systemd/sv.tmpfiles.conf" "$STAGE/usr/lib/tmpfiles.d/sv.conf"
install -D -m 0644 "$ROOT/systemd/modules-load.d/panasonic-ec.conf" "$STAGE/usr/lib/modules-load.d/panasonic-ec.conf"
install -D -m 0644 "$ROOT/systemd/70-panasonic-ec.rules" "$STAGE/usr/lib/udev/rules.d/70-panasonic-ec.rules"
install -D -m 0644 "$ROOT/systemd/50-sv.preset" "$STAGE/usr/lib/systemd/system-preset/50-sv.preset"
install -D -m 0644 "$ROOT/packaging/deb/sv.default" "$STAGE/etc/default/sv"
install -D -m 0644 "$ROOT/systemd/config.toml" "$STAGE/etc/sv/config.toml"
install -D -m 0644 "$ROOT/packaging/README.md" "$STAGE/usr/share/doc/sv/README.md"
install -D -m 0644 "$ROOT/systemd/config.toml" "$STAGE/usr/share/doc/sv/config.toml.default"
sh "$RENDER" --render-deb "$STAGE/DEBIAN"
install -D -m 0644 "$ROOT/packaging/deb/conffiles" "$STAGE/DEBIAN/conffiles"
OUT_DIR=$(dirname -- "$OUT_ABS")
ensure_output_dir "$OUT_DIR" || exit 1
validate_output_file "$OUT_ABS" || exit 1
PUBTMPDIR=$(mktemp -d "$OUT_DIR/.sv-deb-build.XXXXXX") || {
  echo "build-deb: cannot create publication temp directory in $OUT_DIR" >&2
  exit 1
}
TMP_OUT="$PUBTMPDIR/sv_${VERSION}_${REVISION}_amd64.deb"
dpkg-deb --root-owner-group --build "$STAGE" "$TMP_OUT"
[ -f "$TMP_OUT" ] && [ ! -L "$TMP_OUT" ] || {
  echo "build-deb: built package missing or not a regular file: $TMP_OUT" >&2
  exit 1
}
validate_output_dir "$OUT_DIR" || exit 1
validate_output_file "$OUT_ABS" || exit 1
mv -fT -- "$TMP_OUT" "$OUT_ABS" || {
  echo "build-deb: cannot publish package output: $OUT_ABS" >&2
  exit 1
}
