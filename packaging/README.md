# sv packaging and deployment notes (M4 offline skeleton, M4-5 hardening)

This directory holds the systemd/udev/sysusers/tmpfiles/modules-load files and
the Debian/RPM/Arch/DKMS packaging skeletons for `sv` 0.1.0. Everything here is
offline-only in the gate: no package is installed, no service is enabled or
started, no module is loaded, no account/group/udev path is changed on the real
system. Real-machine deployment, soak and rollback remain unverified and require
the M4 verifier prerequisites; long-term authorization/rollback boundaries are
in `docs/authorization.md`. This document does not claim M4, M3 or M2 complete.

## Package contents and install paths

Debian (`sv_0.1.0-1_amd64.deb`), RPM and Arch payloads:

- `/usr/bin/sv` (0755): daemon/CLI binary.
- `/lib/modules/<uname -r>/extra/panasonic-ec.ko` (0644): prebuilt module.
- `/usr/src/panasonic-ec-0.1.0/{Makefile,panasonic-ec.c,panasonic-ec-core.h,dkms.conf}` (0644): DKMS source.
- `/usr/lib/systemd/system/sv.service` (0644): non-privileged unit (`User=sv`, `Group=sv`, `ExecReload=/bin/kill -HUP $MAINPID`, `RestartPreventExitStatus=2`, `ProtectSystem=strict`, `ReadWritePaths=/run/sv`; no `ProtectKernelTunables=yes` because hwmon and `no_turbo` are written). `systemctl reload sv` triggers `ExecReload` (SIGHUP) for config reload.
- `/usr/lib/sysusers.d/sv.conf` (0644): creates group/user `sv` with home `/run/sv` and shell `/usr/sbin/nologin`.
- `/usr/lib/tmpfiles.d/sv.conf` (0644): creates `/run/sv 0755 sv sv -` and `/etc/sv 0755 root root -`.
- `/usr/lib/modules-load.d/panasonic-ec.conf` (0644): boot-time module load entry (`panasonic-ec` artifact stem; canonical `modinfo` name `panasonic_ec`).
- `/usr/lib/udev/rules.d/70-panasonic-ec.rules` (0644): permission-only rules for hwmon and `intel_pstate/no_turbo`.
- `/etc/sv/config.toml` (0644, conffile): default configuration.
- `/usr/share/doc/sv/README.md` (0644): this document.

Runtime dependency is only `systemd`. There is no scripting runtime helper, no
ACPI helper tool and no DKMS dependency (DKMS source is shipped as a transition
path, not required for the prebuilt module). Development scripts, tests,
evidence, `target/`, `.git` and repository files are not part of the package.
Debian maintainer scripts are POSIX `/bin/sh` and fail loudly (never silently
ignore missing tools or failed commands): `postinst` requires
`systemd-sysusers`, `systemd-tmpfiles`, `depmod`, `systemctl`, `udevadm` and the
installed module, then runs sysusers/tmpfiles/depmod/daemon-reload/reload-rules;
`postrm` (remove/purge) strictly runs daemon-reload/reload-rules/depmod, removes
`/run/sv`, only attempts `rmdir /etc/sv` when empty (conffile policy: never
`rm -rf /etc/sv`), and on purge removes the `sv` user/group when present
(`userdel`/`groupdel` checked and required only when their entries exist).
RPM `%post`/`%postun` scriptlets follow the same strict policy; Arch uses
`packaging/arch/sv.install` `post_install`/`post_remove`. No scriptlet enables or
starts the service, loads the module, writes EC/ACPI values or touches EPP or
platform profile settings.

Build helper (never packaged): `packaging/deb/build-deb.sh` builds the release
binary offline (`CARGO_NET_OFFLINE=true`, `--offline --locked`) and packages the
existing `kernel/panasonic-ec/panasonic-ec.ko` (if missing, run
`scripts/m3-offline-check.sh` first) plus the payload above. Its output path can
be passed as `$1`; default is the ignored M4-5 evidence name
`ec/evidence/m4/m4-5-sv_0.1.0-1_amd64.deb`. The offline gate always passes a
temporary path and never overwrites historical `ec/evidence/m4/` artifacts.
`packaging/rpm/sv.spec` and `packaging/arch/PKGBUILD` are skeletons checked
syntax/statically only because `rpmbuild`/`makepkg` are absent; no RPM/Arch
build is claimed.

## DKMS transition, signing and module naming

The module filename is `panasonic-ec.ko` (stem `panasonic-ec`), while
`modinfo -F name` reports `panasonic_ec`. The modules-load file uses the
artifact stem; kmod module lookup normalizes hyphen/underscore names locally,
but this naming risk must be verified on the target boot path. If a target
loader fails to resolve one form, test the alternate form without changing the
artifact filename.

DKMS is a transition path for kernels other than the packaged one. `dkms.conf`
uses `/lib/modules/${kernelver}/build` and the DKMS build tree; `AUTOINSTALL`
rebuilds on kernel updates when DKMS is configured, but neither package scripts
nor this repository installs/enables DKMS automatically. Secure Boot requires
MOK enrollment and signing of the prebuilt and/or DKMS-built module; no signing
key or enrollment is performed here and the signing procedure must be
completed/verified before real-machine use. Keep the old stack uninstalled and
its backup untouched until soak passes.

## Real-machine precheck, deployment, soak and rollback (NOT executed here)

Only after the M4 offline verifier PASS and the authorization/single-writer
checks in `docs/authorization.md` (do not restore the old stack):

1. **Host precheck**: confirm old stack is uninstalled/stopped with backup
   intact, no old module/sysfs/service/udev/account residue, DMI `CFSV1-2`,
   kernel `7.0.0-48-generic`, module sha256 matches the offline build, and
   back up `/etc/sv/config.toml`. Required tools must be present:
   `systemd-sysusers`, `systemd-tmpfiles`, `depmod`, `udevadm`, `systemctl`
   (also `stat`/`getfacl` for permission checks, `userdel`/`groupdel`/`getent`
   for purge). Verify with `command -v` before installation.
2. **Install**: use the distribution package tool (for example
   `dpkg --install <deb>`), or the RPM/Arch equivalent once a real build
   exists. Do not load the module manually. Maintainer scripts will fail
   loudly if a required tool/module step is missing; capture the error and
   stop rather than bypassing it.
3. **Permissions**: verify sysusers/tmpfiles created `/run/sv` (`0755 sv:sv`),
   `/etc/sv`, and `/etc/sv/config.toml` (`0644 root:root`). Verify hwmon attrs
   group `sv` with write attrs `0664` and read attrs `0444` via `stat`/
   `getfacl`. Verify `intel_pstate/no_turbo` is `0664 sv` and actually writable
   by the `sv` group (for example `getfacl` + a controlled `sv`-group write
   test that restores its value; do not write EC/ACPI values). The permission
   rule matches every `cpu` add/change event (`KERNEL=="cpu*"`) without a
   `TEST` guard so later cpu events can retry; if still missing, as root run
   the approved permission re-trigger/reload:
   `udevadm control --reload-rules` and
   `udevadm trigger --action=change --subsystem-match=cpu`, then recheck
   `stat`/`getfacl` and `sv`-group write access. Never use a root helper/socket
   or write the `no_turbo` value in a rule; if the permission cannot be granted
   reliably, stop and report for verifier/design review.
4. **Load/start**: after approval and DMI/kernel checks, let modules-load or
   the approved module installation path load the module (no direct bare EC
   writes); confirm default `ownership=firmware`, hwmon/temps/errors baseline
   and default load's zero ordinary control/EC writes. Enable and start
   `sv.service` through the distribution service manager (enable/start are
   deployment actions, not package-script actions). Confirm the daemon runs as
   `User=sv`/`Group=sv` with no capabilities, `/run/sv/state.json` has
   `schema_version=1` and phase/ownership=managed/heartbeat, and `sv status`/
   `sv doctor`/`sv --json` shapes and control placement (curve/PL/no_turbo)
   are correct; confirm no EPP/platform profile writes and PPD is report-only.
5. **Fault/soak**: run the approved long-run soak and fault drills (watchdog
   heartbeat expiry, daemon SIGTERM/SIGINT, invalid config SIGHUP then valid
   SIGHUP, module unload/reload handback, sensor-loss cool/release, external
   ownership/PL/curve drift reapply, state-write/control-write fail-safe). Run
   `systemd-analyze security sv.service` and retain full output. Old stack
   restore drill remains carry-over, not executed by default; it needs separate
   authorization, backup verification, single writer and rollback.
6. **Rollback**: stop/disable `sv.service` gracefully (SIGTERM causes daemon
   handback to firmware; state becomes stopped); verify `ownership=firmware`,
   `pwm1_enable=3`, curve cool, heartbeat 0 (if the daemon is unresponsive,
   wait for kernel watchdog or use the approved sysfs handback command; never
   write EC values directly). Then remove/disable the unit, udev rules,
   sysusers/tmpfiles/modules-load entries, remove the package and unload the
   module via distribution tooling; on Debian purge, `postrm` removes `/run/sv`
   and the `sv` user/group when present, and only removes an empty `/etc/sv`
   (conffile config stays unless purge/conffile policy removes it). Restore the
   config backup if needed; confirm no module/sysfs/process/udev/account payload
   residue. Keep the old stack uninstalled and its backup intact; do not
   restore it without separate authorization and its own rollback evidence.

## `no_turbo` permission rule risk (unverified)

`systemd/70-panasonic-ec.rules` keeps the hwmon group-ownership rule and adds a
permissions-only rule matching `SUBSYSTEM=="cpu", ACTION=="add|change",
KERNEL=="cpu*"` that runs only `/usr/bin/chgrp sv` and `/usr/bin/chmod 0664` on
`/sys/devices/system/cpu/intel_pstate/no_turbo`; it never writes the `no_turbo`
value, never writes EC/ACPI and never starts a script or service. The kernel
exposes that node as `0644 root:root`, so group ownership alone is insufficient.
Real-machine availability across boot/intel_pstate driver load timing remains
an open assumption (design section 8); the wildcard event match + no `TEST`
guard improves retry opportunity but does not prove the node appears before or
after an event. This is unverified: M4 real deployment must perform the precheck
and permission test above, record results, and stop/report if unavailable. A
privileged helper/socket or service-time permission setup would be outside the
non-privileged design; the permission-only udev rule is retained and flagged.

## Offline verification record

Offline evidence is written under `ec/evidence/m4/` (ignored): M4-5 files record
tool versions, cargo test/clippy/build, line budgets, static scans, temporary
root `systemd-analyze verify`/sysusers/tmpfiles checks, `udevadm verify`, deb
build/inspect and hashes, the M3 regression, clean-copy gate compatibility and
git/system read-only checks. `rpmbuild`/`makepkg` are absent and recorded as
missing; RPM/Arch files are syntax/static checked only. Historical evidence
files and the old deb artifact are not modified by the M4-5 gate.
