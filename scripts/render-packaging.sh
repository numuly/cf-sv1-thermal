#!/bin/sh
# Render packaging templates from single-source version.env + shared DKMS blocks.
# Usage:
#   scripts/render-packaging.sh --render-all          # regenerate committed RPM/Arch outputs
#   scripts/render-packaging.sh --render-deb DIR      # render Debian control+maintainers into DIR
#   scripts/render-packaging.sh --check               # verify committed outputs match render
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
# shellcheck disable=SC1091
. "$ROOT/packaging/version.env"
VERSION=${VERSION:?missing VERSION in packaging/version.env}
REVISION=${REVISION:?missing REVISION in packaging/version.env}
SHARED="$ROOT/packaging/shared/dkms-cleanup.sh.in"
[ -f "$SHARED" ] || { echo "render-packaging: missing $SHARED" >&2; exit 1; }

extract_block() {
  name=$1
  awk -v n="$name" '
    $0 == "# @SV_DKMS:" n "@" {p=1; next}
    /^# @SV_DKMS:/ {if(p) exit}
    p {print}
  ' "$SHARED"
}

render_blocks() {
  # Replace @SV_DKMS_BLOCK:<name>@ markers with composed function blocks.
  # Uses python-free awk/sed; markers must appear alone on a line.
  in=$1
  out=$2
  tmpf="$out.tmp"
  cp "$in" "$tmpf"
  # build composed blocks in temp files
  bdir=$(mktemp -d)
  # assert: valid_version + assert_no_stale
  {
    extract_block valid_version
    extract_block assert_no_stale
  } > "$bdir/assert"
  # old: valid_version + check_current + remove_dkms_version + assert_no_stale + cleanup_old_dkms
  {
    extract_block valid_version
    extract_block check_current
    extract_block remove_dkms_version
    extract_block assert_no_stale
    extract_block cleanup_old_dkms
  } > "$bdir/old"
  # all: valid_version + check_current + remove_dkms_version + assert_no_stale + cleanup_all_dkms
  {
    extract_block valid_version
    extract_block check_current
    extract_block remove_dkms_version
    extract_block assert_no_stale
    extract_block cleanup_all_dkms
  } > "$bdir/all"
  # old_all: common + cleanup_old_dkms + cleanup_all_dkms (for single-file formats like Arch .install)
  {
    extract_block valid_version
    extract_block check_current
    extract_block remove_dkms_version
    extract_block assert_no_stale
    extract_block cleanup_old_dkms
    extract_block cleanup_all_dkms
  } > "$bdir/old_all"
  for name in assert old all old_all; do
    if grep -Fqx "@SV_DKMS_BLOCK:$name@" "$tmpf"; then
      awk -v b="$bdir/$name" -v m="@SV_DKMS_BLOCK:$name@" '
        $0 == m { while ((getline l < b) > 0) print l; close(b); next }
        { print }
      ' "$tmpf" > "$tmpf.2"
      mv -f "$tmpf.2" "$tmpf"
    fi
  done
  rm -rf "$bdir"
  mv -f "$tmpf" "$out"
}

render_deb() {
  dir=$1
  mkdir -p "$dir"
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$ROOT/packaging/deb/control.in" > "$dir/control"
  for f in preinst postinst prerm postrm; do
    sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$ROOT/packaging/deb/$f.in" > "$dir/$f"
    render_blocks "$ROOT/packaging/deb/$f.in" "$dir/$f"
    # re-apply version substitutions after block render (blocks have no placeholders, but be safe)
    sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$dir/$f" > "$dir/$f.v"
    mv -f "$dir/$f.v" "$dir/$f"
    chmod 0755 "$dir/$f"
  done
}

render_rpm() {
  out=$1
  render_blocks "$ROOT/packaging/rpm/sv.spec.in" "$out"
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$out" > "$out.v"
  mv -f "$out.v" "$out"
}

render_arch_install() {
  out=$1
  render_blocks "$ROOT/packaging/arch/sv.install.in" "$out"
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$out" > "$out.v"
  mv -f "$out.v" "$out"
}

render_arch_pkgbuild() {
  out=$1
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$ROOT/packaging/arch/PKGBUILD.in" > "$out"
}

check_one() {
  label=$1 expected=$2 actual=$3
  if ! diff -u "$expected" "$actual" >/dev/null 2>&1; then
    echo "render-packaging: MISMATCH: $label differs from canonical render" >&2
    diff -u "$expected" "$actual" >&2 || true
    return 1
  fi
  # no unsubstituted placeholders
  if grep -En '@(VERSION|REVISION|SV_DKMS_BLOCK:[a-z_]+)@' "$actual" >/dev/null 2>&1; then
    echo "render-packaging: MISMATCH: $label contains unsubstituted placeholders" >&2
    return 1
  fi
  return 0
}

cmd=${1:-}
case "$cmd" in
  --render-deb)
    dir=${2:?"usage: render-packaging.sh --render-deb DIR"}
    render_deb "$dir"
    ;;
  --render-all)
    render_rpm "$ROOT/packaging/rpm/sv.spec"
    render_arch_install "$ROOT/packaging/arch/sv.install"
    render_arch_pkgbuild "$ROOT/packaging/arch/PKGBUILD"
    echo "render-packaging: rendered rpm/arch outputs from templates"
    ;;
  --check)
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT HUP INT TERM
    render_rpm "$tmp/sv.spec"
    render_arch_install "$tmp/sv.install"
    render_arch_pkgbuild "$tmp/PKGBUILD"
    rc=0
    check_one "packaging/rpm/sv.spec" "$tmp/sv.spec" "$ROOT/packaging/rpm/sv.spec" || rc=1
    check_one "packaging/arch/sv.install" "$tmp/sv.install" "$ROOT/packaging/arch/sv.install" || rc=1
    check_one "packaging/arch/PKGBUILD" "$tmp/PKGBUILD" "$ROOT/packaging/arch/PKGBUILD" || rc=1
    # deb rendered check
    render_deb "$tmp/deb"
    for f in preinst postinst prerm postrm; do
      if grep -En '@(VERSION|REVISION|SV_DKMS_BLOCK:[a-z_]+)@' "$tmp/deb/$f" >/dev/null 2>&1; then
        echo "render-packaging: MISMATCH: rendered deb $f has unsubstituted placeholders" >&2
        rc=1
      fi
    done
    # ensure no duplicate helper definitions within a single rendered maintainer script
    for f in "$tmp/deb/preinst" "$tmp/deb/postinst" "$tmp/deb/prerm" "$tmp/deb/postrm"; do
      for fn in valid_version check_current remove_dkms_version assert_no_stale cleanup_old_dkms cleanup_all_dkms; do
        c=$(grep -Fc "${fn}()" "$f" || true)
        if [ "$c" -gt 1 ]; then
          echo "render-packaging: MISMATCH: $(basename $f) defines ${fn}() $c times" >&2
          rc=1
        fi
      done
    done
    [ "$rc" -eq 0 ] || exit 1
    echo "render-packaging: OK (rpm/arch outputs match canonical render; deb renders clean)"
    ;;
  *)
    echo "usage: $0 --render-all|--render-deb DIR|--check" >&2
    exit 2
    ;;
esac
