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

%description
Non-privileged userspace daemon and CLI for Panasonic CF-SV1 thermal and
power control, with an out-of-tree kernel module and systemd/udev rules.

%install
install -D -m 0755 %{_sourcedir}/sv %{buildroot}%{_bindir}/sv
install -D -m 0644 %{_sourcedir}/panasonic-ec.ko %{buildroot}/lib/modules/%{kver}/extra/panasonic-ec.ko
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
%attr(0644,root,root) /lib/modules/%{kver}/extra/panasonic-ec.ko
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
if command -v systemd-sysusers >/dev/null 2>&1; then
    systemd-sysusers /usr/lib/sysusers.d/sv.conf || :
fi
if command -v systemd-tmpfiles >/dev/null 2>&1; then
    systemd-tmpfiles --create /usr/lib/tmpfiles.d/sv.conf || :
fi
kver="$(uname -r)"
if [ -d "/lib/modules/$kver" ] && [ -f "/lib/modules/$kver/extra/panasonic-ec.ko" ] && command -v depmod >/dev/null 2>&1; then
    depmod -a "$kver" || :
fi
if command -v systemctl >/dev/null 2>&1; then
    systemctl daemon-reload || :
fi
if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules || :
fi
exit 0

%postun -p /bin/sh
if command -v systemctl >/dev/null 2>&1; then
    systemctl daemon-reload || :
fi
if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules || :
fi
kver="$(uname -r)"
if [ -d "/lib/modules/$kver" ] && command -v depmod >/dev/null 2>&1; then
    depmod -a "$kver" || :
fi
exit 0
