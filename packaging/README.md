# sv packaging and deployment notes (P4 offline: `sv 0.2.0-1`, DKMS `panasonic-ec/0.2.0`)

This directory holds the systemd/udev/sysusers/tmpfiles/modules-load files and
the Debian/RPM/Arch/DKMS packaging skeletons for `sv 0.2.0-1` (upstream/DKMS
module version `0.2.0`). P4 is **offline implementation/build/static
verification only**: no package was installed, upgraded, rolled back or
purged, no service was enabled/started/stopped/reloaded, no module was loaded
or unloaded, and no account/udev/system path was changed on the host. Real
installation, upgrade, rollback and permission timing remain for P5 or a
separate authorization/contract. The current test machine still runs the
historical `sv 0.1.0-2` / `panasonic-ec/0.1.0` on `7.0.0-56-generic` (the old
stack remains uninstalled/not restored; 48 kernel/headers were purged by the
user on 2026-12-23 07:59 and are historical M6B/M6D time points). M0–M6
historical records and waivers in `docs/gates.md`, `docs/authorization.md` and
`docs/contract.md` stay in force; P4 does not claim real-machine installation/
upgrade/rollback or verifier acceptance.

## Package contents and install paths

Debian (`p4-sv_0.2.0-1_amd64.deb`), RPM and Arch payloads (13 files in the deb):

- `/usr/bin/sv` (0755): daemon/CLI binary.
- `/usr/src/panasonic-ec-0.2.0/{Makefile,panasonic-ec.c,panasonic-ec-core.h,dkms.conf}` (0644): DKMS source copied from the P1-verified `kernel/panasonic-ec/` tree (the only module source in the package; no prebuilt `.ko` payload; `dkms.conf` has `PACKAGE_NAME="panasonic-ec"`, `PACKAGE_VERSION="0.2.0"`, `AUTOINSTALL="yes"`).
- `/usr/lib/systemd/system/sv.service` (0644): non-privileged unit (`User=sv`, `Group=sv`, `ExecReload=/bin/kill -HUP $MAINPID`, `RestartPreventExitStatus=2`, `ProtectSystem=strict`, `ReadWritePaths=/run/sv /var/lib/sv`; no `ProtectKernelTunables=yes` because hwmon and `no_turbo` are written). `/run/sv` holds runtime state; `/var/lib/sv` holds AC-edge intent files written by the `sv` daemon and user intents.
- `/usr/lib/sysusers.d/sv.conf` (0644): creates group/user `sv` (primary group `sv`, home `/run/sv`, shell `/usr/sbin/nologin`) and group `sv-ctl` (no hardcoded members/accounts). Desktop users are added explicitly by an administrator, e.g. `usermod -aG sv-ctl <user>`, after which they can write intent files and the manual-fan marker; postinst prints this hint and never changes user accounts.
- `/usr/lib/tmpfiles.d/sv.conf` (0644): exact active lines:
  `d /run/sv 0755 sv sv -`, `d /etc/sv 0755 root root -`,
  `d /var/lib/sv 2775 sv sv-ctl -`,
  `d /run/sv-sentinel 2775 sv sv-ctl -`,
  `f /run/sv-sentinel/manual-fan 0664 sv sv-ctl -`.
  `/var/lib/sv` is setgid `sv:sv-ctl` so new intent files inherit `sv-ctl`; `sv` keeps directory write access and `sv-ctl` members may write/rename user intents. `/run/sv-sentinel` contains only the user `manual-fan` marker now (no privileged governor/guard files), so 2775 allows `sv-ctl` members to create/remove/rename it.
- `/usr/lib/modules-load.d/panasonic-ec.conf` (0644): boot-time module load entry (`panasonic-ec` artifact stem; canonical `modinfo` name `panasonic_ec`).
- `/usr/lib/udev/rules.d/70-panasonic-ec.rules` (0644): permission-only rules:
  - hwmon: `SUBSYSTEM=="hwmon", ACTION=="add|change", ATTR{name}=="panasonic_ec", RUN+="/usr/bin/chgrp -R sv /sys%p"`.
  - `intel_pstate/no_turbo`: `SUBSYSTEM=="cpu", ACTION=="add|change", KERNEL=="cpu*", RUN+="/usr/bin/chgrp sv ..."`, `RUN+="/usr/bin/chmod 0664 ..."` (permission-only; no value write, no `TEST` guard so later cpu events can retry).
  - EPP: `SUBSYSTEM=="cpu", ACTION=="add|change", KERNEL=="cpu[0-9]*"`, `RUN+="/usr/bin/chgrp sv /sys/devices/system/cpu/%k/cpufreq/energy_performance_preference"`, `RUN+="/usr/bin/chmod 0664 /sys/devices/system/cpu/%k/cpufreq/energy_performance_preference"`. Glob `cpu[0-9]*` matches `cpu0..cpuN` only (not `cpufreq`/`cpuidle`). All rules are permission-only (`chgrp`/`chmod`), never write attribute values, start no script/service, use no root helper and do not touch the platform profile.
- `/etc/sv/config.toml` (0644, conffile): default configuration.
- `/usr/share/doc/sv/config.toml.default` (0644): byte-identical copy of `systemd/config.toml`, shipped so postinst can tell whether `/etc/sv/config.toml` is still the untouched default before migrating an old `/etc/sv.conf`.
- `/usr/share/doc/sv/README.md` (0644): this document.

Runtime dependencies: the installed runtime stack needs only `systemd`; the
package installation dependency set is `Depends: systemd, dkms` on Debian
(`depends=('systemd' 'dkms')` Arch, `Requires: systemd` + `Requires: dkms`
RPM). `dkms` is required at install/kernel-update time to register, build and
install the out-of-tree module, not as a runtime process helper. There is no
scripting runtime helper, no ACPI helper tool, no script-runtime file and
no static kernel module in the package. Development scripts, tests, evidence,
`target/`, `.git` and repository files are not part of the package.

## Maintainer scripts (Debian) and RPM/Arch equivalents

All scriptlets are strict POSIX `/bin/sh` (Arch `.install` is Bash) and fail
loudly: required tools/steps are checked and every failed command exits
non-zero; there is no `|| true` / `|| :` silent success. No scriptlet starts or
stops a service, loads/unloads a kernel module, writes EC/ACPI values or
changes autostart enablement.

- `postinst` (`configure`), fixed order:
  1. tool check (`systemd-sysusers systemd-tmpfiles depmod systemctl udevadm dkms modinfo chown chmod cmp mv rm getent`); kernel release, `/lib/modules/$(uname -r)/build/Makefile` and `/usr/src/panasonic-ec-0.2.0/dkms.conf` checks;
  2. **old DKMS cleanup**: if `dkms status -m panasonic-ec -v 0.1.0` reports `panasonic-ec/0.1.0`, run `dkms remove -m panasonic-ec -v 0.1.0 --all` (failure aborts postinst), then assert `panasonic-ec/0.1.0` no longer appears; no module unload and no service stop are performed;
  3. idempotent `dkms add/build/install -m panasonic-ec -v 0.2.0` for the running kernel; verify `dkms status ... : installed`, no 0.1.0 registration remains, and `modinfo -k <kver> -F filename/name/vermagic panasonic_ec` (existing file, name `panasonic_ec`, vermagic contains `<kver>`); user data/intents/config are untouched;
  4. `systemd-sysusers /usr/lib/sysusers.d/sv.conf`, `systemd-tmpfiles --create /usr/lib/tmpfiles.d/sv.conf`, assert `getent group sv-ctl`, then `chown sv:sv-ctl /var/lib/sv` and `chmod 2775 /var/lib/sv` (dpkg does not fix directory owner/mode; any failure aborts);
  5. **legacy config migration** (non-fatal): only when `/etc/sv.conf` exists and `/etc/sv/config.toml` is missing or byte-identical to `/usr/share/doc/sv/config.toml.default`, run `/usr/bin/sv config migrate --from /etc/sv.conf --to /etc/sv/config.toml.migrate.$$`; on success `chown root:root`, `chmod 0644` and `mv -f` onto `/etc/sv/config.toml` (old file kept, backup `/etc/sv.conf.bak`, message printed). On migration/tool/chown/chmod/mv failure, print a clear stderr warning, remove the temporary file, keep the old `/etc/sv.conf` and current new config, and still let postinst succeed. If `/etc/sv/config.toml` already differs from the default (user-modified), skip migration and print an explicit manual-migration hint; never delete `/etc/sv.conf` and never touch other `/etc/sv` files;
  6. strict `depmod -a <kver>`, `systemctl daemon-reload`, `udevadm control --reload-rules`, then print the `usermod -aG sv-ctl <user>` hint.
- `prerm` (`remove|deconfigure`): idempotent `dkms remove -m panasonic-ec -v 0.2.0 --all` only when DKMS reports `panasonic-ec/0.2.0` registered (failure aborts); `upgrade|failed-upgrade` leaves DKMS untouched so upgrades keep working modules.
- `postrm` (`remove|purge`): idempotent fallback `dkms remove -m panasonic-ec -v 0.2.0 --all` when still registered, strict `systemctl daemon-reload`, `udevadm control --reload-rules`, `depmod -a <kver>`, removes `/run/sv`, removes `/run/sv-sentinel/manual-fan` and attempts `rmdir /run/sv-sentinel` (failure only a note, never silent); `/etc/sv` is only removed when empty via `rmdir` (conffile policy, never `rm -rf`).
  - **remove** preserves `/var/lib/sv` intents and user data (and all config/backups).
  - **purge** removes only package-owned known intent files `/var/lib/sv/{tier,mode,turbo}` (if present, `rm -f` failure aborts), keeps any other user data and keeps a non-empty `/var/lib/sv` with a note; then removes accounts in order `userdel sv` → `groupdel sv` → `groupdel sv-ctl` (only if present; failures abort).
- RPM `%post`/`%preun`/`%postun` and Arch `sv.install` `post_install`/`post_upgrade`/`pre_remove`/`post_remove` mirror the same strict semantics: old 0.1.0 DKMS cleanup, 0.2.0 add/build/install/verification, sysusers/tmpfiles/chown/chmod, migration, hint, DKMS 0.2.0 cleanup, `/run` cleanup, account removal on final removal, and no `rm -rf` of user data. RPM/Arch pack the same 0.2.0 paths and `config.toml.default`; they preserve `/var/lib/sv` on uninstall (no separate purge hook). `rpmbuild` and `makepkg` are absent in this environment, so RPM/Arch are syntax/static checked only and no RPM/Arch build is claimed.

## Upgrade `sv 0.1.0-2` → `sv 0.2.0-1` and rollback (documented only; NOT executed)

Full command steps are recorded in `docs/contract.md §9.5` and `docs/gates.md`
P4. Summary only:

- Upgrade: install the new deb with the distribution package tool
  (`/usr/bin/dpkg --install ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb`). postinst
  removes the old `panasonic-ec/0.1.0` DKMS registration first, registers/
  builds/installs `panasonic-ec/0.2.0` for the running kernel, applies
  sysusers/tmpfiles/chown/chmod, migrates `/etc/sv.conf` only for a default
  config (backup `/etc/sv.conf.bak`), and reloads systemd/udev units/rules. It
  does not unload the already-loaded module or restart the running service.
  Verify `dkms status` shows only `panasonic-ec/0.2.0 ... installed`, the
  module path/vermagic, no static `extra/panasonic-ec.ko`, and that the old
  `sv 0.1.0-2` deb/`ec/evidence/m6` artifacts remain untouched.
- Rollback (requires the separately authorized P5 real-machine execution):
  stop the service first (SIGTERM handback, e.g. `systemctl stop sv`), then
  remove the 0.2.0 DKMS registration (`dkms remove -m panasonic-ec -v 0.2.0 --all`;
  stop if it fails), then install the preserved old package
  (`/usr/bin/dpkg --install /root/sv-next/ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb`).
  The old package does **not** automatically remove 0.2.0, so the explicit
  `dkms remove ... 0.2.0 --all` step is mandatory before reinstalling 0.1.0.
  Verify `dkms status` shows only `panasonic-ec/0.1.0 ... installed`, the old
  module path/hash (`64cbf0d6...`, `.ko.zst`) and no 0.2.0 residue; keep
  `/var/lib/sv` intents, config and backups. These steps were not executed on
  real hardware in P4; the current machine remains on `sv 0.1.0-2` /
  `panasonic-ec/0.1.0`.

## Single module path policy and DKMS transition

The package ships no static `/lib/modules/<kver>/extra/panasonic-ec.ko`. The
only installed module path is created by DKMS from `/usr/src/panasonic-ec-0.2.0`
(under Ubuntu/DKMS 3.2.2: `/lib/modules/<kver>/updates/dkms/panasonic-ec.ko`, or
the compressed equivalent if configured). `dkms.conf` uses
`/lib/modules/${kernelver}/build` and the DKMS build tree;
`AUTOINSTALL="yes"` enables future kernel-update builds once DKMS is installed.
Only the running kernel's module is built/installed by postinst; other kernels
require explicit `dkms build`/`dkms install` commands and are not loaded into
the running kernel. Secure Boot signing/MOK enrollment was not verified in
M6D/M6B (module taint observed; no key enrollment is performed here).

Build helper (never packaged): `packaging/deb/build-deb.sh` builds the release
binary offline (`CARGO_NET_OFFLINE=true`, `--offline --locked`) and packages the
payload above (13 files: binary, DKMS 0.2.0 source/dkms.conf, systemd unit,
sysusers/tmpfiles/modules-load/udev rules, config, default config, README; plus
DEBIAN/control+conffiles+postinst+prerm+postrm). Its output path can be passed
as `$1`; default is the ignored P4 evidence name
`ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb`. The offline gate always passes a
temporary path and never overwrites historical `ec/evidence/m4/` or `m6b-*`
artifacts. `packaging/rpm/sv.spec` and `packaging/arch/PKGBUILD` are skeletons
checked syntax/statically only because `rpmbuild`/`makepkg` are absent; no
RPM/Arch build is claimed.

## Permissions and udev risk notes

- `/var/lib/sv` is `2775 sv:sv-ctl` (setgid) and `/run/sv-sentinel` is
  `2775 sv:sv-ctl` with `manual-fan 0664 sv:sv-ctl`; user intent files written
  through the CLI are created atomically (same-directory temp file + sync +
  rename) with mode 0664 so `sv` can read them. Desktop users must be added to
  `sv-ctl` explicitly by an administrator (`usermod -aG sv-ctl <user>`); no
  account is hardcoded or modified automatically.
- `sv.service` has `ReadWritePaths=/run/sv /var/lib/sv` and keeps
  `ProtectSystem=strict`; `ProtectKernelTunables` is intentionally not enabled
  (hwmon, `no_turbo` and EPP sysfs nodes need writes). The unit still runs as
  `User=sv`/`Group=sv` without capabilities; no second service/helper/script was
  added.
- udev rules are permission-only (`chgrp`/`chmod`): hwmon recursive `sv` group,
  `intel_pstate/no_turbo` `cpu*` add/change, EPP `cpu[0-9]*` add/change on
  `/sys/devices/system/cpu/%k/cpufreq/energy_performance_preference`. They never
  write values, use no `TEST` guard for cpu events (so later events can retry),
  start no script/service and never touch the platform profile. Real-machine
  EPP driver-load timing on 0.2.0/56 is UNVERIFIED until P5; the historical
  `no_turbo`/hwmon cold-boot timing waiver was closed by M6D on 56 with
  `sv 0.1.0-2`, and the new EPP rule still needs real permission timing checks.

## Offline verification record (P4)

P4 evidence is under `ec/evidence/p4/` (ignored, never shipped): systemd/udev
file snapshots and static checks, cargo fmt/test/clippy/release logs
(**182 tests passed**: P3 179 + 3 new P3 observation-fix tests), `m3`/`m4`
offline gate logs (both exit 0), deb build/inspect/hash records (13 payload
files, default config matches `systemd/config.toml`, control scripts executable
and `sh -n`, `Version: 0.2.0-1`, `Depends: systemd, dkms`), script static scans
(no forbidden runtime/system-write tokens, no silent `|| true`/`|| :`), kernel
source/header and old-deb hash checks, read-only live host/old-repo checks,
and git checks. `ec/evidence/m0..m6/p1..p3` and historical deb artifacts were
not modified. Unverified in P4: real-machine install/upgrade/rollback/purge,
service/udev/permission timing on 0.2.0, real config migration, RPM/Arch actual
builds, `systemd-analyze security` on the new unit, and independent verifier
review; P5 or a separate contract/authorization covers those.
