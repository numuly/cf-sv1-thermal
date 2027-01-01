# RPM packaging skeleton (static-checked only in the offline gate; rpmbuild is
# not installed). Stage the listed artifacts in %{_sourcedir} before building.
%global debug_package %{nil}
%global kver %(uname -r)

Name:           sv
Version:        2.1.4
Release:        1%{?dist}
Summary:        Panasonic CF-SV1 thermal and power governor
License:        GPL-2.0-only
BuildArch:      x86_64
Requires:       systemd
Requires:       dkms
Recommends:     kernel-devel
Recommends:     mokutil

%description
Non-privileged userspace daemon and CLI for Panasonic CF-SV1 thermal and
power control, with an out-of-tree kernel module, systemd/udev rules and
intent-file based power control.

%install
install -D -m 0755 %{_sourcedir}/sv %{buildroot}%{_bindir}/sv
install -D -m 0644 %{_sourcedir}/Makefile %{buildroot}/usr/src/panasonic-ec-%{version}/Makefile
install -D -m 0644 %{_sourcedir}/panasonic-ec.c %{buildroot}/usr/src/panasonic-ec-%{version}/panasonic-ec.c
install -D -m 0644 %{_sourcedir}/panasonic-ec-core.h %{buildroot}/usr/src/panasonic-ec-%{version}/panasonic-ec-core.h
install -D -m 0644 %{_sourcedir}/dkms.conf %{buildroot}/usr/src/panasonic-ec-%{version}/dkms.conf
install -D -m 0644 %{_sourcedir}/source.sha256 %{buildroot}/usr/src/panasonic-ec-%{version}/source.sha256
install -D -m 0644 %{_sourcedir}/sv.service %{buildroot}/usr/lib/systemd/system/sv.service
install -D -m 0644 %{_sourcedir}/sv.sysusers.conf %{buildroot}/usr/lib/sysusers.d/sv.conf
install -D -m 0644 %{_sourcedir}/sv.tmpfiles.conf %{buildroot}/usr/lib/tmpfiles.d/sv.conf
install -D -m 0644 %{_sourcedir}/modules-load.conf %{buildroot}/usr/lib/modules-load.d/panasonic-ec.conf
install -D -m 0644 %{_sourcedir}/70-panasonic-ec.rules %{buildroot}/usr/lib/udev/rules.d/70-panasonic-ec.rules
install -D -m 0644 %{_sourcedir}/50-sv.preset %{buildroot}/usr/lib/systemd/system-preset/50-sv.preset
install -D -m 0644 %{_sourcedir}/sv.default %{buildroot}/etc/default/sv
install -D -m 0644 %{_sourcedir}/config.toml %{buildroot}/etc/sv/config.toml
install -D -m 0644 %{_sourcedir}/README.md %{buildroot}/usr/share/doc/sv/README.md
install -D -m 0644 %{_sourcedir}/config.toml %{buildroot}/usr/share/doc/sv/config.toml.default

%files
%defattr(-,root,root,-)
%attr(0755,root,root) %{_bindir}/sv
%attr(0644,root,root) /usr/src/panasonic-ec-%{version}/Makefile
%attr(0644,root,root) /usr/src/panasonic-ec-%{version}/panasonic-ec.c
%attr(0644,root,root) /usr/src/panasonic-ec-%{version}/panasonic-ec-core.h
%attr(0644,root,root) /usr/src/panasonic-ec-%{version}/dkms.conf
%attr(0644,root,root) /usr/src/panasonic-ec-%{version}/source.sha256
%attr(0644,root,root) /usr/lib/systemd/system/sv.service
%attr(0644,root,root) /usr/lib/sysusers.d/sv.conf
%attr(0644,root,root) /usr/lib/tmpfiles.d/sv.conf
%attr(0644,root,root) /usr/lib/modules-load.d/panasonic-ec.conf
%attr(0644,root,root) /usr/lib/systemd/system-preset/50-sv.preset
%attr(0644,root,root) /usr/lib/udev/rules.d/70-panasonic-ec.rules
%attr(0644,root,root) %config(noreplace) /etc/default/sv
%attr(0644,root,root) %config(noreplace) /etc/sv/config.toml
%attr(0644,root,root) /usr/share/doc/sv/README.md
%attr(0644,root,root) /usr/share/doc/sv/config.toml.default

%pre -p /bin/sh
set -e
fail() {
    echo "sv pre: $*" >&2
    exit 1
}
DKMS_PKG=panasonic-ec
CURRENT="%{version}"
SRC_ROOT=/usr/src
DKMS_BASE="/var/lib/dkms/$DKMS_PKG"
valid_version() {
  printf '%s' "$1" | grep -Eq '^[0-9]+(\.[0-9]+)+$'
}
check_current() {
  valid_version "$CURRENT" || fail "invalid/unrendered DKMS version '$CURRENT'"
}
remove_dkms_version() {
  ver=$1
  src="$SRC_ROOT/$DKMS_PKG-$ver"
  tree="$DKMS_BASE/$ver"
  if [ -e "$src" ] || [ -L "$src" ]; then
    if [ -L "$src" ] || [ ! -d "$src" ]; then
      fail "refusing to clean unexpected DKMS source path: $src"
    fi
  fi
  if [ -e "$tree" ] || [ -L "$tree" ]; then
    if [ -L "$tree" ] || [ ! -d "$tree" ]; then
      fail "refusing to clean unexpected DKMS tree path: $tree"
    fi
  fi
  if [ -d "$src" ] && command -v dkms >/dev/null 2>&1; then
    if dkms status -m "$DKMS_PKG" -v "$ver" 2>/dev/null | grep -Fq "$DKMS_PKG/$ver"; then
      dkms remove -m "$DKMS_PKG" -v "$ver" --all || fail "dkms remove $DKMS_PKG/$ver failed"
    fi
  fi
  if [ -d "$tree" ]; then
    rm -rf -- "$tree" || fail "cannot remove DKMS tree $tree"
  fi
  if [ -d "$src" ]; then
    rm -rf -- "$src" || fail "cannot remove DKMS source $src"
  fi
}
assert_no_stale() {
  keep=${1:-0}
  if [ -e "$DKMS_BASE" ] || [ -L "$DKMS_BASE" ]; then
    if [ -L "$DKMS_BASE" ] || [ ! -d "$DKMS_BASE" ]; then
      fail "refusing unexpected DKMS base path: $DKMS_BASE"
    fi
    for entry in "$DKMS_BASE"/*; do
      [ -e "$entry" ] || [ -L "$entry" ] || continue
      name=${entry##*/}
      case "$name" in kernel-*) continue ;; esac
      if ! valid_version "$name"; then continue; fi
      if [ "$keep" = 1 ] && [ "$name" = "$CURRENT" ]; then continue; fi
      fail "stale DKMS tree remains: $entry"
    done
  fi
  for entry in "$SRC_ROOT"/$DKMS_PKG-*; do
    [ -e "$entry" ] || [ -L "$entry" ] || continue
    name=${entry##*/}
    ver=${name#"$DKMS_PKG"-}
    if ! valid_version "$ver"; then continue; fi
    if [ "$keep" = 1 ] && [ "$ver" = "$CURRENT" ]; then continue; fi
    fail "stale DKMS source remains: $entry"
  done
  if command -v dkms >/dev/null 2>&1; then
    status_out=""
    if status_out="$(dkms status -m "$DKMS_PKG" 2>/dev/null)"; then :; else status_out=""; fi
    if [ -n "$status_out" ]; then
      while IFS= read -r line; do
        [ -n "$line" ] || continue
        case "$line" in "$DKMS_PKG/"*) ;; *) continue ;; esac
        ver=${line#"$DKMS_PKG"/}
        ver=${ver%%,*}
        if [ "$keep" = 1 ] && [ "$ver" = "$CURRENT" ]; then continue; fi
        if valid_version "$ver"; then
          fail "stale DKMS registration remains: $line"
        fi
      done <<EOF
$status_out
EOF
    fi
  fi
}
cleanup_old_dkms() {
  if [ -L "$SRC_ROOT" ]; then fail "refusing symlinked source root: $SRC_ROOT"; fi
  if [ -L /var/lib/dkms ]; then fail "refusing symlinked DKMS root: /var/lib/dkms"; fi
  if [ -e "$DKMS_BASE" ] || [ -L "$DKMS_BASE" ]; then
    if [ -L "$DKMS_BASE" ] || [ ! -d "$DKMS_BASE" ]; then
      fail "refusing unexpected DKMS base path: $DKMS_BASE"
    fi
    for entry in "$DKMS_BASE"/*; do
      [ -e "$entry" ] || [ -L "$entry" ] || continue
      name=${entry##*/}
      case "$name" in kernel-*) continue ;; esac
      if ! valid_version "$name"; then continue; fi
      if [ "$name" = "$CURRENT" ]; then continue; fi
      remove_dkms_version "$name"
    done
  fi
  for entry in "$SRC_ROOT"/$DKMS_PKG-*; do
    [ -e "$entry" ] || [ -L "$entry" ] || continue
    name=${entry##*/}
    ver=${name#"$DKMS_PKG"-}
    if ! valid_version "$ver"; then continue; fi
    if [ "$ver" = "$CURRENT" ]; then continue; fi
    remove_dkms_version "$ver"
  done
  assert_no_stale 1
}
check_current
cleanup_old_dkms
exit 0

%post -p /bin/sh
set -e
fail() {
    echo "sv post: $*" >&2
    echo 'sv post: repair hints: install kernel headers (e.g. apt install linux-headers-$(uname -r)); dkms autoinstall -m panasonic-ec; then reboot (panasonic_ec loads via modules-load.d); Secure Boot/MOK: mokutil --sb-state, mokutil --import /var/lib/dkms/mok.pub then reboot to enroll' >&2
    exit 1
}
DKMS_PKG=panasonic-ec
CURRENT="%{version}"
SRC_ROOT=/usr/src
DKMS_BASE="/var/lib/dkms/$DKMS_PKG"
valid_version() {
  printf '%s' "$1" | grep -Eq '^[0-9]+(\.[0-9]+)+$'
}
assert_no_stale() {
  keep=${1:-0}
  if [ -e "$DKMS_BASE" ] || [ -L "$DKMS_BASE" ]; then
    if [ -L "$DKMS_BASE" ] || [ ! -d "$DKMS_BASE" ]; then
      fail "refusing unexpected DKMS base path: $DKMS_BASE"
    fi
    for entry in "$DKMS_BASE"/*; do
      [ -e "$entry" ] || [ -L "$entry" ] || continue
      name=${entry##*/}
      case "$name" in kernel-*) continue ;; esac
      if ! valid_version "$name"; then continue; fi
      if [ "$keep" = 1 ] && [ "$name" = "$CURRENT" ]; then continue; fi
      fail "stale DKMS tree remains: $entry"
    done
  fi
  for entry in "$SRC_ROOT"/$DKMS_PKG-*; do
    [ -e "$entry" ] || [ -L "$entry" ] || continue
    name=${entry##*/}
    ver=${name#"$DKMS_PKG"-}
    if ! valid_version "$ver"; then continue; fi
    if [ "$keep" = 1 ] && [ "$ver" = "$CURRENT" ]; then continue; fi
    fail "stale DKMS source remains: $entry"
  done
  if command -v dkms >/dev/null 2>&1; then
    status_out=""
    if status_out="$(dkms status -m "$DKMS_PKG" 2>/dev/null)"; then :; else status_out=""; fi
    if [ -n "$status_out" ]; then
      while IFS= read -r line; do
        [ -n "$line" ] || continue
        case "$line" in "$DKMS_PKG/"*) ;; *) continue ;; esac
        ver=${line#"$DKMS_PKG"/}
        ver=${ver%%,*}
        if [ "$keep" = 1 ] && [ "$ver" = "$CURRENT" ]; then continue; fi
        if valid_version "$ver"; then
          fail "stale DKMS registration remains: $line"
        fi
      done <<EOF
$status_out
EOF
    fi
  fi
}
skip_try_restart() {
    echo "sv post: notice: $1; skipping try-restart; reboot required" >&2
}
dkms_source_matches() {
    src_dir="/usr/src/panasonic-ec-$CURRENT"
    [ -f "$src_dir/dkms.conf" ] || return 1
    [ -f "$src_dir/source.sha256" ] || return 1
    grep -Fq 'PACKAGE_NAME="panasonic-ec"' "$src_dir/dkms.conf" || return 1
    grep -Fq "PACKAGE_VERSION=\"$CURRENT\"" "$src_dir/dkms.conf" || return 1
    ( cd "$src_dir" && sha256sum -c --quiet source.sha256 ) >/dev/null 2>&1 || return 1
    return 0
}
upgrade_try_restart() {
    if ! systemctl is-active --quiet sv.service; then
        echo "sv post: note: sv.service is not active; skipping upgrade try-restart" >&2
        return 0
    fi
    kver="$(uname -r)"
    if [ ! -d /sys/module/panasonic_ec ]; then
        skip_try_restart "panasonic_ec module not loaded while sv.service is active; install headers/DKMS module (dkms autoinstall -m panasonic-ec) then restart sv.service"
        return 0
    fi
    loaded_src=""
    if [ -f /sys/module/panasonic_ec/srcversion ]; then
        if ! loaded_src="$(cat /sys/module/panasonic_ec/srcversion 2>/dev/null)"; then loaded_src=""; fi
    fi
    loaded_src="$(printf '%s' "$loaded_src" | tr -d '[:space:]')"
    disk_src=""
    modpath=""
    vermagic=""
    modname=""
    if ! disk_src="$(modinfo -k "$kver" -F srcversion panasonic_ec 2>/dev/null)"; then disk_src=""; fi
    if ! modpath="$(modinfo -k "$kver" -F filename panasonic_ec 2>/dev/null)"; then modpath=""; fi
    if ! vermagic="$(modinfo -k "$kver" -F vermagic panasonic_ec 2>/dev/null)"; then vermagic=""; fi
    if ! modname="$(modinfo -k "$kver" -F name panasonic_ec 2>/dev/null)"; then modname=""; fi
    disk_src="$(printf '%s' "$disk_src" | tr -d '[:space:]')"
    if [ -z "$loaded_src" ] || [ -z "$disk_src" ] || [ "$loaded_src" != "$disk_src" ]; then
        skip_try_restart "loaded panasonic_ec module (srcversion=${loaded_src:-unknown}) does not match on-disk module for kernel $kver (srcversion=${disk_src:-unknown})"
        return 0
    fi
    case "$vermagic" in
        *"$kver"*) ;;
        *)
            skip_try_restart "module vermagic mismatch or unknown for kernel $kver (${vermagic:-unknown})"
            return 0
            ;;
    esac
    if [ "$modname" != "panasonic_ec" ] || [ -z "$modpath" ] || [ ! -f "$modpath" ]; then
        skip_try_restart "on-disk module file/name not confirmed for kernel $kver (path=${modpath:-unknown} name=${modname:-unknown})"
        return 0
    fi
    if ! dkms_source_matches; then
        skip_try_restart "DKMS source for $CURRENT missing or inconsistent with dkms.conf/source.sha256 under /usr/src/panasonic-ec-$CURRENT; reinstall package or repair source"
        return 0
    fi
    if ! systemctl try-restart sv.service; then
        echo "sv post: warning: try-restart of sv.service failed; service may be inactive/failed with firmware safe; no restart loop; inspect 'sv status' and 'sv doctor'; repair: start sv.service (or rollback package) after checking 'sv doctor'; reboot required if service stays failed" >&2
        return 0
    fi
    echo "sv post: upgrade try-restart of active sv.service completed (module srcversion $disk_src matches); verify with 'sv doctor'" >&2
    return 0
}
read_auto_enable() {
    auto_setting=default
    auto_value_shown=""
    [ -f /etc/default/sv ] || return 0
    while IFS= read -r raw_line || [ -n "$raw_line" ]; do
        line="$(printf '%s' "$raw_line" | tr -d '\r')"
        line="${line#"${line%%[![:space:]]*}"}"
        line="${line%"${line##*[![:space:]]}"}"
        [ -n "$line" ] || continue
        case "$line" in '#'*) continue ;; esac
        case "$line" in
            export[[:space:]]*)
                line="${line#export}"
                line="${line#"${line%%[![:space:]]*}"}"
                ;;
        esac
        case "$line" in
            *=*) ;;
            *) continue ;;
        esac
        name="${line%%=*}"
        value="${line#*=}"
        name="${name%"${name##*[![:space:]]}"}"
        [ "$name" = "AUTO_ENABLE_CLOSED_LOOP" ] || continue
        value="${value#"${value%%[![:space:]]*}"}"
        value="${value%"${value##*[![:space:]]}"}"
        if [ -z "$value" ]; then
            auto_setting=invalid
            auto_value_shown=""
            continue
        fi
        quote_ok=1
        case "$value" in
            \"*\")
                inner="${value#\"}"
                inner="${inner%\"}"
                case "$inner" in *\"*) quote_ok=0 ;; esac
                value="$inner"
                ;;
            \'*\')
                inner="${value#\'}"
                inner="${inner%\'}"
                case "$inner" in *\'*) quote_ok=0 ;; esac
                value="$inner"
                ;;
            \"*|\'*)
                quote_ok=0
                ;;
        esac
        if [ "$quote_ok" != 1 ]; then
            auto_setting=invalid
            auto_value_shown="$value"
            continue
        fi
        case "$value" in
            yes) auto_setting=yes; auto_value_shown="yes" ;;
            no) auto_setting=no; auto_value_shown="no" ;;
            *) auto_setting=invalid; auto_value_shown="$value" ;;
        esac
    done < /etc/default/sv
    return 0
}
# Canonical root-only mode intent: /etc/sv/mode (0644 root:root).
# /etc/sv must be a real root-owned directory with group/other write disabled.
mode_warn() { echo "sv post: warning: $*" >&2; }

mode_dir_ok() {
  md_dir=/etc/sv
  if [ -L "$md_dir" ] || [ ! -d "$md_dir" ]; then
    return 1
  fi
  if ! md_perm="$(LC_ALL=C stat -c '%a' "$md_dir" 2>/dev/null)"; then
    return 1
  fi
  if ! md_owner="$(LC_ALL=C stat -c '%u' "$md_dir" 2>/dev/null)"; then
    return 1
  fi
  [ "$md_owner" = "0" ] || return 1
  case "$md_perm" in
    ''|*[!0-7]*) return 1 ;;
  esac
  [ $((0$md_perm & 0022)) -eq 0 ] || return 1
  return 0
}

# Stage in /etc/sv with mktemp (unpredictable, 0600), then chown root:root +
# chmod 0644 and publish with no-replace hard link. Never replaces an existing
# target, never follows symlinks and always removes the temporary file.
mode_stage_publish() {
  msp_content="$1"
  if ! msp_tmp="$(mktemp -- /etc/sv/.sv-mode.XXXXXX 2>/dev/null)"; then
    mode_warn "cannot create temporary mode intent file in /etc/sv"
    return 1
  fi
  if [ -L "$msp_tmp" ] || [ ! -f "$msp_tmp" ]; then
    mode_warn "temporary mode intent path is not a regular file: $msp_tmp"
    rm -f -- "$msp_tmp" || mode_warn "cannot remove $msp_tmp"
    return 1
  fi
  if ! chmod 0600 -- "$msp_tmp"; then
    mode_warn "chmod 0600 $msp_tmp failed"
    rm -f -- "$msp_tmp" || mode_warn "cannot remove $msp_tmp"
    return 1
  fi
  if ! printf '%s\n' "$msp_content" > "$msp_tmp"; then
    mode_warn "cannot write $msp_tmp"
    rm -f -- "$msp_tmp" || mode_warn "cannot remove $msp_tmp"
    return 1
  fi
  if ! chown root:root "$msp_tmp"; then
    mode_warn "chown root:root $msp_tmp failed"
    rm -f -- "$msp_tmp" || mode_warn "cannot remove $msp_tmp"
    return 1
  fi
  if ! chmod 0644 -- "$msp_tmp"; then
    mode_warn "chmod 0644 $msp_tmp failed"
    rm -f -- "$msp_tmp" || mode_warn "cannot remove $msp_tmp"
    return 1
  fi
  if ln -- "$msp_tmp" /etc/sv/mode 2>/dev/null; then
    rm -f -- "$msp_tmp" || mode_warn "cannot remove $msp_tmp"
    return 0
  fi
  rm -f -- "$msp_tmp" || mode_warn "cannot remove $msp_tmp"
  if [ -e /etc/sv/mode ] || [ -L /etc/sv/mode ]; then
    return 2
  fi
  mode_warn "atomic publish of /etc/sv/mode failed"
  return 1
}

# Validate /var/lib before quarantining legacy: root-owned non-symlink dir,
# group/other write disabled, same filesystem as /var/lib/sv. If not, legacy
# is never moved or read (daemon already ignores it; fail-closed).
mode_quarantine_parent_ok() {
  mqp_dir=/var/lib
  if [ -L "$mqp_dir" ] || [ ! -d "$mqp_dir" ]; then
    return 1
  fi
  if ! mqp_perm="$(LC_ALL=C stat -c '%a' "$mqp_dir" 2>/dev/null)"; then
    return 1
  fi
  if ! mqp_owner="$(LC_ALL=C stat -c '%u' "$mqp_dir" 2>/dev/null)"; then
    return 1
  fi
  [ "$mqp_owner" = "0" ] || return 1
  case "$mqp_perm" in
    ''|*[!0-7]*) return 1 ;;
  esac
  [ $((0$mqp_perm & 0022)) -eq 0 ] || return 1
  if [ -L /var/lib/sv ] || [ ! -d /var/lib/sv ]; then
    return 1
  fi
  mqp_dev="$(LC_ALL=C stat -c '%d' "$mqp_dir" 2>/dev/null)" || return 1
  mqp_sv_dev="$(LC_ALL=C stat -c '%d' /var/lib/sv 2>/dev/null)" || return 1
  [ -n "$mqp_dev" ] && [ "$mqp_dev" = "$mqp_sv_dev" ] || return 1
  return 0
}

# Restore a quarantined legacy entry without overwriting an existing legacy
# target. If restore cannot complete, warn and retain the quarantine path
# (never silently drop the setting).
mode_quarantine_restore() {
  mqr_file="$1"
  mqr_dir="$2"
  if mv -T -n -- "$mqr_file" /var/lib/sv/mode 2>/dev/null; then
    :
  fi
  if [ ! -e "$mqr_file" ] && [ ! -L "$mqr_file" ]; then
    if ! rmdir -- "$mqr_dir" 2>/dev/null; then
      mode_warn "cannot remove quarantine directory $mqr_dir"
    fi
    return 0
  fi
  if [ -e /var/lib/sv/mode ] || [ -L /var/lib/sv/mode ]; then
    mode_warn "cannot restore quarantined legacy mode to /var/lib/sv/mode (target exists); retained at $mqr_file"
  else
    mode_warn "cannot restore quarantined legacy mode to /var/lib/sv/mode; retained at $mqr_file"
  fi
  return 1
}

# Remove a quarantined regular file/symlink (rm -f never follows symlinks)
# and its empty quarantine directory.
mode_quarantine_discard() {
  mqd_file="$1"
  mqd_dir="$2"
  if ! rm -f -- "$mqd_file"; then
    mode_warn "cannot remove quarantined legacy entry $mqd_file"
    return 1
  fi
  if ! rmdir -- "$mqd_dir" 2>/dev/null; then
    mode_warn "cannot remove quarantine directory $mqd_dir"
  fi
  return 0
}

# Migrate/close legacy group-writable /var/lib/sv/mode (fresh + upgrade,
# idempotent) without a TOCTOU check-then-read on group-writable /var/lib/sv:
# atomically rename the legacy directory entry into a root-only 0700
# quarantine directory under /var/lib first, then inspect only the fixed
# quarantined object. Legacy symlinks are never followed; directories/special
# files are never read or removed recursively. Only a regular file owned by
# root uid 0 with group/other write bits clear, size <=64 bytes and content
# strictly sv/system (after trailing newline trim) is trusted and atomically
# published to /etc/sv/mode; untrusted entries are discarded with a warning.
migrate_legacy_mode() {
  ml_new=/etc/sv/mode
  ml_legacy=/var/lib/sv/mode
  if [ ! -e "$ml_legacy" ] && [ ! -L "$ml_legacy" ]; then
    return 0
  fi
  if ! mode_quarantine_parent_ok; then
    mode_warn "legacy /var/lib/sv/mode exists but /var/lib is not a root-owned non-symlink directory with group/other write disabled (or differs in device from /var/lib/sv); not moving or reading legacy; legacy retained"
    return 0
  fi
  if ! ml_qdir="$(mktemp -d -- /var/lib/.sv-mode-quarantine.XXXXXX 2>/dev/null)"; then
    mode_warn "cannot create quarantine directory for legacy /var/lib/sv/mode; legacy retained; not migrating"
    return 0
  fi
  if [ -L "$ml_qdir" ] || [ ! -d "$ml_qdir" ]; then
    mode_warn "quarantine path is not a regular directory: $ml_qdir; legacy retained; not migrating"
    if [ ! -d "$ml_qdir" ]; then
      rm -f -- "$ml_qdir" 2>/dev/null || mode_warn "cannot remove $ml_qdir"
    fi
    return 0
  fi
  if ! chmod 0700 -- "$ml_qdir"; then
    mode_warn "chmod 0700 $ml_qdir failed; legacy retained; not migrating"
    rmdir -- "$ml_qdir" 2>/dev/null || mode_warn "cannot remove quarantine directory $ml_qdir"
    return 0
  fi
  if ! chown root:root "$ml_qdir"; then
    mode_warn "chown root:root $ml_qdir failed; legacy retained; not migrating"
    rmdir -- "$ml_qdir" 2>/dev/null || mode_warn "cannot remove quarantine directory $ml_qdir"
    return 0
  fi
  if ! mv -T -- "$ml_legacy" "$ml_qdir/mode" 2>/dev/null; then
    if [ ! -e "$ml_legacy" ] && [ ! -L "$ml_legacy" ]; then
      :
    else
      mode_warn "cannot move legacy /var/lib/sv/mode into quarantine; legacy retained; not migrating"
    fi
    rmdir -- "$ml_qdir" 2>/dev/null || mode_warn "cannot remove quarantine directory $ml_qdir"
    return 0
  fi
  ml_qfile="$ml_qdir/mode"
  if [ ! -e "$ml_qfile" ] && [ ! -L "$ml_qfile" ]; then
    mode_warn "quarantined legacy mode missing after move; cleaning quarantine"
    rmdir -- "$ml_qdir" 2>/dev/null || mode_warn "cannot remove quarantine directory $ml_qdir"
    return 0
  fi
  if [ -L "$ml_qfile" ]; then
    if [ -e "$ml_new" ] || [ -L "$ml_new" ]; then
      echo "sv post: note: /etc/sv/mode already exists; keeping existing mode intent; discarding legacy symlink" >&2
    fi
    mode_warn "legacy /var/lib/sv/mode is a symlink; not following, not migrating; removed legacy symlink"
    ml_rc=0
    mode_quarantine_discard "$ml_qfile" "$ml_qdir" || ml_rc=$?
    return 0
  fi
  if [ -d "$ml_qfile" ] || { [ -e "$ml_qfile" ] && [ ! -f "$ml_qfile" ]; }; then
    mode_warn "legacy /var/lib/sv/mode is not a regular file; not reading/removing; restoring legacy entry"
    ml_rc=0
    mode_quarantine_restore "$ml_qfile" "$ml_qdir" || ml_rc=$?
    return 0
  fi
  if [ -e "$ml_new" ] || [ -L "$ml_new" ]; then
    echo "sv post: note: /etc/sv/mode already exists; keeping existing mode intent; removing legacy /var/lib/sv/mode" >&2
    ml_rc=0
    mode_quarantine_discard "$ml_qfile" "$ml_qdir" || ml_rc=$?
    return 0
  fi
  ml_reason=""
  ml_owner="$(LC_ALL=C stat -c '%u' "$ml_qfile" 2>/dev/null)" || ml_owner=""
  ml_perm="$(LC_ALL=C stat -c '%a' "$ml_qfile" 2>/dev/null)" || ml_perm=""
  ml_size="$(LC_ALL=C stat -c '%s' "$ml_qfile" 2>/dev/null)" || ml_size=""
  if [ "$ml_owner" != "0" ]; then
    ml_reason="owner uid=${ml_owner:-unknown} is not root"
  elif [ -z "$ml_perm" ]; then
    ml_reason="mode is unknown"
  else
    case "$ml_perm" in
      *[!0-7]*) ml_reason="mode ${ml_perm} is not a valid octal mode" ;;
    esac
    if [ -z "$ml_reason" ] && [ $((0$ml_perm & 0022)) -ne 0 ]; then
      ml_reason="mode ${ml_perm} is group/other writable"
    fi
  fi
  if [ -z "$ml_reason" ]; then
    case "$ml_size" in
      ''|*[!0-9]*) ml_reason="size is unknown" ;;
      *)
        if [ "$ml_size" -gt 64 ]; then
          ml_reason="size ${ml_size} is too large"
        fi
        ;;
    esac
  fi
  ml_content=""
  if [ -z "$ml_reason" ]; then
    if ! ml_content="$(cat -- "$ml_qfile" 2>/dev/null)"; then
      ml_reason="cannot read content"
      ml_content=""
    else
      case "$ml_content" in
        sv|system) ;;
        *) ml_reason="content is not exactly sv or system" ;;
      esac
    fi
  fi
  if [ -n "$ml_reason" ]; then
    mode_warn "legacy /var/lib/sv/mode is not trusted ($ml_reason); not migrating to /etc/sv/mode; discarding legacy file"
    ml_rc=0
    mode_quarantine_discard "$ml_qfile" "$ml_qdir" || ml_rc=$?
    return 0
  fi
  if ! mode_dir_ok; then
    mode_warn "legacy /var/lib/sv/mode is trusted but /etc/sv is not a root-owned non-symlink directory with group/other write disabled; restoring legacy for retry"
    ml_rc=0
    mode_quarantine_restore "$ml_qfile" "$ml_qdir" || ml_rc=$?
    return 0
  fi
  ml_rc=0
  mode_stage_publish "$ml_content" || ml_rc=$?
  if [ "$ml_rc" -eq 0 ]; then
    echo "sv post: migrated legacy /var/lib/sv/mode -> /etc/sv/mode ($ml_content); legacy removed" >&2
    ml_discard_rc=0
    mode_quarantine_discard "$ml_qfile" "$ml_qdir" || ml_discard_rc=$?
  elif [ "$ml_rc" -eq 2 ]; then
    echo "sv post: note: /etc/sv/mode appeared during migration; keeping existing mode intent; removing legacy /var/lib/sv/mode" >&2
    ml_discard_rc=0
    mode_quarantine_discard "$ml_qfile" "$ml_qdir" || ml_discard_rc=$?
  else
    mode_warn "migration of legacy /var/lib/sv/mode to /etc/sv/mode failed; restoring legacy for retry; no partial /etc/sv/mode left"
    ml_restore_rc=0
    mode_quarantine_restore "$ml_qfile" "$ml_qdir" || ml_restore_rc=$?
  fi
  return 0
}

fresh_mode_intent() {
  mode_ok=1
  if [ -L /etc/sv/mode ] || { [ -e /etc/sv/mode ] && [ ! -f /etc/sv/mode ]; }; then
    mode_warn "/etc/sv/mode exists but is not a regular file; refusing to overwrite; mode intent not set; reboot required"
    mode_ok=0
  elif [ -f /etc/sv/mode ]; then
    echo "sv post: note: /etc/sv/mode already exists; keeping existing mode intent" >&2
  elif ! mode_dir_ok; then
    mode_warn "/etc/sv is not a root-owned non-symlink directory with group/other write disabled; refusing to write /etc/sv/mode; mode intent not set; reboot required"
    mode_ok=0
  else
    fm_rc=0
    mode_stage_publish "sv" || fm_rc=$?
    if [ "$fm_rc" -eq 0 ]; then
      :
    elif [ "$fm_rc" -eq 2 ]; then
      echo "sv post: note: /etc/sv/mode appeared during install; keeping existing mode intent" >&2
    else
      mode_warn "/etc/sv/mode not set; reboot required"
      mode_ok=0
    fi
  fi
  return 0
}

fresh_install_bootstrap() {
    module_ready=$1
    read_auto_enable
    product=""
    if [ -r /sys/class/dmi/id/product_name ]; then
        if ! product="$(tr -d '\r\n' < /sys/class/dmi/id/product_name 2>/dev/null)"; then product=""; fi
    fi
    supported=0
    case "$product" in CFSV1*) supported=1 ;; esac
    if [ "$supported" != 1 ]; then
        echo "sv post: unsupported hardware (${product:-unknown}); closed loop left dormant (no mode/preset/enable/start)" >&2
        return 0
    fi
    if [ "$auto_setting" = no ]; then
        echo "sv post: note: AUTO_ENABLE_CLOSED_LOOP=no in /etc/default/sv; closed loop left dormant (no mode/preset/enable/start)" >&2
        return 0
    fi
    if [ "$auto_setting" = invalid ]; then
        echo "sv post: warning: invalid/empty AUTO_ENABLE_CLOSED_LOOP value '${auto_value_shown}' in /etc/default/sv (only exact yes or no accepted); closed loop left dormant (no mode/preset/enable/start)" >&2
        return 0
    fi
    fresh_mode_intent
    enabled_ok=1
    if ! systemctl preset sv.service; then
        echo "sv post: warning: systemctl preset sv.service failed; trying systemctl enable sv.service" >&2
    fi
    if ! systemctl is-enabled --quiet sv.service; then
        if ! systemctl enable sv.service; then
            echo "sv post: warning: systemctl enable sv.service failed; sv.service not enabled; repair: systemctl enable sv.service; reboot required" >&2
            enabled_ok=0
        fi
    fi
    if [ "$module_ready" != 1 ]; then
        echo "sv post: notice: kernel module not confirmed ready during install; module is not loaded and sv.service is not started during install; repair headers/DKMS (install linux-headers-$(uname -r); dkms autoinstall -m panasonic-ec) then reboot required" >&2
    fi
    if [ "$enabled_ok" = 1 ] && [ "$mode_ok" = 1 ]; then
        echo "sv post: fresh install complete: sv.service enabled; reboot required — panasonic_ec will load via modules-load.d and sv.service will start after reboot (not started now)" >&2
    else
        echo "sv post: notice: fresh install configured with issues (mode_ok=${mode_ok} enabled_ok=${enabled_ok}); no module carried/loaded and no service started now; repair issues above then reboot required" >&2
    fi
    return 0
}
migrate_legacy_config() {
    new=/etc/sv/config.toml
    old=/etc/sv.conf
    default=/usr/share/doc/sv/config.toml.default
    [ -f "$old" ] || return 0
    if [ -f "$new" ] && ! cmp -s "$new" "$default"; then
        echo "sv post: note: $new differs from default; skipping migration from $old; migrate manually with /usr/bin/sv config migrate" >&2
        return 0
    fi
    tmp="/etc/sv/config.toml.migrate.$$"
    if [ -e "$tmp" ] && [ ! -f "$tmp" ]; then
        echo "sv post: warning: stale non-regular staging path $tmp; migration skipped; current config retained" >&2
        return 0
    fi
    rm -f -- "$tmp" || { echo "sv post: warning: cannot clear staging path $tmp; migration skipped" >&2; return 0; }
    out=""
    if ! out="$(/usr/bin/sv config migrate --from "$old" --to "$tmp" 2>&1)"; then
        echo "sv post: warning: migration from $old failed (non-fatal); old file and current config retained: $out" >&2
        rm -f -- "$tmp" || echo "sv post: warning: cannot remove temporary migration file $tmp" >&2
        return 0
    fi
    if [ ! -f "$tmp" ]; then
        echo "sv post: warning: migration from $old produced no file $tmp (non-fatal); current config retained: $out" >&2
        rm -f -- "$tmp" || echo "sv post: warning: cannot remove temporary migration file $tmp" >&2
        return 0
    fi
    if ! chown root:root "$tmp"; then
        echo "sv post: warning: chown of $tmp failed (non-fatal); current config retained" >&2
        rm -f -- "$tmp" || echo "sv post: warning: cannot remove temporary migration file $tmp" >&2
        return 0
    fi
    if ! chmod 0644 "$tmp"; then
        echo "sv post: warning: chmod of $tmp failed (non-fatal); current config retained" >&2
        rm -f -- "$tmp" || echo "sv post: warning: cannot remove temporary migration file $tmp" >&2
        return 0
    fi
    if ! mv -fT -- "$tmp" "$new"; then
        echo "sv post: warning: replacing $new failed (non-fatal); current config retained" >&2
        rm -f -- "$tmp" || echo "sv post: warning: cannot remove temporary migration file $tmp" >&2
        return 0
    fi
    echo "sv post: migrated $old -> $new; old file kept (backup $old.bak); review and remove $old manually" >&2
    return 0
}
valid_version "$CURRENT" || fail "invalid RPM DKMS version '$CURRENT'"
is_upgrade=0
if [ "${1:-1}" -ge 2 ]; then is_upgrade=1; fi
kver="$(uname -r)"
module_ready=1
if [ ! -d "/lib/modules/$kver/build" ] || [ ! -f "/lib/modules/$kver/build/Makefile" ]; then
    echo "sv post: warning: kernel headers/build tree missing: /lib/modules/$kver/build (install kernel headers for $kver); skipping DKMS build/install; reboot required" >&2
    module_ready=0
fi
dkms_source_ready=1
if [ ! -f "/usr/src/panasonic-ec-$CURRENT/dkms.conf" ]; then
    if [ "$is_upgrade" = 1 ]; then
        echo "sv post: notice: DKMS source missing: /usr/src/panasonic-ec-$CURRENT/dkms.conf; skipping DKMS add/build/install on upgrade; reboot required" >&2
    else
        echo "sv post: warning: DKMS source missing: /usr/src/panasonic-ec-$CURRENT/dkms.conf; skipping DKMS add/build/install on fresh install; reboot required" >&2
    fi
    dkms_source_ready=0
fi
if [ "$dkms_source_ready" = 1 ] && [ "$module_ready" = 1 ]; then
    if ! dkms status -m "$DKMS_PKG" -v "$CURRENT" 2>/dev/null | grep -Fq "$DKMS_PKG/$CURRENT"; then
        if ! dkms add -m "$DKMS_PKG" -v "$CURRENT"; then
            if [ "$is_upgrade" = 1 ]; then fail "dkms add failed"; fi
            echo "sv post: warning: dkms add failed for $DKMS_PKG/$CURRENT on $kver (non-fatal on fresh install); reboot required" >&2
            module_ready=0
        fi
    fi
    if [ "$module_ready" = 1 ]; then
        st=""
        if dkms status -m "$DKMS_PKG" -v "$CURRENT" -k "$kver" >/dev/null 2>&1; then
            st="$(dkms status -m "$DKMS_PKG" -v "$CURRENT" -k "$kver")"
        fi
        if printf '%s\n' "$st" | grep -Fq ": installed"; then
            :
        elif printf '%s\n' "$st" | grep -Fq ": built"; then
            if ! dkms install -m "$DKMS_PKG" -v "$CURRENT" -k "$kver"; then
                if [ "$is_upgrade" = 1 ]; then fail "dkms install failed for $kver"; fi
                echo "sv post: warning: dkms install failed for $kver (non-fatal on fresh install); reboot required" >&2
                module_ready=0
            fi
        else
            if ! dkms build -m "$DKMS_PKG" -v "$CURRENT" -k "$kver"; then
                if [ "$is_upgrade" = 1 ]; then fail "dkms build failed for $kver"; fi
                echo "sv post: warning: dkms build failed for $kver (non-fatal on fresh install); reboot required" >&2
                module_ready=0
            elif ! dkms install -m "$DKMS_PKG" -v "$CURRENT" -k "$kver"; then
                if [ "$is_upgrade" = 1 ]; then fail "dkms install failed for $kver"; fi
                echo "sv post: warning: dkms install failed for $kver (non-fatal on fresh install); reboot required" >&2
                module_ready=0
            fi
        fi
        if [ "$module_ready" = 1 ]; then
            dkms status -m "$DKMS_PKG" -v "$CURRENT" -k "$kver" | grep -Fq ": installed" || {
                if [ "$is_upgrade" = 1 ]; then fail "DKMS status not installed for $kver"; fi
                echo "sv post: warning: DKMS status not installed for $kver (non-fatal on fresh install); reboot required" >&2
                module_ready=0
            }
        fi
    fi
fi
assert_no_stale 1
modpath=""
if ! modpath="$(modinfo -k "$kver" -F filename panasonic_ec 2>/dev/null)"; then modpath=""; fi
if [ -z "$modpath" ] || [ ! -f "$modpath" ]; then
    echo "sv post: notice: on-disk module file not confirmed for $kver (filename=${modpath:-unknown}); continuing package configuration; reboot required" >&2
    module_ready=0
else
    modname=""
    if ! modname="$(modinfo -k "$kver" -F name panasonic_ec 2>/dev/null)"; then modname=""; fi
    if [ "$modname" != "panasonic_ec" ]; then
        echo "sv post: notice: modinfo name not confirmed for $kver (name=${modname:-unknown}); continuing package configuration; reboot required" >&2
        module_ready=0
    fi
    vermagic=""
    if ! vermagic="$(modinfo -k "$kver" -F vermagic panasonic_ec 2>/dev/null)"; then vermagic=""; fi
    case "$vermagic" in
        *"$kver"*) ;;
        *)
            echo "sv post: notice: modinfo vermagic mismatch or unknown for $kver (vermagic=${vermagic:-unknown}); continuing package configuration; reboot required" >&2
            module_ready=0
            ;;
    esac
fi
systemd-sysusers /usr/lib/sysusers.d/sv.conf || fail "systemd-sysusers failed"
systemd-tmpfiles --create /usr/lib/tmpfiles.d/sv.conf || fail "systemd-tmpfiles failed"
getent group sv-ctl >/dev/null || fail "group sv-ctl missing after systemd-sysusers"
chown sv:sv-ctl /var/lib/sv || fail "chown sv:sv-ctl /var/lib/sv failed"
chmod 2775 /var/lib/sv || fail "chmod 2775 /var/lib/sv failed"
migrate_legacy_config
migrate_legacy_mode
depmod -a "$kver" || fail "depmod failed"
systemctl daemon-reload || fail "systemctl daemon-reload failed"
udevadm control --reload-rules || fail "udevadm reload-rules failed"
if [ "$is_upgrade" = 1 ]; then
    upgrade_try_restart
else
    fresh_install_bootstrap "$module_ready"
fi
echo "sv post: note: add desktop user(s) to group sv-ctl to write intents/manual-fan, e.g. usermod -aG sv-ctl <user>" >&2
exit 0

%preun -p /bin/sh
set -e
fail() {
    echo "sv preun: $*" >&2
    exit 1
}
if [ "${1:-0}" -eq 0 ]; then
    DKMS_PKG=panasonic-ec
    CURRENT="%{version}"
    SRC_ROOT=/usr/src
    DKMS_BASE="/var/lib/dkms/$DKMS_PKG"
valid_version() {
  printf '%s' "$1" | grep -Eq '^[0-9]+(\.[0-9]+)+$'
}
check_current() {
  valid_version "$CURRENT" || fail "invalid/unrendered DKMS version '$CURRENT'"
}
remove_dkms_version() {
  ver=$1
  src="$SRC_ROOT/$DKMS_PKG-$ver"
  tree="$DKMS_BASE/$ver"
  if [ -e "$src" ] || [ -L "$src" ]; then
    if [ -L "$src" ] || [ ! -d "$src" ]; then
      fail "refusing to clean unexpected DKMS source path: $src"
    fi
  fi
  if [ -e "$tree" ] || [ -L "$tree" ]; then
    if [ -L "$tree" ] || [ ! -d "$tree" ]; then
      fail "refusing to clean unexpected DKMS tree path: $tree"
    fi
  fi
  if [ -d "$src" ] && command -v dkms >/dev/null 2>&1; then
    if dkms status -m "$DKMS_PKG" -v "$ver" 2>/dev/null | grep -Fq "$DKMS_PKG/$ver"; then
      dkms remove -m "$DKMS_PKG" -v "$ver" --all || fail "dkms remove $DKMS_PKG/$ver failed"
    fi
  fi
  if [ -d "$tree" ]; then
    rm -rf -- "$tree" || fail "cannot remove DKMS tree $tree"
  fi
  if [ -d "$src" ]; then
    rm -rf -- "$src" || fail "cannot remove DKMS source $src"
  fi
}
assert_no_stale() {
  keep=${1:-0}
  if [ -e "$DKMS_BASE" ] || [ -L "$DKMS_BASE" ]; then
    if [ -L "$DKMS_BASE" ] || [ ! -d "$DKMS_BASE" ]; then
      fail "refusing unexpected DKMS base path: $DKMS_BASE"
    fi
    for entry in "$DKMS_BASE"/*; do
      [ -e "$entry" ] || [ -L "$entry" ] || continue
      name=${entry##*/}
      case "$name" in kernel-*) continue ;; esac
      if ! valid_version "$name"; then continue; fi
      if [ "$keep" = 1 ] && [ "$name" = "$CURRENT" ]; then continue; fi
      fail "stale DKMS tree remains: $entry"
    done
  fi
  for entry in "$SRC_ROOT"/$DKMS_PKG-*; do
    [ -e "$entry" ] || [ -L "$entry" ] || continue
    name=${entry##*/}
    ver=${name#"$DKMS_PKG"-}
    if ! valid_version "$ver"; then continue; fi
    if [ "$keep" = 1 ] && [ "$ver" = "$CURRENT" ]; then continue; fi
    fail "stale DKMS source remains: $entry"
  done
  if command -v dkms >/dev/null 2>&1; then
    status_out=""
    if status_out="$(dkms status -m "$DKMS_PKG" 2>/dev/null)"; then :; else status_out=""; fi
    if [ -n "$status_out" ]; then
      while IFS= read -r line; do
        [ -n "$line" ] || continue
        case "$line" in "$DKMS_PKG/"*) ;; *) continue ;; esac
        ver=${line#"$DKMS_PKG"/}
        ver=${ver%%,*}
        if [ "$keep" = 1 ] && [ "$ver" = "$CURRENT" ]; then continue; fi
        if valid_version "$ver"; then
          fail "stale DKMS registration remains: $line"
        fi
      done <<EOF
$status_out
EOF
    fi
  fi
}
cleanup_all_dkms() {
  if [ -L "$SRC_ROOT" ]; then fail "refusing symlinked source root: $SRC_ROOT"; fi
  if [ -L /var/lib/dkms ]; then fail "refusing symlinked DKMS root: /var/lib/dkms"; fi
  if [ -e "$DKMS_BASE" ] || [ -L "$DKMS_BASE" ]; then
    if [ -L "$DKMS_BASE" ] || [ ! -d "$DKMS_BASE" ]; then
      fail "refusing unexpected DKMS base path: $DKMS_BASE"
    fi
    for entry in "$DKMS_BASE"/*; do
      [ -e "$entry" ] || [ -L "$entry" ] || continue
      name=${entry##*/}
      case "$name" in kernel-*) continue ;; esac
      if ! valid_version "$name"; then continue; fi
      remove_dkms_version "$name"
    done
  fi
  for entry in "$SRC_ROOT"/$DKMS_PKG-*; do
    [ -e "$entry" ] || [ -L "$entry" ] || continue
    name=${entry##*/}
    ver=${name#"$DKMS_PKG"-}
    if ! valid_version "$ver"; then continue; fi
    remove_dkms_version "$ver"
  done
  if [ -d "$DKMS_BASE" ]; then
    for entry in "$DKMS_BASE"/kernel-*; do
      [ -L "$entry" ] || continue
      rm -f -- "$entry" || fail "cannot remove DKMS kernel link $entry"
    done
  fi
  assert_no_stale 0
}
    check_current
    if ! systemctl stop sv.service; then
        fail "systemctl stop sv.service failed; sv.service may still be running; uninstall aborted before DKMS/runtime cleanup; repair and retry"
    fi
    if ! systemctl disable sv.service; then
        fail "systemctl disable sv.service failed; sv.service may still be enabled; uninstall aborted before DKMS/runtime cleanup; repair and retry"
    fi
    cleanup_all_dkms
fi
exit 0

%postun -p /bin/sh
set -e
fail() {
    echo "sv postun: $*" >&2
    exit 1
}
for tool in depmod systemctl udevadm getent rm rmdir grep; do
    command -v "$tool" >/dev/null 2>&1 || fail "required tool missing: $tool"
done
DKMS_PKG=panasonic-ec
CURRENT="%{version}"
SRC_ROOT=/usr/src
DKMS_BASE="/var/lib/dkms/$DKMS_PKG"
valid_version() {
  printf '%s' "$1" | grep -Eq '^[0-9]+(\.[0-9]+)+$'
}
check_current() {
  valid_version "$CURRENT" || fail "invalid/unrendered DKMS version '$CURRENT'"
}
remove_dkms_version() {
  ver=$1
  src="$SRC_ROOT/$DKMS_PKG-$ver"
  tree="$DKMS_BASE/$ver"
  if [ -e "$src" ] || [ -L "$src" ]; then
    if [ -L "$src" ] || [ ! -d "$src" ]; then
      fail "refusing to clean unexpected DKMS source path: $src"
    fi
  fi
  if [ -e "$tree" ] || [ -L "$tree" ]; then
    if [ -L "$tree" ] || [ ! -d "$tree" ]; then
      fail "refusing to clean unexpected DKMS tree path: $tree"
    fi
  fi
  if [ -d "$src" ] && command -v dkms >/dev/null 2>&1; then
    if dkms status -m "$DKMS_PKG" -v "$ver" 2>/dev/null | grep -Fq "$DKMS_PKG/$ver"; then
      dkms remove -m "$DKMS_PKG" -v "$ver" --all || fail "dkms remove $DKMS_PKG/$ver failed"
    fi
  fi
  if [ -d "$tree" ]; then
    rm -rf -- "$tree" || fail "cannot remove DKMS tree $tree"
  fi
  if [ -d "$src" ]; then
    rm -rf -- "$src" || fail "cannot remove DKMS source $src"
  fi
}
assert_no_stale() {
  keep=${1:-0}
  if [ -e "$DKMS_BASE" ] || [ -L "$DKMS_BASE" ]; then
    if [ -L "$DKMS_BASE" ] || [ ! -d "$DKMS_BASE" ]; then
      fail "refusing unexpected DKMS base path: $DKMS_BASE"
    fi
    for entry in "$DKMS_BASE"/*; do
      [ -e "$entry" ] || [ -L "$entry" ] || continue
      name=${entry##*/}
      case "$name" in kernel-*) continue ;; esac
      if ! valid_version "$name"; then continue; fi
      if [ "$keep" = 1 ] && [ "$name" = "$CURRENT" ]; then continue; fi
      fail "stale DKMS tree remains: $entry"
    done
  fi
  for entry in "$SRC_ROOT"/$DKMS_PKG-*; do
    [ -e "$entry" ] || [ -L "$entry" ] || continue
    name=${entry##*/}
    ver=${name#"$DKMS_PKG"-}
    if ! valid_version "$ver"; then continue; fi
    if [ "$keep" = 1 ] && [ "$ver" = "$CURRENT" ]; then continue; fi
    fail "stale DKMS source remains: $entry"
  done
  if command -v dkms >/dev/null 2>&1; then
    status_out=""
    if status_out="$(dkms status -m "$DKMS_PKG" 2>/dev/null)"; then :; else status_out=""; fi
    if [ -n "$status_out" ]; then
      while IFS= read -r line; do
        [ -n "$line" ] || continue
        case "$line" in "$DKMS_PKG/"*) ;; *) continue ;; esac
        ver=${line#"$DKMS_PKG"/}
        ver=${ver%%,*}
        if [ "$keep" = 1 ] && [ "$ver" = "$CURRENT" ]; then continue; fi
        if valid_version "$ver"; then
          fail "stale DKMS registration remains: $line"
        fi
      done <<EOF
$status_out
EOF
    fi
  fi
}
cleanup_all_dkms() {
  if [ -L "$SRC_ROOT" ]; then fail "refusing symlinked source root: $SRC_ROOT"; fi
  if [ -L /var/lib/dkms ]; then fail "refusing symlinked DKMS root: /var/lib/dkms"; fi
  if [ -e "$DKMS_BASE" ] || [ -L "$DKMS_BASE" ]; then
    if [ -L "$DKMS_BASE" ] || [ ! -d "$DKMS_BASE" ]; then
      fail "refusing unexpected DKMS base path: $DKMS_BASE"
    fi
    for entry in "$DKMS_BASE"/*; do
      [ -e "$entry" ] || [ -L "$entry" ] || continue
      name=${entry##*/}
      case "$name" in kernel-*) continue ;; esac
      if ! valid_version "$name"; then continue; fi
      remove_dkms_version "$name"
    done
  fi
  for entry in "$SRC_ROOT"/$DKMS_PKG-*; do
    [ -e "$entry" ] || [ -L "$entry" ] || continue
    name=${entry##*/}
    ver=${name#"$DKMS_PKG"-}
    if ! valid_version "$ver"; then continue; fi
    remove_dkms_version "$ver"
  done
  if [ -d "$DKMS_BASE" ]; then
    for entry in "$DKMS_BASE"/kernel-*; do
      [ -L "$entry" ] || continue
      rm -f -- "$entry" || fail "cannot remove DKMS kernel link $entry"
    done
  fi
  assert_no_stale 0
}
check_current
if [ "${1:-0}" -eq 0 ]; then
    # True uninstall ($1=0): remove all panasonic-ec DKMS versions/trees/links,
    # runtime directories, package accounts and /etc/sv.
    for tool in userdel groupdel; do
        command -v "$tool" >/dev/null 2>&1 || fail "required tool missing: $tool"
    done
    if systemctl is-active --quiet sv.service; then
        fail "sv.service is still active; refusing DKMS/runtime/account cleanup; stop and disable it and retry"
    fi
    cleanup_all_dkms
    systemctl daemon-reload || fail "systemctl daemon-reload failed"
    udevadm control --reload-rules || fail "udevadm reload-rules failed"
    kver="$(uname -r)"
    if [ -d "/lib/modules/$kver" ]; then
        depmod -a "$kver" || fail "depmod failed"
    else
        echo "sv postun: /lib/modules/$kver missing; skipping depmod" >&2
    fi
    if [ -d /run/sv ]; then
        rm -rf /run/sv || fail "cannot remove /run/sv"
    fi
    if [ -e /run/sv-sentinel/manual-fan ]; then
        rm -f /run/sv-sentinel/manual-fan || fail "cannot remove /run/sv-sentinel/manual-fan"
    fi
    if [ -d /run/sv-sentinel ]; then
        if ! rmdir /run/sv-sentinel 2>/dev/null; then
            echo "sv postun: note: /run/sv-sentinel retained (non-empty)" >&2
        fi
    fi
    if [ -d /var/lib/sv ]; then
        echo "sv postun: note: /var/lib/sv retained (user data/intent files)" >&2
    fi
    if getent passwd sv >/dev/null 2>&1; then
        userdel sv || fail "userdel sv failed"
    fi
    if getent group sv >/dev/null 2>&1; then
        groupdel sv || fail "groupdel sv failed"
    fi
    if getent group sv-ctl >/dev/null 2>&1; then
        groupdel sv-ctl || fail "groupdel sv-ctl failed"
    fi
    rm -f /etc/sv/mode || fail "cannot remove /etc/sv/mode"
    if [ -d /etc/sv ]; then
        if ! rmdir /etc/sv 2>/dev/null; then
            echo "sv postun: note: /etc/sv retained (config or non-empty)" >&2
        fi
    fi
else
    # Upgrade ($1>=1): never remove the current package's DKMS source/tree/
    # kernel links, runtime directories, accounts or /etc/sv; only refresh
    # daemon/udev/depmod caches (same protection as Debian/Arch upgrade paths).
    systemctl daemon-reload || fail "systemctl daemon-reload failed"
    udevadm control --reload-rules || fail "udevadm reload-rules failed"
    kver="$(uname -r)"
    if [ -d "/lib/modules/$kver" ]; then
        depmod -a "$kver" || fail "depmod failed"
    else
        echo "sv postun: /lib/modules/$kver missing; skipping depmod" >&2
    fi
fi
exit 0
