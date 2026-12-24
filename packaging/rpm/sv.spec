# RPM packaging skeleton (static-checked only in the offline gate; rpmbuild is
# not installed). Stage the listed artifacts in %{_sourcedir} before building.
%global debug_package %{nil}
%global kver %(uname -r)

Name:           sv
Version:        0.2.0
Release:        4%{?dist}
Summary:        Panasonic CF-SV1 thermal and power governor
License:        GPL-2.0-only
BuildArch:      x86_64
Requires:       systemd
Requires:       dkms

%description
Non-privileged userspace daemon and CLI for Panasonic CF-SV1 thermal and
power control, with an out-of-tree kernel module, systemd/udev rules and
intent-file based power control.

%install
install -D -m 0755 %{_sourcedir}/sv %{buildroot}%{_bindir}/sv
install -D -m 0644 %{_sourcedir}/Makefile %{buildroot}/usr/src/panasonic-ec-0.2.0/Makefile
install -D -m 0644 %{_sourcedir}/panasonic-ec.c %{buildroot}/usr/src/panasonic-ec-0.2.0/panasonic-ec.c
install -D -m 0644 %{_sourcedir}/panasonic-ec-core.h %{buildroot}/usr/src/panasonic-ec-0.2.0/panasonic-ec-core.h
install -D -m 0644 %{_sourcedir}/dkms.conf %{buildroot}/usr/src/panasonic-ec-0.2.0/dkms.conf
install -D -m 0644 %{_sourcedir}/sv.service %{buildroot}/usr/lib/systemd/system/sv.service
install -D -m 0644 %{_sourcedir}/sv.sysusers.conf %{buildroot}/usr/lib/sysusers.d/sv.conf
install -D -m 0644 %{_sourcedir}/sv.tmpfiles.conf %{buildroot}/usr/lib/tmpfiles.d/sv.conf
install -D -m 0644 %{_sourcedir}/modules-load.conf %{buildroot}/usr/lib/modules-load.d/panasonic-ec.conf
install -D -m 0644 %{_sourcedir}/70-panasonic-ec.rules %{buildroot}/usr/lib/udev/rules.d/70-panasonic-ec.rules
install -D -m 0644 %{_sourcedir}/config.toml %{buildroot}/etc/sv/config.toml
install -D -m 0644 %{_sourcedir}/README.md %{buildroot}/usr/share/doc/sv/README.md
install -D -m 0644 %{_sourcedir}/config.toml %{buildroot}/usr/share/doc/sv/config.toml.default

%files
%defattr(-,root,root,-)
%attr(0755,root,root) %{_bindir}/sv
%attr(0644,root,root) /usr/src/panasonic-ec-0.2.0/Makefile
%attr(0644,root,root) /usr/src/panasonic-ec-0.2.0/panasonic-ec.c
%attr(0644,root,root) /usr/src/panasonic-ec-0.2.0/panasonic-ec-core.h
%attr(0644,root,root) /usr/src/panasonic-ec-0.2.0/dkms.conf
%attr(0644,root,root) /usr/lib/systemd/system/sv.service
%attr(0644,root,root) /usr/lib/sysusers.d/sv.conf
%attr(0644,root,root) /usr/lib/tmpfiles.d/sv.conf
%attr(0644,root,root) /usr/lib/modules-load.d/panasonic-ec.conf
%attr(0644,root,root) /usr/lib/udev/rules.d/70-panasonic-ec.rules
%attr(0644,root,root) %config(noreplace) /etc/sv/config.toml
%attr(0644,root,root) /usr/share/doc/sv/README.md
%attr(0644,root,root) /usr/share/doc/sv/config.toml.default

%pre -p /bin/sh
set -e
old_src=/usr/src/panasonic-ec-0.1.0
old_tree=/var/lib/dkms/panasonic-ec/0.1.0
if ! command -v dkms >/dev/null 2>&1; then
    if [ -e "$old_tree" ] || [ -L "$old_tree" ]; then
        echo "sv pre: dkms tool missing but old DKMS tree exists: $old_tree" >&2
        exit 1
    fi
    exit 0
fi
if ! dkms status -m panasonic-ec -v 0.1.0 2>/dev/null | grep -Fq 'panasonic-ec/0.1.0'; then
    exit 0
fi
if [ -d "$old_src" ]; then
    dkms remove -m panasonic-ec -v 0.1.0 --all || { echo "sv pre: dkms remove panasonic-ec/0.1.0 failed" >&2; exit 1; }
else
    echo "sv pre: note: old DKMS source $old_src missing; cleaning broken registration directory $old_tree" >&2
    if [ -L "$old_tree" ] || [ ! -d "$old_tree" ]; then
        echo "sv pre: refusing to clean unexpected old DKMS path: $old_tree" >&2
        exit 1
    fi
    rm -rf -- "$old_tree" || { echo "sv pre: cannot remove broken DKMS directory $old_tree" >&2; exit 1; }
fi
if dkms status -m panasonic-ec -v 0.1.0 2>/dev/null | grep -Fq 'panasonic-ec/0.1.0'; then
    echo "sv pre: old DKMS panasonic-ec/0.1.0 still registered after cleanup" >&2
    exit 1
fi
exit 0

%post -p /bin/sh
set -e
for tool in systemd-sysusers systemd-tmpfiles depmod systemctl udevadm dkms modinfo chown chmod cmp mv rm getent; do
    command -v "$tool" >/dev/null 2>&1 || { echo "sv post: required tool missing: $tool" >&2; exit 1; }
done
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
kver="$(uname -r)"
[ -d "/lib/modules/$kver/build" ] || { echo "sv post: kernel headers/build tree missing: /lib/modules/$kver/build" >&2; exit 1; }
[ -f "/lib/modules/$kver/build/Makefile" ] || { echo "sv post: kernel build Makefile missing: /lib/modules/$kver/build/Makefile" >&2; exit 1; }
[ -f /usr/src/panasonic-ec-0.2.0/dkms.conf ] || { echo "sv post: DKMS source missing: /usr/src/panasonic-ec-0.2.0/dkms.conf" >&2; exit 1; }
if dkms status -m panasonic-ec -v 0.1.0 2>/dev/null | grep -Fq 'panasonic-ec/0.1.0'; then
    echo "sv post: old DKMS panasonic-ec/0.1.0 still registered; %pre cleanup missing or failed (remove the old registration manually)" >&2
    exit 1
fi
if ! dkms status -m panasonic-ec -v 0.2.0 2>/dev/null | grep -Fq 'panasonic-ec/0.2.0'; then
    dkms add -m panasonic-ec -v 0.2.0 || { echo "sv post: dkms add failed" >&2; exit 1; }
fi
st=""
if dkms status -m panasonic-ec -v 0.2.0 -k "$kver" >/dev/null 2>&1; then
    st="$(dkms status -m panasonic-ec -v 0.2.0 -k "$kver")"
fi
if printf '%s\n' "$st" | grep -Fq ": installed"; then
    :
elif printf '%s\n' "$st" | grep -Fq ": built"; then
    dkms install -m panasonic-ec -v 0.2.0 -k "$kver" || { echo "sv post: dkms install failed for $kver" >&2; exit 1; }
else
    dkms build -m panasonic-ec -v 0.2.0 -k "$kver" || { echo "sv post: dkms build failed for $kver" >&2; exit 1; }
    dkms install -m panasonic-ec -v 0.2.0 -k "$kver" || { echo "sv post: dkms install failed for $kver" >&2; exit 1; }
fi
dkms status -m panasonic-ec -v 0.2.0 -k "$kver" | grep -Fq ": installed" || { echo "sv post: DKMS status not installed for $kver" >&2; exit 1; }
if dkms status -m panasonic-ec -v 0.1.0 2>/dev/null | grep -Fq 'panasonic-ec/0.1.0'; then
    echo "sv post: old DKMS panasonic-ec/0.1.0 registered after 0.2.0 install" >&2
    exit 1
fi
modpath="$(modinfo -k "$kver" -F filename panasonic_ec)" || { echo "sv post: modinfo failed for $kver" >&2; exit 1; }
[ -n "$modpath" ] && [ -f "$modpath" ] || { echo "sv post: installed module file missing for $kver" >&2; exit 1; }
modname="$(modinfo -k "$kver" -F name panasonic_ec)" || { echo "sv post: modinfo name failed for $kver" >&2; exit 1; }
[ "$modname" = "panasonic_ec" ] || { echo "sv post: modinfo name mismatch for $kver" >&2; exit 1; }
vermagic="$(modinfo -k "$kver" -F vermagic panasonic_ec)" || { echo "sv post: modinfo vermagic failed for $kver" >&2; exit 1; }
case "$vermagic" in *"$kver"*) ;; *) echo "sv post: vermagic mismatch for $kver" >&2; exit 1 ;; esac
systemd-sysusers /usr/lib/sysusers.d/sv.conf || { echo "sv post: systemd-sysusers failed" >&2; exit 1; }
systemd-tmpfiles --create /usr/lib/tmpfiles.d/sv.conf || { echo "sv post: systemd-tmpfiles failed" >&2; exit 1; }
getent group sv-ctl >/dev/null || { echo "sv post: group sv-ctl missing after systemd-sysusers" >&2; exit 1; }
chown sv:sv-ctl /var/lib/sv || { echo "sv post: chown sv:sv-ctl /var/lib/sv failed" >&2; exit 1; }
chmod 2775 /var/lib/sv || { echo "sv post: chmod 2775 /var/lib/sv failed" >&2; exit 1; }
migrate_legacy_config
depmod -a "$kver" || { echo "sv post: depmod failed" >&2; exit 1; }
systemctl daemon-reload || { echo "sv post: systemctl daemon-reload failed" >&2; exit 1; }
udevadm control --reload-rules || { echo "sv post: udevadm reload-rules failed" >&2; exit 1; }
echo "sv post: note: add desktop user(s) to group sv-ctl to write intents/manual-fan, e.g. usermod -aG sv-ctl <user>" >&2
exit 0

%preun -p /bin/sh
set -e
if [ "${1:-0}" -eq 0 ]; then
    command -v dkms >/dev/null 2>&1 || { echo "sv preun: required tool missing: dkms" >&2; exit 1; }
    if dkms status -m panasonic-ec -v 0.2.0 2>/dev/null | grep -Fq 'panasonic-ec/0.2.0'; then
        dkms remove -m panasonic-ec -v 0.2.0 --all || { echo "sv preun: dkms remove panasonic-ec/0.2.0 failed" >&2; exit 1; }
    fi
fi
exit 0

%postun -p /bin/sh
set -e
for tool in depmod systemctl udevadm getent dkms rm rmdir; do
    command -v "$tool" >/dev/null 2>&1 || { echo "sv postun: required tool missing: $tool" >&2; exit 1; }
done
if [ "${1:-0}" -eq 0 ]; then
    for tool in userdel groupdel; do
        command -v "$tool" >/dev/null 2>&1 || { echo "sv postun: required tool missing: $tool" >&2; exit 1; }
    done
    if dkms status -m panasonic-ec -v 0.2.0 2>/dev/null | grep -Fq 'panasonic-ec/0.2.0'; then
        dkms remove -m panasonic-ec -v 0.2.0 --all || { echo "sv postun: dkms remove panasonic-ec/0.2.0 failed" >&2; exit 1; }
    fi
fi
systemctl daemon-reload || { echo "sv postun: systemctl daemon-reload failed" >&2; exit 1; }
udevadm control --reload-rules || { echo "sv postun: udevadm reload-rules failed" >&2; exit 1; }
kver="$(uname -r)"
[ -d "/lib/modules/$kver" ] || { echo "sv postun: missing module tree /lib/modules/$kver" >&2; exit 1; }
depmod -a "$kver" || { echo "sv postun: depmod failed" >&2; exit 1; }
if [ -d /run/sv ]; then
    rm -rf /run/sv || { echo "sv postun: cannot remove /run/sv" >&2; exit 1; }
fi
if [ -e /run/sv-sentinel/manual-fan ]; then
    rm -f /run/sv-sentinel/manual-fan || { echo "sv postun: cannot remove /run/sv-sentinel/manual-fan" >&2; exit 1; }
fi
if [ -d /run/sv-sentinel ]; then
    if ! rmdir /run/sv-sentinel 2>/dev/null; then
        echo "sv postun: note: /run/sv-sentinel retained (non-empty)" >&2
    fi
fi
if [ "${1:-0}" -eq 0 ]; then
    if [ -d /var/lib/sv ]; then
        echo "sv postun: note: /var/lib/sv retained (user data/intent files)" >&2
    fi
    if getent passwd sv >/dev/null 2>&1; then
        userdel sv || { echo "sv postun: userdel sv failed" >&2; exit 1; }
    fi
    if getent group sv >/dev/null 2>&1; then
        groupdel sv || { echo "sv postun: groupdel sv failed" >&2; exit 1; }
    fi
    if getent group sv-ctl >/dev/null 2>&1; then
        groupdel sv-ctl || { echo "sv postun: groupdel sv-ctl failed" >&2; exit 1; }
    fi
fi
if [ -d /etc/sv ]; then
    if ! rmdir /etc/sv 2>/dev/null; then
        echo "sv postun: note: /etc/sv retained (config or non-empty)" >&2
    fi
fi
exit 0
