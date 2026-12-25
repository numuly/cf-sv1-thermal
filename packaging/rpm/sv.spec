# RPM packaging skeleton (static-checked only in the offline gate; rpmbuild is
# not installed). Stage the listed artifacts in %{_sourcedir} before building.
%global debug_package %{nil}
%global kver %(uname -r)

Name:           sv
Version:        0.2.0
Release:        11%{?dist}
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
    valid_version "$CURRENT" || fail "invalid RPM DKMS version '$CURRENT'"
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
    keep=$1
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
    keep=$1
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
    out=""
    if ! out="$(/usr/bin/sv config migrate --from "$old" --to "$tmp" 2>&1)"; then
        echo "sv post: warning: migration from $old failed (non-fatal); old file and current config retained: $out" >&2
        rm -f "$tmp" || echo "sv post: warning: cannot remove temporary migration file $tmp" >&2
        return 0
    fi
    if [ ! -f "$tmp" ]; then
        echo "sv post: warning: migration from $old produced no file $tmp (non-fatal); current config retained: $out" >&2
        rm -f "$tmp" || echo "sv post: warning: cannot remove temporary migration file $tmp" >&2
        return 0
    fi
    if ! chown root:root "$tmp"; then
        echo "sv post: warning: chown of $tmp failed (non-fatal); current config retained" >&2
        rm -f "$tmp" || echo "sv post: warning: cannot remove temporary migration file $tmp" >&2
        return 0
    fi
    if ! chmod 0644 "$tmp"; then
        echo "sv post: warning: chmod of $tmp failed (non-fatal); current config retained" >&2
        rm -f "$tmp" || echo "sv post: warning: cannot remove temporary migration file $tmp" >&2
        return 0
    fi
    if ! mv -f "$tmp" "$new"; then
        echo "sv post: warning: replacing $new failed (non-fatal); current config retained" >&2
        rm -f "$tmp" || echo "sv post: warning: cannot remove temporary migration file $tmp" >&2
        return 0
    fi
    echo "sv post: migrated $old -> $new; old file kept (backup $old.bak); review and remove $old manually" >&2
    return 0
}
valid_version "$CURRENT" || fail "invalid RPM DKMS version '$CURRENT'"
is_upgrade=0
if [ "${1:-1}" -ge 2 ]; then is_upgrade=1; fi
kver="$(uname -r)"
[ -d "/lib/modules/$kver/build" ] || fail "kernel headers/build tree missing: /lib/modules/$kver/build"
[ -f "/lib/modules/$kver/build/Makefile" ] || fail "kernel build Makefile missing: /lib/modules/$kver/build/Makefile"
dkms_source_ready=1
if [ ! -f "/usr/src/panasonic-ec-$CURRENT/dkms.conf" ]; then
    if [ "$is_upgrade" = 1 ]; then
        echo "sv post: notice: DKMS source missing: /usr/src/panasonic-ec-$CURRENT/dkms.conf; skipping DKMS add/build/install on upgrade; reboot required" >&2
        dkms_source_ready=0
    else
        fail "DKMS source missing: /usr/src/panasonic-ec-$CURRENT/dkms.conf"
    fi
fi
if [ "$dkms_source_ready" = 1 ]; then
    if ! dkms status -m "$DKMS_PKG" -v "$CURRENT" 2>/dev/null | grep -Fq "$DKMS_PKG/$CURRENT"; then
        dkms add -m "$DKMS_PKG" -v "$CURRENT" || fail "dkms add failed"
    fi
    st=""
    if dkms status -m "$DKMS_PKG" -v "$CURRENT" -k "$kver" >/dev/null 2>&1; then
        st="$(dkms status -m "$DKMS_PKG" -v "$CURRENT" -k "$kver")"
    fi
    if printf '%s\n' "$st" | grep -Fq ": installed"; then
        :
    elif printf '%s\n' "$st" | grep -Fq ": built"; then
        dkms install -m "$DKMS_PKG" -v "$CURRENT" -k "$kver" || fail "dkms install failed for $kver"
    else
        dkms build -m "$DKMS_PKG" -v "$CURRENT" -k "$kver" || fail "dkms build failed for $kver"
        dkms install -m "$DKMS_PKG" -v "$CURRENT" -k "$kver" || fail "dkms install failed for $kver"
    fi
    dkms status -m "$DKMS_PKG" -v "$CURRENT" -k "$kver" | grep -Fq ": installed" || fail "DKMS status not installed for $kver"
fi
assert_no_stale 1
modpath=""
if ! modpath="$(modinfo -k "$kver" -F filename panasonic_ec 2>/dev/null)"; then modpath=""; fi
if [ -z "$modpath" ] || [ ! -f "$modpath" ]; then
    echo "sv post: notice: on-disk module file not confirmed for $kver (filename=${modpath:-unknown}); continuing package configuration; reboot required" >&2
else
    modname=""
    if ! modname="$(modinfo -k "$kver" -F name panasonic_ec 2>/dev/null)"; then modname=""; fi
    if [ "$modname" != "panasonic_ec" ]; then
        echo "sv post: notice: modinfo name not confirmed for $kver (name=${modname:-unknown}); continuing package configuration; reboot required" >&2
    fi
    vermagic=""
    if ! vermagic="$(modinfo -k "$kver" -F vermagic panasonic_ec 2>/dev/null)"; then vermagic=""; fi
    case "$vermagic" in
        *"$kver"*) ;;
        *) echo "sv post: notice: modinfo vermagic mismatch or unknown for $kver (vermagic=${vermagic:-unknown}); continuing package configuration; reboot required" >&2 ;;
    esac
fi
systemd-sysusers /usr/lib/sysusers.d/sv.conf || fail "systemd-sysusers failed"
systemd-tmpfiles --create /usr/lib/tmpfiles.d/sv.conf || fail "systemd-tmpfiles failed"
getent group sv-ctl >/dev/null || fail "group sv-ctl missing after systemd-sysusers"
chown sv:sv-ctl /var/lib/sv || fail "chown sv:sv-ctl /var/lib/sv failed"
chmod 2775 /var/lib/sv || fail "chmod 2775 /var/lib/sv failed"
migrate_legacy_config
depmod -a "$kver" || fail "depmod failed"
systemctl daemon-reload || fail "systemctl daemon-reload failed"
udevadm control --reload-rules || fail "udevadm reload-rules failed"
if [ "$is_upgrade" = 1 ]; then
    upgrade_try_restart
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
    valid_version "$CURRENT" || fail "invalid RPM DKMS version '$CURRENT'"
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
    if command -v dkms >/dev/null 2>&1; then
        status_out=""
        if status_out="$(dkms status -m "$DKMS_PKG" 2>/dev/null)"; then :; else status_out=""; fi
        if [ -n "$status_out" ]; then
            while IFS= read -r line; do
                [ -n "$line" ] || continue
                case "$line" in "$DKMS_PKG/"*) ;; *) continue ;; esac
                ver=${line#"$DKMS_PKG"/}
                ver=${ver%%,*}
                if valid_version "$ver"; then
                    fail "stale DKMS registration remains: $line"
                fi
            done <<EOF
$status_out
EOF
        fi
    fi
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
cleanup_dkms_all() {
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
    if command -v dkms >/dev/null 2>&1; then
        status_out=""
        if status_out="$(dkms status -m "$DKMS_PKG" 2>/dev/null)"; then :; else status_out=""; fi
        if [ -n "$status_out" ]; then
            while IFS= read -r line; do
                [ -n "$line" ] || continue
                case "$line" in "$DKMS_PKG/"*) ;; *) continue ;; esac
                ver=${line#"$DKMS_PKG"/}
                ver=${ver%%,*}
                if valid_version "$ver"; then
                    fail "stale DKMS registration remains: $line"
                fi
            done <<EOF
$status_out
EOF
        fi
    fi
}
valid_version "$CURRENT" || fail "invalid RPM DKMS version '$CURRENT'"
if [ "${1:-0}" -eq 0 ]; then
    # True uninstall ($1=0): remove all panasonic-ec DKMS versions/trees/links,
    # runtime directories, package accounts and /etc/sv.
    for tool in userdel groupdel; do
        command -v "$tool" >/dev/null 2>&1 || fail "required tool missing: $tool"
    done
    cleanup_dkms_all
    systemctl daemon-reload || fail "systemctl daemon-reload failed"
    udevadm control --reload-rules || fail "udevadm reload-rules failed"
    kver="$(uname -r)"
    [ -d "/lib/modules/$kver" ] || fail "missing module tree /lib/modules/$kver"
    depmod -a "$kver" || fail "depmod failed"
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
    [ -d "/lib/modules/$kver" ] || fail "missing module tree /lib/modules/$kver"
    depmod -a "$kver" || fail "depmod failed"
fi
exit 0
