#!/bin/sh
# Render packaging templates from single-source version.env + shared DKMS blocks.
# Usage:
#   scripts/render-packaging.sh --render-all          # regenerate committed RPM/Arch outputs
#   scripts/render-packaging.sh --render-deb DIR      # render Debian control+maintainers into DIR
#   scripts/render-packaging.sh --check               # verify committed outputs match render
#
# Output safety: every output directory/file path is validated with no-follow
# checks (existing symlink path components, symlink/non-regular target files
# are rejected before anything is written). Content is rendered into private
# mktemp staging directories on the same filesystem, permissions/placeholder
# checks are applied there, and only then published with atomic renames.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
# shellcheck disable=SC1091
. "$ROOT/packaging/version.env"
VERSION=${VERSION:?missing VERSION in packaging/version.env}
REVISION=${REVISION:?missing REVISION in packaging/version.env}
SHARED="$ROOT/packaging/shared/dkms-cleanup.sh.in"
[ -f "$SHARED" ] || { echo "render-packaging: missing $SHARED" >&2; exit 1; }

WORK=$(mktemp -d) || { echo "render-packaging: cannot create private work directory" >&2; exit 1; }
CLEAN_LIST="$WORK/cleanup.list"
: > "$CLEAN_LIST"
track_temp() {
  printf '%s\n' "$1" >> "$CLEAN_LIST"
}
cleanup() {
  set +e
  if [ -f "$CLEAN_LIST" ]; then
    while IFS= read -r p; do
      [ -n "$p" ] || continue
      rm -rf -- "$p" 2>/dev/null
    done < "$CLEAN_LIST"
  fi
  rm -rf -- "$WORK" 2>/dev/null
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

# Reject any existing symlink component in the path (no-follow validation).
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
        echo "render-packaging: refusing parent-directory component in output path: $1" >&2
        return 1
        ;;
    esac
    if [ "$rsc_cur" = / ]; then
      rsc_cur="/$rsc_comp"
    else
      rsc_cur="$rsc_cur/$rsc_comp"
    fi
    if [ -L "$rsc_cur" ]; then
      echo "render-packaging: refusing symlink path component: $rsc_cur" >&2
      return 1
    fi
  done
  return 0
}

validate_output_dir() {
  vod=$1
  reject_symlink_components "$vod" || return 1
  if [ -L "$vod" ] || { [ -e "$vod" ] && [ ! -d "$vod" ]; }; then
    echo "render-packaging: refusing symlink or non-directory output directory: $vod" >&2
    return 1
  fi
  return 0
}

ensure_output_dir() {
  eod=$1
  validate_output_dir "$eod" || return 1
  if [ ! -d "$eod" ]; then
    (umask 022 && mkdir -p -- "$eod") || {
      echo "render-packaging: cannot create output directory: $eod" >&2
      return 1
    }
    validate_output_dir "$eod" || return 1
  fi
  [ -d "$eod" ] || { echo "render-packaging: output directory missing: $eod" >&2; return 1; }
  return 0
}

validate_output_file() {
  vof=$1
  reject_symlink_components "$vof" || return 1
  if [ -L "$vof" ] || { [ -e "$vof" ] && [ ! -f "$vof" ]; }; then
    echo "render-packaging: refusing symlink or non-regular output file: $vof" >&2
    return 1
  fi
  return 0
}

extract_block() {
  name=$1
  awk -v n="$name" '
    $0 == "# @SV_DKMS:" n "@" {p=1; next}
    /^# @SV_DKMS:/ {if(p) exit}
    p {print}
  ' "$SHARED"
}

# Render @SV_DKMS_BLOCK:<name>@ markers into a staging file (rbout must be a
# private temp path inside a validated/tracked staging directory or temp root).
render_blocks() {
  rbin=$1
  rbout=$2
  validate_output_file "$rbout" || return 1
  rbdir=$(dirname -- "$rbout")
  [ -d "$rbdir" ] || { echo "render-packaging: staging directory missing: $rbdir" >&2; return 1; }
  bdir=$(mktemp -d "$rbdir/.render-blocks.XXXXXX") || {
    echo "render-packaging: cannot create block work directory in $rbdir" >&2
    return 1
  }
  track_temp "$bdir"
  cp -- "$rbin" "$rbout" || return 1
  { extract_block valid_version; extract_block assert_no_stale; } > "$bdir/assert" || return 1
  {
    extract_block valid_version
    extract_block check_current
    extract_block remove_dkms_version
    extract_block assert_no_stale
    extract_block cleanup_old_dkms
  } > "$bdir/old" || return 1
  {
    extract_block valid_version
    extract_block check_current
    extract_block remove_dkms_version
    extract_block assert_no_stale
    extract_block cleanup_all_dkms
  } > "$bdir/all" || return 1
  {
    extract_block valid_version
    extract_block check_current
    extract_block remove_dkms_version
    extract_block assert_no_stale
    extract_block cleanup_old_dkms
    extract_block cleanup_all_dkms
  } > "$bdir/old_all" || return 1
  for name in assert old all old_all; do
    if grep -Fqx "@SV_DKMS_BLOCK:$name@" "$rbout"; then
      rep=$(mktemp "$bdir/rep.XXXXXX") || return 1
      awk -v b="$bdir/$name" -v m="@SV_DKMS_BLOCK:$name@" '
        $0 == m { while ((getline l < b) > 0) print l; close(b); next }
        { print }
      ' "$rbout" > "$rep" || return 1
      mv -f -- "$rep" "$rbout" || return 1
    fi
  done
  rm -rf -- "$bdir" || return 1
  return 0
}

# Render exact bytes of one file into a staging path inside a validated dir.
render_rpm_content() {
  rrc_out=$1
  validate_output_file "$rrc_out" || return 1
  render_blocks "$ROOT/packaging/rpm/sv.spec.in" "$rrc_out" || return 1
  rrc_dir=$(dirname -- "$rrc_out")
  rrc_tmp=$(mktemp "$rrc_dir/.render-sed.XXXXXX") || return 1
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$rrc_out" > "$rrc_tmp" || return 1
  mv -f -- "$rrc_tmp" "$rrc_out" || return 1
  return 0
}

render_arch_install_content() {
  rai_out=$1
  validate_output_file "$rai_out" || return 1
  render_blocks "$ROOT/packaging/arch/sv.install.in" "$rai_out" || return 1
  rai_dir=$(dirname -- "$rai_out")
  rai_tmp=$(mktemp "$rai_dir/.render-sed.XXXXXX") || return 1
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$rai_out" > "$rai_tmp" || return 1
  mv -f -- "$rai_tmp" "$rai_out" || return 1
  return 0
}

render_arch_pkgbuild_content() {
  rap_out=$1
  validate_output_file "$rap_out" || return 1
  rap_dir=$(dirname -- "$rap_out")
  rap_tmp=$(mktemp "$rap_dir/.render-sed.XXXXXX") || return 1
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$ROOT/packaging/arch/PKGBUILD.in" > "$rap_tmp" || return 1
  mv -f -- "$rap_tmp" "$rap_out" || return 1
  return 0
}

# Publish a staged file over target: re-validate target type, apply target
# mode (preserve existing regular file mode; defaults 0644), atomic rename.
publish_staged_file() {
  psf_src=$1
  psf_dst=$2
  psf_dst=$(normalize_abs_path "$psf_dst")
  validate_output_file "$psf_dst" || return 1
  if [ -f "$psf_dst" ] && [ ! -L "$psf_dst" ]; then
    psf_mode=$(stat -c '%a' "$psf_dst" 2>/dev/null) || {
      echo "render-packaging: cannot stat output file: $psf_dst" >&2
      return 1
    }
  else
    psf_mode=0644
  fi
  chmod "$psf_mode" "$psf_src" || return 1
  validate_output_file "$psf_dst" || return 1
  mv -fT -- "$psf_src" "$psf_dst" || {
    echo "render-packaging: cannot publish output file: $psf_dst" >&2
    return 1
  }
  return 0
}

render_deb() {
  rd_dir=$(normalize_abs_path "$1")
  validate_output_dir "$rd_dir" || return 1
  for f in control preinst postinst prerm postrm; do
    validate_output_file "$rd_dir/$f" || return 1
  done
  ensure_output_dir "$rd_dir" || return 1
  rd_stage=$(mktemp -d "$rd_dir/.render-staging.XXXXXX") || {
    echo "render-packaging: cannot create deb staging directory in $rd_dir" >&2
    return 1
  }
  track_temp "$rd_stage"
  mkdir -p -- "$rd_stage/work" || return 1
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$ROOT/packaging/deb/control.in" > "$rd_stage/control" || return 1
  chmod 0644 "$rd_stage/control" || return 1
  for f in preinst postinst prerm postrm; do
    sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$ROOT/packaging/deb/$f.in" > "$rd_stage/work/$f.step1" || return 1
    render_blocks "$rd_stage/work/$f.step1" "$rd_stage/work/$f.step2" || return 1
    # re-apply version substitutions after block render (blocks have no placeholders, but be safe)
    sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$rd_stage/work/$f.step2" > "$rd_stage/$f" || return 1
    chmod 0755 "$rd_stage/$f" || return 1
  done
  for f in control preinst postinst prerm postrm; do
    if grep -En '@(VERSION|REVISION|SV_DKMS_BLOCK:[a-z_]+)@' "$rd_stage/$f" >/dev/null 2>&1; then
      echo "render-packaging: error: rendered deb $f contains unsubstituted placeholders" >&2
      return 1
    fi
  done
  for f in control preinst postinst prerm postrm; do
    validate_output_file "$rd_dir/$f" || return 1
  done
  for f in control preinst postinst prerm postrm; do
    validate_output_file "$rd_dir/$f" || return 1
    mv -fT -- "$rd_stage/$f" "$rd_dir/$f" || {
      echo "render-packaging: cannot publish deb output: $rd_dir/$f" >&2
      return 1
    }
  done
  return 0
}

render_all() {
  ra_rpm="$ROOT/packaging/rpm/sv.spec"
  ra_arch_install="$ROOT/packaging/arch/sv.install"
  ra_pkgbuild="$ROOT/packaging/arch/PKGBUILD"
  validate_output_dir "$ROOT/packaging/rpm" || return 1
  validate_output_dir "$ROOT/packaging/arch" || return 1
  validate_output_file "$ra_rpm" || return 1
  validate_output_file "$ra_arch_install" || return 1
  validate_output_file "$ra_pkgbuild" || return 1
  ra_rpm_stage=$(mktemp -d "$ROOT/packaging/rpm/.render-staging.XXXXXX") || return 1
  track_temp "$ra_rpm_stage"
  ra_arch_stage=$(mktemp -d "$ROOT/packaging/arch/.render-staging.XXXXXX") || return 1
  track_temp "$ra_arch_stage"
  render_rpm_content "$ra_rpm_stage/sv.spec" || return 1
  render_arch_install_content "$ra_arch_stage/sv.install" || return 1
  render_arch_pkgbuild_content "$ra_arch_stage/PKGBUILD" || return 1
  for f in "$ra_rpm_stage/sv.spec" "$ra_arch_stage/sv.install" "$ra_arch_stage/PKGBUILD"; do
    if grep -En '@(VERSION|REVISION|SV_DKMS_BLOCK:[a-z_]+)@' "$f" >/dev/null 2>&1; then
      echo "render-packaging: error: rendered $(basename "$f") contains unsubstituted placeholders" >&2
      return 1
    fi
  done
  validate_output_file "$ra_rpm" || return 1
  validate_output_file "$ra_arch_install" || return 1
  validate_output_file "$ra_pkgbuild" || return 1
  publish_staged_file "$ra_rpm_stage/sv.spec" "$ra_rpm" || return 1
  publish_staged_file "$ra_arch_stage/sv.install" "$ra_arch_install" || return 1
  publish_staged_file "$ra_arch_stage/PKGBUILD" "$ra_pkgbuild" || return 1
  echo "render-packaging: rendered rpm/arch outputs from templates"
}

check_one() {
  label=$1 expected=$2 actual=$3
  if ! diff -u "$expected" "$actual" >/dev/null 2>&1; then
    echo "render-packaging: MISMATCH: $label differs from canonical render" >&2
    if ! diff -u "$expected" "$actual" >&2; then
      return 1
    fi
    return 1
  fi
  # no unsubstituted placeholders
  if grep -En '@(VERSION|REVISION|SV_DKMS_BLOCK:[a-z_]+)@' "$actual" >/dev/null 2>&1; then
    echo "render-packaging: MISMATCH: $label contains unsubstituted placeholders" >&2
    return 1
  fi
  return 0
}

check_render() {
  cr_tmp=$(mktemp -d) || { echo "render-packaging: cannot create check temp dir" >&2; exit 1; }
  track_temp "$cr_tmp"
  cr_committed_ok=1
  for rel in packaging/rpm/sv.spec packaging/arch/sv.install packaging/arch/PKGBUILD; do
    cr_file="$ROOT/$rel"
    if [ -L "$cr_file" ] || [ ! -f "$cr_file" ]; then
      echo "render-packaging: MISMATCH: $rel is missing, symlink or non-regular" >&2
      cr_committed_ok=0
    elif ! validate_output_file "$cr_file"; then
      cr_committed_ok=0
    fi
  done
  [ "$cr_committed_ok" -eq 1 ] || exit 1
  render_rpm_content "$cr_tmp/sv.spec" || exit 1
  render_arch_install_content "$cr_tmp/sv.install" || exit 1
  render_arch_pkgbuild_content "$cr_tmp/PKGBUILD" || exit 1
  rc=0
  check_one "packaging/rpm/sv.spec" "$cr_tmp/sv.spec" "$ROOT/packaging/rpm/sv.spec" || rc=1
  check_one "packaging/arch/sv.install" "$cr_tmp/sv.install" "$ROOT/packaging/arch/sv.install" || rc=1
  check_one "packaging/arch/PKGBUILD" "$cr_tmp/PKGBUILD" "$ROOT/packaging/arch/PKGBUILD" || rc=1
  # deb rendered check
  render_deb "$cr_tmp/deb" || exit 1
  for f in preinst postinst prerm postrm; do
    if grep -En '@(VERSION|REVISION|SV_DKMS_BLOCK:[a-z_]+)@' "$cr_tmp/deb/$f" >/dev/null 2>&1; then
      echo "render-packaging: MISMATCH: rendered deb $f has unsubstituted placeholders" >&2
      rc=1
    fi
  done
  # ensure no duplicate helper definitions within a single rendered maintainer script
  for f in "$cr_tmp/deb/preinst" "$cr_tmp/deb/postinst" "$cr_tmp/deb/prerm" "$cr_tmp/deb/postrm"; do
    for fn in valid_version check_current remove_dkms_version assert_no_stale cleanup_old_dkms cleanup_all_dkms; do
      c=$(grep -Fc "${fn}()" "$f" || true)
      if [ "$c" -gt 1 ]; then
        echo "render-packaging: MISMATCH: $(basename "$f") defines ${fn}() $c times" >&2
        rc=1
      fi
    done
  done
  [ "$rc" -eq 0 ] || exit 1
  echo "render-packaging: OK (rpm/arch outputs match canonical render; deb renders clean)"
}

cmd=${1:-}
case "$cmd" in
  --render-deb)
    dir=${2:?"usage: render-packaging.sh --render-deb DIR"}
    render_deb "$dir"
    ;;
  --render-all)
    render_all
    ;;
  --check)
    check_render
    ;;
  *)
    echo "usage: $0 --render-all|--render-deb DIR|--check" >&2
    exit 2
    ;;
esac
