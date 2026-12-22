# sv packaging and deployment notes (M4 offline skeleton)

This directory holds the systemd/udev/sysusers/tmpfiles/modules-load files and
the Debian/ RPM/ Arch/ DKMS packaging skeletons for `sv` 0.1.0. Everything in
this round is offline-only: no package was installed, no service was enabled or
started, no module was loaded, and no system path was changed. Real-machine
deployment, soak and rollback remain unverified and require the M4 verifier
prerequisites; long-term authorization/rollback boundaries are in
`docs/authorization.md`. This document does not claim M4, M3 or M2 is complete.

## Package contents and install paths

The Debian package (`sv_0.1.0-1_amd64.deb`) and the RPM/Arch skeletons use the
same payload:

- `/usr/bin/sv` (0755): daemon/CLI binary.
- `/lib/modules/<uname -r>/extra/panasonic-ec.ko` (0644): prebuilt module.
- `/usr/src/panasonic-ec-0.1.0/{Makefile,panasonic-ec.c,panasonic-ec-core.h,dkms.conf}` (0644): DKMS source.
- `/usr/lib/systemd/system/sv.service` (0644): non-privileged unit (`User=sv`, `Group=sv`, `ProtectSystem=strict`, `ReadWritePaths=/run/sv`; no `ProtectKernelTunables=yes` because hwmon and `no_turbo` are written).
- `/usr/lib/sysusers.d/sv.conf` (0644): creates group/user `sv` with home `/run/sv` and shell `/usr/sbin/nologin`.
- `/usr/lib/tmpfiles.d/sv.conf` (0644): creates `/run/sv 0755 sv sv -` and `/etc/sv 0755 root root -`.
- `/usr/lib/modules-load.d/panasonic-ec.conf` (0644): boot-time module load entry.
- `/usr/lib/udev/rules.d/70-panasonic-ec.rules` (0644): permission-only rules for hwmon and `intel_pstate/no_turbo`.
- `/etc/sv/config.toml` (0644, conffile): default configuration.
- `/usr/share/doc/sv/README.md` (0644): this document.

Package runtime dependency is only `systemd`. There is no scripting runtime
helper, no ACPI call helper tool, and no DKMS dependency (DKMS source is shipped
as a transition path, not required for the prebuilt module). Development scripts, tests,
evidence, `target/`, `.git` and repository files are not part of the package.
Maintainer scripts are POSIX `/bin/sh`; on install they only run guarded
sysusers/tmpfiles setup, `depmod` for the running kernel when applicable, and
systemd/udev configuration reload. They never enable/start the service and
never load the module on their own. The package does not write EC/ACPI values,
EPP or platform profile settings.

Build helpers (never packaged): `packaging/deb/build-deb.sh` builds the release
binary offline (`CARGO_NET_OFFLINE=true`, `--offline --locked`) and packages the
existing `kernel/panasonic-ec/panasonic-ec.ko` (if missing, build the module
first via `scripts/m3-offline-check.sh`) plus the payload above. Its default
output is `ec/evidence/m4/sv_0.1.0-1_amd64.deb` (ignored evidence directory).
`packaging/rpm/sv.spec` and `packaging/arch/PKGBUILD` are skeletons checked
statically only in this offline gate because `rpmbuild`/`makepkg` are absent;
no package build is claimed for them.

## DKMS transition, signing and module naming

The module filename is `panasonic-ec.ko` (stem `panasonic-ec`), while
`modinfo -F name` reports `panasonic_ec`. The modules-load file uses
`panasonic-ec` matching the artifact stem; kmod normalizes hyphen/underscore
module names so both forms resolve locally, but this naming risk must be
verified on the target boot path. If a target loader fails to resolve one form,
test the alternate form without changing the artifact filename.

DKMS is a transition path for kernels other than the packaged one. The shipped
`dkms.conf` uses `/lib/modules/${kernelver}/build` and the DKMS build tree; it
has `AUTOINSTALL="yes"` so DKMS rebuilds on kernel updates when DKMS is
configured, but neither the package scripts nor this repository installs or
enables DKMS automatically. Secure Boot requires MOK enrollment and signing of
the prebuilt and/or DKMS-built module; no signing key or enrollment is performed
here and the signing procedure must be completed/verified before real-machine
use. Keep the old stack uninstalled and its backup untouched until soak passes.

## Real-machine deployment / rollback plan (NOT executed in this round)

Only after the M4 verifier prerequisites under `docs/authorization.md` and the
single-writer/safety checks are satisfied (do not restore the old stack):

1. Confirm the old stack remains uninstalled/stopped with its backup intact;
   confirm the module sha256 matches the offline build and back up
   `/etc/sv/config.toml`.
2. Install the Debian package with the distribution package tool (for example
   `dpkg --install <deb>`), or use the RPM/Arch equivalent once a real build
   exists. Do not load the module manually.
3. Verify sysusers/tmpfiles created `/run/sv` owned by `sv:sv` and
   `/etc/sv/config.toml` is root-owned 0644; verify hwmon and `no_turbo`
   permissions with `stat`/`getfacl`.
4. Enable and start `sv.service` through the distribution service manager
   (enable/start are deployment actions, not package-script actions), then
   check `/run/sv/state.json` (`schema_version=1`, phase/ownership/heartbeat),
   temps, versioned CLI JSON and absence of EPP/platform-profile writes.
5. Run the approved long-run soak and fault drills (watchdog/heartbeat, module
   unload/reload, no daemon, invalid config, forbidden writes).
6. Rollback: stop `sv.service` gracefully so the daemon hands ownership back to
   firmware; if needed, verify/force `ownership=firmware` through the approved
   module sysfs interface; disable/remove the unit, udev/tmpfiles/sysusers
   entries and package; unload the module via the distribution module process;
   restore the backed-up config. Do not restore the old stack without separate
   authorization, single-writer confirmation and its own rollback.

## `no_turbo` permission rule risk (unverified)

`systemd/70-panasonic-ec.rules` keeps the existing hwmon group-ownership rule
and adds a permissions-only rule for
`/sys/devices/system/cpu/intel_pstate/no_turbo`: it runs `chgrp sv` and
`chmod 0664` only, never writes the `no_turbo` value, never writes EC/ACPI and
never starts a script or service. The kernel exposes that node as `0644
root:root`, so group ownership alone would not grant write access. Real-machine
availability across boot and intel_pstate driver load timing is an open
assumption (design section 8): the cpu0 add/change event may fire before or
after the node appears. This is not claimed verified; M4 real deployment must
check `stat`/`getfacl` and confirm `sv`-group write access (and record the
result). A safer alternative would require a privileged helper/socket or
service-time permission setup, both outside the non-privileged design, so the
permission-only udev rule is retained and flagged for real-machine validation.

## Offline verification record

Offline evidence is written under `ec/evidence/m4/` (ignored): tool versions,
`systemd-analyze verify` in a temporary root, sysusers/tmpfiles offline checks,
`udevadm verify`, package build/inspect outputs, static scans, default config
roundtrip and git/system state checks. `rpmbuild` and `makepkg` were absent and
are recorded as missing; their skeletons were syntax/static checked only.
