# RPM packaging skeleton (static-checked only in the offline gate; rpmbuild is
# not installed). Stage the listed artifacts in %{_sourcedir} before building.
%global debug_package %{nil}
%global kver %(uname -r)

Name:           sv
Version:        0.1.0
Release:        1%{?dist}
Summary:        Panasonic CF-SV1 thermal and power governor
License:        GPL-2.0-only
BuildArch:      x86_64
Requires:       systemd
Requires:       dkms

%description
Non-privileged userspace daemon and CLI for Panasonic CF-SV1 thermal and
power control, with an out-of-tree kernel module and systemd/udev rules.

%install
install -D -m 0755 %{_sourcedir}/sv %{buildroot}%{_bindir}/sv
install -D -m 0644 %{_sourcedir}/Makefile %{buildroot}/usr/src/panasonic-ec-0.1.0/Makefile
install -D -m 0644 %{_sourcedir}/panasonic-ec.c %{buildroot}/usr/src/panasonic-ec-0.1.0/panasonic-ec.c
install -D -m 0644 %{_sourcedir}/panasonic-ec-core.h %{buildroot}/usr/src/panasonic-ec-0.1.0/panasonic-ec-core.h
install -D -m 0644 %{_sourcedir}/dkms.conf %{buildroot}/usr/src/panasonic-ec-0.1.0/dkms.conf
install -D -m 0644 %{_sourcedir}/sv.service %{buildroot}/usr/lib/systemd/system/sv.service
install -D -m 0644 %{_sourcedir}/sv.sysusers.conf %{buildroot}/usr/lib/sysusers.d/sv.conf
install -D -m 0644 %{_sourcedir}/sv.tmpfiles.conf %{buildroot}/usr/lib/tmpfiles.d/sv.conf
install -D -m 0644 %{_sourcedir}/modules-load.conf %{buildroot}/usr/lib/modules-load.d/panasonic-ec.conf
install -D -m 0644 %{_sourcedir}/70-panasonic-ec.rules %{buildroot}/usr/lib/udev/rules.d/70-panasonic-ec.rules
install -D -m 0644 %{_sourcedir}/config.toml %{buildroot}/etc/sv/config.toml
install -D -m 0644 %{_sourcedir}/README.md %{buildroot}/usr/share/doc/sv/README.md

%files
%defattr(-,root,root,-)
%attr(0755,root,root) %{_bindir}/sv
%attr(0644,root,root) /usr/src/panasonic-ec-0.1.0/Makefile
%attr(0644,root,root) /usr/src/panasonic-ec-0.1.0/panasonic-ec.c
%attr(0644,root,root) /usr/src/panasonic-ec-0.1.0/panasonic-ec-core.h
%attr(0644,root,root) /usr/src/panasonic-ec-0.1.0/dkms.conf
%attr(0644,root,root) /usr/lib/systemd/system/sv.service
%attr(0644,root,root) /usr/lib/sysusers.d/sv.conf
%attr(0644,root,root) /usr/lib/tmpfiles.d/sv.conf
%attr(0644,root,root) /usr/lib/modules-load.d/panasonic-ec.conf
%attr(0644,root,root) /usr/lib/udev/rules.d/70-panasonic-ec.rules
%attr(0644,root,root) %config(noreplace) /etc/sv/config.toml
%attr(0644,root,root) /usr/share/doc/sv/README.md

%post -p /bin/sh
set -e
for tool in systemd-sysusers systemd-tmpfiles depmod systemctl udevadm dkms modinfo; do
    command -v "$tool" >/dev/null 2>&1 || { echo "sv post: required tool missing: $tool" >&2; exit 1; }
done
kver="$(uname -r)"
[ -d "/lib/modules/$kver/build" ] || { echo "sv post: kernel headers/build tree missing: /lib/modules/$kver/build" >&2; exit 1; }
[ -f "/lib/modules/$kver/build/Makefile" ] || { echo "sv post: kernel build Makefile missing: /lib/modules/$kver/build/Makefile" >&2; exit 1; }
[ -f /usr/src/panasonic-ec-0.1.0/dkms.conf ] || { echo "sv post: DKMS source missing: /usr/src/panasonic-ec-0.1.0/dkms.conf" >&2; exit 1; }
if ! dkms status -m panasonic-ec -v 0.1.0 2>/dev/null | grep -Fq 'panasonic-ec/0.1.0'; then
    dkms add -m panasonic-ec -v 0.1.0 || { echo "sv post: dkms add failed" >&2; exit 1; }
fi
st=""
if dkms status -m panasonic-ec -v 0.1.0 -k "$kver" >/dev/null 2>&1; then
    st="$(dkms status -m panasonic-ec -v 0.1.0 -k "$kver")"
fi
if printf '%s\n' "$st" | grep -Fq ": installed"; then
    :
elif printf '%s\n' "$st" | grep -Fq ": built"; then
    dkms install -m panasonic-ec -v 0.1.0 -k "$kver" || { echo "sv post: dkms install failed for $kver" >&2; exit 1; }
else
    dkms build -m panasonic-ec -v 0.1.0 -k "$kver" || { echo "sv post: dkms build failed for $kver" >&2; exit 1; }
    dkms install -m panasonic-ec -v 0.1.0 -k "$kver" || { echo "sv post: dkms install failed for $kver" >&2; exit 1; }
fi
dkms status -m panasonic-ec -v 0.1.0 -k "$kver" | grep -Fq ": installed" || { echo "sv post: DKMS status not installed for $kver" >&2; exit 1; }
modpath="$(modinfo -k "$kver" -F filename panasonic_ec)" || { echo "sv post: modinfo failed for $kver" >&2; exit 1; }
[ -n "$modpath" ] && [ -f "$modpath" ] || { echo "sv post: installed module file missing for $kver" >&2; exit 1; }
vermagic="$(modinfo -k "$kver" -F vermagic panasonic_ec)" || { echo "sv post: modinfo vermagic failed for $kver" >&2; exit 1; }
case "$vermagic" in *"$kver"*) ;; *) echo "sv post: vermagic mismatch for $kver" >&2; exit 1 ;; esac
systemd-sysusers /usr/lib/sysusers.d/sv.conf || { echo "sv post: systemd-sysusers failed" >&2; exit 1; }
systemd-tmpfiles --create /usr/lib/tmpfiles.d/sv.conf || { echo "sv post: systemd-tmpfiles failed" >&2; exit 1; }
depmod -a "$kver" || { echo "sv post: depmod failed" >&2; exit 1; }
systemctl daemon-reload || { echo "sv post: systemctl daemon-reload failed" >&2; exit 1; }
udevadm control --reload-rules || { echo "sv post: udevadm reload-rules failed" >&2; exit 1; }
exit 0

%postun -p /bin/sh
set -e
for tool in depmod systemctl udevadm getent dkms; do
    command -v "$tool" >/dev/null 2>&1 || { echo "sv postun: required tool missing: $tool" >&2; exit 1; }
done
if [ "${1:-0}" -eq 0 ]; then
    for tool in userdel groupdel; do
        command -v "$tool" >/dev/null 2>&1 || { echo "sv postun: required tool missing: $tool" >&2; exit 1; }
    done
    if dkms status -m panasonic-ec -v 0.1.0 2>/dev/null | grep -Fq 'panasonic-ec/0.1.0'; then
        dkms remove -m panasonic-ec -v 0.1.0 --all || { echo "sv postun: dkms remove failed" >&2; exit 1; }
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
if [ "${1:-0}" -eq 0 ]; then
    if getent passwd sv >/dev/null 2>&1; then
        userdel sv || { echo "sv postun: userdel sv failed" >&2; exit 1; }
    fi
    if getent group sv >/dev/null 2>&1; then
        groupdel sv || { echo "sv postun: groupdel sv failed" >&2; exit 1; }
    fi
fi
if [ -d /etc/sv ]; then
    if ! rmdir /etc/sv 2>/dev/null; then
        echo "sv postun: note: /etc/sv retained (conffile or non-empty)" >&2
    fi
fi
exit 0
