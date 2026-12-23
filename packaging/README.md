# sv packaging and deployment notes (M4 offline skeleton, M6B 0.1.0-2 DKMS-only packaging, M6E/M6F doc sync)

This directory holds the systemd/udev/sysusers/tmpfiles/modules-load files and
the Debian/RPM/Arch/DKMS packaging skeletons for `sv` `0.1.0-2` (upstream/DKMS
module version `0.1.0`). The offline gate never installs packages, enables or
starts services, loads modules, or changes accounts/udev/system paths on the
host. Real-machine deployment, permissions, soak, rollback and cold boot were
executed under the authorization/evidence discipline recorded in
`docs/gates.md` and `docs/authorization.md`: M4-6 (historical `0.1.0-1`/48
kernel) is closed as passed with retained waivers; M6B (DKMS-only `0.1.0-2`
packaging, independent verifier PASS) and M6D (real cold boot into
`7.0.0-56-generic`, independent verifier PASS) are recorded there; the current
test machine runs `sv 0.1.0-2` on `7.0.0-56-generic` with the DKMS module for
56 only. `linux-image-7.0.0-48-generic` and `linux-headers-7.0.0-48-generic`
were purged by the user on 2026-12-23 07:59 (after M6D cold boot), so there is
currently no 48 kernel/headers/module and no 48 fallback boot entry (no kernel
package was reinstalled); M6B/M6D 48 records are historical time points. The
old `sv` stack remains uninstalled/not restored. M6-3 (long full-load soak) and
M6-4 (RTC controllable auto-wake partial items) waivers remain; M6F is a
documentation-only closeout (current 56-only state; no evidence/system/code/
packaging change); this document does not claim M0–M6 complete or M2/M3
complete.

## Package contents and install paths

Debian (`sv_0.1.0-2_amd64.deb`), RPM and Arch payloads:

- `/usr/bin/sv` (0755): daemon/CLI binary.
- `/usr/src/panasonic-ec-0.1.0/{Makefile,panasonic-ec.c,panasonic-ec-core.h,dkms.conf}` (0644): DKMS source (the only module source in the package; no prebuilt `.ko` payload).
- `/usr/lib/systemd/system/sv.service` (0644): non-privileged unit (`User=sv`, `Group=sv`, `ExecReload=/bin/kill -HUP $MAINPID`, `RestartPreventExitStatus=2`, `ProtectSystem=strict`, `ReadWritePaths=/run/sv`; no `ProtectKernelTunables=yes` because hwmon and `no_turbo` are written). `systemctl reload sv` triggers `ExecReload` (SIGHUP) for config reload.
- `/usr/lib/sysusers.d/sv.conf` (0644): creates group/user `sv` with home `/run/sv` and shell `/usr/sbin/nologin`.
- `/usr/lib/tmpfiles.d/sv.conf` (0644): creates `/run/sv 0755 sv sv -` and `/etc/sv 0755 root root -`.
- `/usr/lib/modules-load.d/panasonic-ec.conf` (0644): boot-time module load entry (`panasonic-ec` artifact stem; canonical `modinfo` name `panasonic_ec`).
- `/usr/lib/udev/rules.d/70-panasonic-ec.rules` (0644): permission-only rules for hwmon and `intel_pstate/no_turbo`.
- `/etc/sv/config.toml` (0644, conffile): default configuration.
- `/usr/share/doc/sv/README.md` (0644): this document.

Runtime dependencies: the installed runtime stack needs only `systemd`. The
package installation dependency set is `Depends: systemd, dkms` on Debian
(`depends=('systemd' 'dkms')` Arch, `Requires: systemd` + `Requires: dkms`
RPM): `dkms` is required at install/kernel-update time to register, build and
install the out-of-tree module (user requirement 2026-12-23), not as a runtime
process helper. There is no scripting runtime helper and no ACPI helper tool.
Development scripts, tests, evidence, `target/`, `.git` and repository files
are not part of the package.
Debian maintainer scripts are POSIX `/bin/sh` and fail loudly (never silently
ignore missing tools or failed commands):
- `postinst` (configure) requires `systemd-sysusers`, `systemd-tmpfiles`,
  `depmod`, `systemctl`, `udevadm`, `dkms` and `modinfo`; requires the running
  kernel's headers/build tree (`/lib/modules/$(uname -r)/build/Makefile`) and
  `/usr/src/panasonic-ec-0.1.0/dkms.conf` (clear non-zero failure if missing, no
  network/apt); idempotently registers `panasonic-ec/0.1.0` via `dkms add`,
  builds and installs it for `$(uname -r)` (`dkms build`/`dkms install`, skipped
  when already built/installed for that kernel), then verifies `dkms status`
  shows `installed`, `modinfo -k $(uname -r) -F filename panasonic_ec` resolves
  to an existing file and its `vermagic` contains the kernel release; finally
  runs sysusers/tmpfiles/depmod/daemon-reload/reload-rules.
- `prerm` (`remove|deconfigure`) removes the `panasonic-ec/0.1.0` DKMS
  registration (`dkms remove -m panasonic-ec -v 0.1.0 --all`) only when DKMS
  reports it registered (safe no-op otherwise). It never runs on
  `upgrade`/`failed-upgrade`, so upgrades keep working modules.
- `postrm` (`remove|purge`) strictly runs an idempotent DKMS removal fallback
  (only if still registered), daemon-reload/reload-rules/depmod, removes
  `/run/sv`, only attempts `rmdir /etc/sv` when empty (conffile policy: never
  `rm -rf /etc/sv`), and on purge removes the `sv` user/group when present
  (`userdel`/`groupdel` checked and required only when their entries exist).

RPM `%post`/`%postun` scriptlets follow the same strict policy; Arch uses
`packaging/arch/sv.install` `post_install`/`post_remove`. No scriptlet enables or
starts the service, loads or unloads the kernel module, writes
EC/ACPI values or touches EPP or platform profile settings.

Known static limitation (RPM/Arch, not built or exercised because `rpmbuild`/
`makepkg` are absent): their DKMS cleanup is currently in Arch `post_remove` /
RPM `%postun`, which run after package files (including
`/usr/src/panasonic-ec-0.1.0`) are removed; on real uninstall the `dkms remove`
ordering should be moved to `pre_remove` / `%preun` (final erase only) and
exercised in a real package build/uninstall. This was kept unchanged in M6E
to avoid changing untested packaging artifacts; Debian `prerm` already removes
the DKMS registration before file removal and is verified by the offline deb
build/inspect gate.

Version relationship: the Debian package version is `0.1.0-2` (upstream `0.1.0`,
Debian revision `2`), while the DKMS module/package version stays
`PACKAGE_NAME="panasonic-ec"`, `PACKAGE_VERSION="0.1.0"` with source directory
`/usr/src/panasonic-ec-0.1.0`. Historical `0.1.0-1` deb artifacts and evidence
remain untouched.

## Single module path policy and upgrade

The package ships no static `/lib/modules/<kver>/extra/panasonic-ec.ko`. The
only installed module path is created by DKMS from `/usr/src/panasonic-ec-0.1.0`
(under Ubuntu/DKMS 3.2.2: `/lib/modules/<kver>/updates/dkms/panasonic-ec.ko`, or
the compressed equivalent if configured). Upgrading from `0.1.0-1` to `0.1.0-2`
lets dpkg remove the old `extra/panasonic-ec.ko`; after install `modinfo -k
<kver> panasonic_ec` and the kernel module dependency lookup
(`--show-depends` with the target kernel release) must
resolve only the DKMS path, with no duplicate `extra` module. Only the running
kernel's module is built/installed by `postinst`; other installed kernels (for
example `7.0.0-56-generic`) are built explicitly with
`dkms build -m panasonic-ec -v 0.1.0 -k <kver>` and
`dkms install -m panasonic-ec -v 0.1.0 -k <kver>` and are not loaded into the
running kernel. `AUTOINSTALL="yes"` in `dkms.conf` enables future kernel update
builds via DKMS's kernel postinst hook when DKMS is configured.

Build helper (never packaged): `packaging/deb/build-deb.sh` builds the release
binary offline (`CARGO_NET_OFFLINE=true`, `--offline --locked`) and packages the
payload above (12 files: binary, DKMS source/dkms.conf, systemd unit,
sysusers/tmpfiles/modules-load/udev rules, config, README; plus
DEBIAN/control+conffiles+postinst+prerm+postrm). Its output path can be passed
as `$1`; default is the ignored M6B evidence name
`ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb`. The offline gate always passes a
temporary path and never overwrites historical `ec/evidence/m4/` or `m6b-*`
artifacts. `packaging/rpm/sv.spec` and `packaging/arch/PKGBUILD` are skeletons
checked syntax/statically only because `rpmbuild`/`makepkg` are absent; no
RPM/Arch build is claimed.

## DKMS transition, signing and module naming

The module filename is `panasonic-ec.ko` (stem `panasonic-ec`), while
`modinfo -F name` reports `panasonic_ec`. The modules-load file uses the
artifact stem; kmod module lookup normalizes hyphen/underscore names locally,
but this naming risk must be verified on the target boot path. If a target
loader fails to resolve one form, test the alternate form without changing the
artifact filename.

DKMS is now the only module build/install path (no prebuilt module is shipped
since `0.1.0-2`; the historic `0.1.0-1` static `extra/panasonic-ec.ko` was
removed on upgrade and is not restored). `dkms.conf` uses
`/lib/modules/${kernelver}/build` and the DKMS build tree; the package
`Depends: systemd, dkms`; `AUTOINSTALL="yes"` enables rebuilds on kernel
updates once DKMS is installed, but package scripts never enable/start
services or load modules. Secure Boot requires MOK enrollment and signing of
the DKMS-built module; M6D observed Secure Boot disabled / Setup Mode and the
local MOK key not enrolled, so the kernel logged `panasonic_ec: loading
out-of-tree module taints kernel` / `module verification failed: signature
and/or required key missing - tainting kernel` even though modinfo shows a
PKCS#7 signature from the mint Secure Boot Module Signature key. No signing
key enrollment is performed here and the signing/enrollment procedure remains
to be completed/verified before a Secure Boot deployment; signing is not
claimed verified. Keep the old stack uninstalled and its backup untouched
until a separately authorized restore.

## Real-machine precheck, deployment, soak and rollback (procedure; execution record in `docs/gates.md`)

The procedure below is retained as the deployment checklist. It was executed
on the test machine under `docs/authorization.md` (M4-6 with historical
`0.1.0-1`/`7.0.0-48-generic`; M6B `0.1.0-2` DKMS-only packaging/upgrade and
(at the time) 48/56 module install (48 purged by user 2026-12-23 07:59; current
only 56); M6D real cold boot into `7.0.0-56-generic` with PID 848
`sv:sv` no CAP, managed/heartbeat1/errors clean/doctor healthy, permission
`0664 root:sv` plus sv-group write test, and AC-online policy balanced/17 W/
no_turbo=0). Keep the old stack uninstalled and its backup untouched; the
current live/waiver state is recorded in `docs/gates.md` and
`docs/test-report.md`, not inferred from this procedure.

1. **Host precheck**: confirm old stack is uninstalled/stopped with backup
   intact, no old module/sysfs/service/udev/account residue, DMI `CFSV1-2`,
   kernel `7.0.0-48-generic` (historical M4-6 example; the current machine
   runs `7.0.0-56-generic`), `dkms` installed with kernel headers/build tree,
   and back up `/etc/sv/config.toml`. Required tools must be present:
   `systemd-sysusers`, `systemd-tmpfiles`, `depmod`, `udevadm`, `systemctl`,
   `dkms`, `modinfo` (also `stat`/`getfacl` for permission checks,
   `userdel`/`groupdel`/`getent` for purge). Verify with `command -v` before
   installation.
2. **Install**: use the distribution package tool (for example
   `dpkg --install <deb>`), or the RPM/Arch equivalent once a real build
   exists (for `sv 0.1.0-2`, `postinst` registers/builds/installs the DKMS
   module for the running kernel and verifies its path/vermagic). Do not load
   the module manually. Maintainer scripts will fail loudly if a required
   tool/header/DKMS step is missing; capture the error and stop rather than
   bypassing it. For other installed kernels build/install with explicit
   `dkms build`/`dkms install` without loading them into the running kernel.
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
   module via distribution tooling (`prerm`/`postrm` remove the DKMS
   registration for `panasonic-ec/0.1.0` when present); on Debian purge,
   `postrm` removes `/run/sv` and the `sv` user/group when present, and only removes an empty `/etc/sv`
   (conffile config stays unless purge/conffile policy removes it). Restore the
   config backup if needed; confirm no module/sysfs/process/udev/account payload
   residue. Keep the old stack uninstalled and its backup intact; do not
   restore it without separate authorization and its own rollback evidence.

## `no_turbo` permission rule risk (verified in reload and cold boot; generic timing note retained)

`systemd/70-panasonic-ec.rules` keeps the hwmon group-ownership rule and adds a
permissions-only rule matching `SUBSYSTEM=="cpu", ACTION=="add|change",
KERNEL=="cpu*"` that runs only `/usr/bin/chgrp sv` and `/usr/bin/chmod 0664` on
`/sys/devices/system/cpu/intel_pstate/no_turbo`; it never writes the `no_turbo`
value, never writes EC/ACPI and never starts a script or service. The kernel
exposes that node as `0644 root:root`, so group ownership alone is insufficient.
M4-6 was originally recorded as an unverified timing assumption (wildcard event
match + no `TEST` guard improves retry opportunity); M4-6 reload/module-reload
paths and **M6D real cold boot on `7.0.0-56-generic` verified** the node as
`0664 root:sv`, hwmon write attrs `0664 root:sv`/read attrs `0444 root:sv`, and a
controlled `sv`-group write access test (rc 0) without writing EC/ACPI values.
The M4 cold-boot timing waiver is therefore closed for this machine/kernel; other
hardware/BIOS/kernel combinations remain unverified.

## Offline verification record

Offline evidence is written under `ec/evidence/m4/` and `ec/evidence/m6/`
(ignored): M4-5 files record tool versions, cargo test/clippy/build, line
budgets, static scans, temporary root `systemd-analyze verify`/sysusers/tmpfiles
checks, `udevadm verify`, deb build/inspect and hashes, the M3 regression,
clean-copy gate compatibility and git/system read-only checks; M6B records the
`0.1.0-2` DKMS-only packaging change, `Depends: systemd, dkms`, new deb
`m6b-sv_0.1.0-2_amd64.deb` (sha256
`d4cb6b980af7763a7363fd19dac5a3deab803502e2ea262018f4a66b53f170b9`), install/
upgrade/idempotent reinstall, 48/56 DKMS module paths/hashes/vermagic (at the
time; 48 purged by user 2026-12-23 07:59; current only 56 installed) and
`bash scripts/m4-offline-check.sh` exit 0 `M4 OFFLINE CHECK: OK` (evidence
`m6b-offline-check.log`). M6E/M6F update documentation only: no package rebuild,
no evidence/system/code/package/module changes; M6F records the current 56-only
state after the 48 purge; the installed `/usr/share/doc/sv/README.md`
inside the already-built deb remains the M6B build-time snapshot and the repo
documentation is authoritative. `rpmbuild`/`makepkg` are absent and recorded as
missing; RPM/Arch files are syntax/static checked only. Historical evidence
files and old deb artifacts are not modified by later gates.
