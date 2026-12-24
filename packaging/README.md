# sv packaging and deployment notes (P6-CLI-1 Phase 1 offline build: `sv 0.2.0-4`, binary `sv 0.2.0`; DKMS `panasonic-ec/0.2.0`; historical P5-7 `sv 0.2.0-3`, P5-5 `sv 0.2.0-2` and P4 `sv 0.2.0-1`)

This directory holds the systemd/udev/sysusers/tmpfiles/modules-load files and
the Debian/RPM/Arch/DKMS packaging skeletons. The current source tree/build
binary reports `sv 0.2.0` (unchanged upstream version). The P6-CLI-1 offline
Debian package is `sv 0.2.0-4`
(`ec/evidence/p6/cli-sv_0.2.0-4_amd64.deb`; RPM `Version: 0.2.0` / `Release:
4`, Arch `pkgver=0.2.0` / `pkgrel=4` synced and statically checked only), with
DKMS module version `0.2.0` unchanged. P5-7 aligned the shipped default config
to the old machine: `[fan] mode = "pi"`, `[pl] mode = "auto"` +
`vendor_perf = true` (only AC + performance/staging; safety gates retained;
`to_toml` always emits `vendor_perf = true|false`); P6-CLI-1 keeps that default
unchanged. Historical offline packages remain: P5-7 `sv 0.2.0-3`
(`ec/evidence/p5/p5-7-sv_0.2.0-3_amd64.deb`, sha256
`47fa7174a0106509c441afa960e32dcad0733ed65e4c52642f448d595d30a320`), P5-5
`sv 0.2.0-2` (`ec/evidence/p5/p5-5-sv_0.2.0-2_amd64.deb`, sha256
`064f1d4625bc248ce7a17078f2ea44dfca0843c97936c0778e612001b3e5b664`), and P4
`sv 0.2.0-1`; all are retained untouched. **P6-CLI-1 Phase 1 is offline
source/packaging/docs/evidence only and does NOT deploy/install**: the current
test machine still runs the already-deployed `sv 0.2.0-3` from P5-8, its
online `/usr/bin/sv --version` prints `sv 0.2.0`, and its
`/etc/sv/config.toml` is the P5-7/P5-8 new default (`fan pi`, `pl auto` +
`vendor_perf true`, sha `8648d4a9...`, 150 B). Text below that describes online
`sv 0.2.0-1` / old config `c2b9c0b1...` is a historical time-point only. The
old `sv` stack remains uninstalled/not restored. Historical P4/P5 notes below
stay as time-point records: P4 was offline implementation/build/static
verification only (no package installed/upgraded/rolled back/purged, no
service/module changed, no account/udev/system path changed), and P5-7/P5-5
were offline-only rounds before P5-8 deployed `0.2.0-3`. The P4 verifier-FAIL
fix round was offline-only: Debian `preinst` cleans the old
`panasonic-ec/0.1.0` registration before dpkg removes the old source, RPM
`%pre` and Arch `pre_install`/`pre_upgrade` mirror it, tmpfiles no longer
pre-creates an empty manual-fan marker, and `FsBackend::write_atomic` uses an
exclusive unique temp name. M0–M6 historical records and waivers in
`docs/gates.md`, `docs/authorization.md` and `docs/contract.md` stay in
force; P6-CLI-1 does not claim deployment, verifier PASS or real-machine
acceptance of the `0.2.0-4` package.

## Package contents and install paths

Debian (`p5-7-sv_0.2.0-3_amd64.deb`, P5-7 offline; historical P5-5
`p5-5-sv_0.2.0-2_amd64.deb` and P4 `p4-sv_0.2.0-1_amd64.deb`), RPM and Arch
payloads (13 files in the deb):

- `/usr/bin/sv` (0755): daemon/CLI binary.
- `/usr/src/panasonic-ec-0.2.0/{Makefile,panasonic-ec.c,panasonic-ec-core.h,dkms.conf}` (0644): DKMS source copied from the P1-verified `kernel/panasonic-ec/` tree (the only module source in the package; no prebuilt `.ko` payload; `dkms.conf` has `PACKAGE_NAME="panasonic-ec"`, `PACKAGE_VERSION="0.2.0"`, `AUTOINSTALL="yes"`).
- `/usr/lib/systemd/system/sv.service` (0644): non-privileged unit (`User=sv`, `Group=sv`, `ExecReload=/bin/kill -HUP $MAINPID`, `RestartPreventExitStatus=2`, `ProtectSystem=strict`, `ReadWritePaths=/run/sv /var/lib/sv`; no `ProtectKernelTunables=yes` because hwmon and `no_turbo` are written). `/run/sv` holds runtime state; `/var/lib/sv` holds AC-edge intent files written by the `sv` daemon and user intents.
- `/usr/lib/sysusers.d/sv.conf` (0644): creates group/user `sv` (primary group `sv`, home `/run/sv`, shell `/usr/sbin/nologin`) and group `sv-ctl` (no hardcoded members/accounts). Desktop users are added explicitly by an administrator, e.g. `usermod -aG sv-ctl <user>`, after which they can write intent files and the manual-fan marker; postinst prints this hint and never changes user accounts.
- `/usr/lib/tmpfiles.d/sv.conf` (0644): exact active lines (4 lines):
  `d /run/sv 0755 sv sv -`, `d /etc/sv 0755 root root -`,
  `d /var/lib/sv 2775 sv sv-ctl -`,
  `d /run/sv-sentinel 2775 sv sv-ctl -`.
  `/var/lib/sv` is setgid `sv:sv-ctl` so new intent files inherit `sv-ctl`; `sv` keeps directory write access and `sv-ctl` members may write/rename user intents. `/run/sv-sentinel` is only a directory now (no privileged governor/guard files) and no empty `manual-fan` file is pre-created; the CLI `fan-speed <N>` creates the marker on demand atomically with mode 0664, `fan-speed 0` removes it, an empty marker is still classified `Invalid` and does not own the fan, and 2775 lets `sv-ctl` members create/remove/rename it. If an older deployment left an empty `/run/sv-sentinel/manual-fan`, remove it manually or run `sv fan-speed 0`.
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

- `preinst` (`install|upgrade`), runs before dpkg unpacks the new package while the old `/usr/src/panasonic-ec-0.1.0` is still present:
  - if `dkms status -m panasonic-ec -v 0.1.0` reports `panasonic-ec/0.1.0` and the old source `/usr/src/panasonic-ec-0.1.0` exists, run `dkms remove -m panasonic-ec -v 0.1.0 --all`; failure fails preinst so dpkg stops instead of leaving a half-upgrade; no kernel module unload and no service stop are performed;
  - if the old registration exists but the old source is already gone (broken), only clean the exact old DKMS state directory `/var/lib/dkms/panasonic-ec/0.1.0`: verify it is a real directory and not a symlink, then `rm -rf -- /var/lib/dkms/panasonic-ec/0.1.0` (failure aborts), print a clear note, never touch `0.2.0`, other versions or module files;
  - after either path assert `dkms status -m panasonic-ec -v 0.1.0` no longer reports `panasonic-ec/0.1.0` (otherwise fail); if the `dkms` tool is missing, fail only when the old DKMS tree `/var/lib/dkms/panasonic-ec/0.1.0` exists (a fresh install without old state is a no-op); repeated calls are idempotent.
- `postinst` (`configure`), fixed order:
  1. tool check (`systemd-sysusers systemd-tmpfiles depmod systemctl udevadm dkms modinfo chown chmod cmp mv rm getent`); kernel release, `/lib/modules/$(uname -r)/build/Makefile` and `/usr/src/panasonic-ec-0.2.0/dkms.conf` checks;
  2. **guard assertion only**: if `dkms status -m panasonic-ec -v 0.1.0` still reports old `panasonic-ec/0.1.0`, fail with a clear hint that preinst cleanup is missing/failed and manual handling is required; postinst never attempts an old `dkms remove` (the old source is already gone at this point); no module unload and no service stop are performed;
  3. idempotent `dkms add/build/install -m panasonic-ec -v 0.2.0` for the running kernel; verify `dkms status ... : installed`, no 0.1.0 registration remains, and `modinfo -k <kver> -F filename/name/vermagic panasonic_ec` (existing file, name `panasonic_ec`, vermagic contains `<kver>`); user data/intents/config are untouched;
  4. `systemd-sysusers /usr/lib/sysusers.d/sv.conf`, `systemd-tmpfiles --create /usr/lib/tmpfiles.d/sv.conf`, assert `getent group sv-ctl`, then `chown sv:sv-ctl /var/lib/sv` and `chmod 2775 /var/lib/sv` (dpkg does not fix directory owner/mode; any failure aborts);
  5. **legacy config migration** (non-fatal): only when `/etc/sv.conf` exists and `/etc/sv/config.toml` is missing or byte-identical to `/usr/share/doc/sv/config.toml.default`, run `/usr/bin/sv config migrate --from /etc/sv.conf --to /etc/sv/config.toml.migrate.$$`; on success `chown root:root`, `chmod 0644` and `mv -f` onto `/etc/sv/config.toml` (old file kept, backup `/etc/sv.conf.bak`, message printed). On migration/tool/chown/chmod/mv failure, print a clear stderr warning, remove the temporary file, keep the old `/etc/sv.conf` and current new config, and still let postinst succeed. If `/etc/sv/config.toml` already differs from the default (user-modified), skip migration and print an explicit manual-migration hint; never delete `/etc/sv.conf` and never touch other `/etc/sv` files;
  6. strict `depmod -a <kver>`, `systemctl daemon-reload`, `udevadm control --reload-rules`, then print the `usermod -aG sv-ctl <user>` hint.
- `prerm` (`remove|deconfigure`): idempotent `dkms remove -m panasonic-ec -v 0.2.0 --all` only when DKMS reports `panasonic-ec/0.2.0` registered (failure aborts); `upgrade|failed-upgrade` leaves DKMS untouched so upgrades keep working modules.
- `postrm` (`remove|purge`): idempotent fallback `dkms remove -m panasonic-ec -v 0.2.0 --all` when still registered, strict `systemctl daemon-reload`, `udevadm control --reload-rules`, `depmod -a <kver>`, removes `/run/sv`, removes `/run/sv-sentinel/manual-fan` and attempts `rmdir /run/sv-sentinel` (failure only a note, never silent); `/etc/sv` is only removed when empty via `rmdir` (conffile policy, never `rm -rf`).
  - **remove** preserves `/var/lib/sv` intents and user data (and all config/backups).
  - **purge** removes only package-owned known intent files `/var/lib/sv/{tier,mode,turbo}` (if present, `rm -f` failure aborts), keeps any other user data and keeps a non-empty `/var/lib/sv` with a note; then removes accounts in order `userdel sv` → `groupdel sv` → `groupdel sv-ctl` (only if present; failures abort).
- RPM `%pre` and Arch `sv.install` `cleanup_old_dkms()` called from `pre_install`/`pre_upgrade` perform the same pre-stage old 0.1.0 cleanup as Debian `preinst` (old source present -> `dkms remove` or fail; broken old registration -> exact old-tree cleanup with symlink refusal; assertion; fresh no-op; idempotent); RPM `%post` and Arch `post_install`/`post_upgrade` only keep the guard assertion and never attempt the old `dkms remove`. RPM `%post`/`%preun`/`%postun` and Arch `post_install`/`post_upgrade`/`pre_remove`/`post_remove` mirror the rest of the strict semantics: 0.2.0 add/build/install/verification, sysusers/tmpfiles/chown/chmod, migration, hint, DKMS 0.2.0 cleanup, `/run` cleanup, account removal on final removal, and no `rm -rf` of user data. RPM/Arch pack the same 0.2.0 paths and `config.toml.default`; they preserve `/var/lib/sv` on uninstall (no separate purge hook). `rpmbuild` and `makepkg` are absent in this environment (rechecked read-only in P5-5), so RPM/Arch are syntax/static checked only and no RPM/Arch build is claimed; P5-5 synced RPM `Version: 0.2.0` / `Release: 2` and Arch `pkgver=0.2.0` / `pkgrel=2`.

## Upgrade `sv 0.1.0-2` → `sv 0.2.0-1` and rollback (historical P4 plan; real upgrade/rollback later executed in P5-1/P5-4A)

Full command steps are recorded in `docs/contract.md §9.5` and `docs/gates.md`
P4. Summary only:

- Upgrade: install the new deb with the distribution package tool
  (`/usr/bin/dpkg --install ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb`; final
  P4-fix deb sha256 is recorded in `ec/evidence/p4/p4-deb-sha256.txt`, not
  embedded here to avoid a self-referential hash; old failed-round
  `p4-sv_0.2.0-1_amd64.deb.pre-fix` and stage-A intermediate
  `...deb.fix-a` are preserved in evidence). The new package's preinst runs
  before dpkg removes the old source and cleans the old `panasonic-ec/0.1.0`
  DKMS registration (`dkms remove` when the old source exists, otherwise
  exact broken old-tree cleanup); postinst only asserts old 0.1.0 is gone,
  then registers/builds/installs `panasonic-ec/0.2.0` for the running kernel,
  applies sysusers/tmpfiles/chown/chmod, migrates `/etc/sv.conf` only for a
  default config (backup `/etc/sv.conf.bak`), and reloads systemd/udev
  units/rules. It does not unload the already-loaded module or restart the
  running service. Verify `dkms status` shows only
  `panasonic-ec/0.2.0 ... installed`, the module path/vermagic, no static
  `extra/panasonic-ec.ko`, and that the old `sv 0.1.0-2` deb/`ec/evidence/m6`
  artifacts remain untouched. If an old broken registration (old source
  missing) needs recovery, preinst removes only the exact old DKMS directory;
  manual cleanup uses the same exact path and never touches 0.2.0 files.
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
  real hardware in P4; P5-1 later performed the real upgrade to `sv 0.2.0-1` /
  `panasonic-ec/0.2.0`, and P5-4A performed the rollback/reinstall drill
  (`0.2.0-1` -> `0.1.0-2` -> `0.2.0-1`); current live remains `sv 0.2.0-1` /
  `panasonic-ec/0.2.0` (not the P5-5 `0.2.0-2` offline package).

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
DEBIAN/control+conffiles+preinst+postinst+prerm+postrm, all scripts 0755; the
DEBIAN control scripts are not counted in the 13 payload files). Its output path can be passed
as `$1`; default is the ignored P5-7 evidence name
`ec/evidence/p5/p5-7-sv_0.2.0-3_amd64.deb` (historical P5-5 default was
`ec/evidence/p5/p5-5-sv_0.2.0-2_amd64.deb`, P4 default was
`ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb`). The offline gate always passes a
temporary path and never overwrites historical `ec/evidence/m4/`, `p4/`,
`p5/p5-5-*` or `p5/p5-7-*` artifacts. `packaging/rpm/sv.spec` and `packaging/arch/PKGBUILD` are skeletons
checked syntax/statically only because `rpmbuild`/`makepkg` are absent; no
RPM/Arch build is claimed.

## Permissions and udev risk notes

- `/var/lib/sv` is `2775 sv:sv-ctl` (setgid) and `/run/sv-sentinel` is
  `2775 sv:sv-ctl`; no empty `manual-fan` file is pre-created (the CLI
  `fan-speed` creates it on demand with mode 0664, `fan-speed 0` removes it,
  and an empty marker remains `Invalid`). User intent files and the marker
  written through the CLI are created atomically (same-directory hidden temp
  file created with `create_new`/O_EXCL and a unique suffix
  `.{name}.tmp.{pid}.{nanos}.{counter}`, bounded `AlreadyExists` retry, then
  sync + rename) with mode 0664 so `sv` can read them. Desktop users must be
  added to `sv-ctl` explicitly by an administrator
  (`usermod -aG sv-ctl <user>`); no account is hardcoded or modified
  automatically.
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
  EPP permission/value observation on `0.2.0/56` was later verified in P5-1
  (`0664 root:sv`, `balance_performance` observed); the historical P4 note
  expected real permission timing checks after P4. The historical
  `no_turbo`/hwmon cold-boot timing waiver was closed by M6D on 56 with
  `sv 0.1.0-2`.

## Offline verification record (P4)

P4 evidence is under `ec/evidence/p4/` (ignored, never shipped): systemd/udev
file snapshots and static checks, cargo fmt/test/clippy/release logs
(**183 tests passed**: P3 179 + 4 P4 tests, including the new
`fs_backend_atomic_write_unique_temp_and_retry`), `m3`/`m4` offline gate logs
(both exit 0, tmpfiles now expects 4 active lines and no manual-fan file),
deb build/inspect/hash records (final P4-fix deb plus preserved
`pre-fix`/`fix-a` artifacts, 13 payload files, default config matches
`systemd/config.toml`, four control scripts executable and `sh -n`,
`Version: 0.2.0-1`, `Depends: systemd, dkms`), offline upgrade-order and
preinst chroot/mock-dkms simulation (`p4-upgrade-sim.txt`), script static
scans (no forbidden runtime/system-write tokens, no silent `|| true`/`|| :`),
kernel source/header and old-deb hash checks, read-only live host/old-repo
checks, and git checks. `ec/evidence/m0..m6/p1..p3` and historical deb
artifacts were not modified. Unverified in P4: real-machine
install/upgrade/rollback/purge, service/udev/permission timing on 0.2.0, real
config migration, RPM/Arch actual builds, `systemd-analyze security` on the
new unit, and independent verifier review; P5 or a separate
contract/authorization covers those.

## Offline verification record (P5-5)

P5-5 aligned the repository source/binary version to `sv 0.2.0` (`Cargo.toml`/
`Cargo.lock` `0.2.0`, `cli.rs` version line `sv 0.2.0`, matching test assertion)
and the Debian revision to `0.2.0-2` (`control.in`, `build-deb.sh`
`REVISION=2`, new default output path above) without changing module/DKMS
`0.2.0` sources or historical P4 `0.2.0-1` records. Offline verification
(`ec/evidence/p5/p5-5-build.txt`): `cargo fmt --check`, `cargo test --offline
--locked` (**183 tests passed**), `cargo clippy --offline --locked
--all-targets -- -D warnings`, `cargo build --offline --locked --release`,
`bash scripts/m3-offline-check.sh` (`M3 OFFLINE CHECK: OK`) and `bash
scripts/m4-offline-check.sh` (`M4 OFFLINE CHECK: OK`, temporary deb Version
`0.2.0-2`, Depends `systemd, dkms`, 13 payload files, no static `.ko`, DKMS
`0.2.0` source/default config match repo, control scripts `sh -n` and modes OK).
The new offline deb `ec/evidence/p5/p5-5-sv_0.2.0-2_amd64.deb` (Version
`0.2.0-2`, Architecture `amd64`, Depends `systemd, dkms`; sha256/size recorded
in ignored P5-5 evidence, not embedded here) was extracted under `/tmp` and its
`usr/bin/sv --version` printed exactly `sv 0.2.0` (built release binary also
prints `sv 0.2.0`); control scripts/models/payload match P4 structure, default
config matches `systemd/config.toml`. **Not deployed**: nothing was installed/
replaced/restarted, online `/usr/bin/sv --version` still prints `sv 0.1.0` and
the installed package remains `sv 0.2.0-1`; online modules/config/services/
evidence were not changed. RPM/Arch `rpmbuild`/`makepkg` remain absent and were
only checked read-only; actual RPM/Arch builds remain deferred. Historical
P4 evidence under `ec/evidence/p4/` and old debs were not modified. P5-5 is
offline only; no P5 full pass or old waiver closure is claimed.

## Offline verification record (P5-7)

P5-7 kept Cargo/`VERSION_LINE` at `sv 0.2.0` and moved the Debian revision
from `0.2.0-2` to `0.2.0-3` (`control.in`, `build-deb.sh` `REVISION=3`, default
output `ec/evidence/p5/p5-7-sv_0.2.0-3_amd64.deb`), RPM `Release: 3`, Arch
`pkgrel=3`; `m4-offline-check.sh` expects temporary deb Version `0.2.0-3` and
the new default `systemd/config.toml` (`fan pi`, `pl auto` + `vendor_perf =
true`). DKMS 0.2.0 sources/`dkms.conf` and kernel C/header are unchanged.
Offline gates (`ec/evidence/p5/p5-7-build.txt`): `cargo fmt --check`,
`cargo test --offline --locked` (**186 tests passed**), `cargo clippy
--offline --locked --all-targets -- -D warnings`, `cargo build --offline
--locked --release`, `bash scripts/m3-offline-check.sh` (`M3 OFFLINE CHECK:
OK`), `bash scripts/m4-offline-check.sh` (`M4 OFFLINE CHECK: OK`) and
`bash packaging/deb/build-deb.sh ec/evidence/p5/p5-7-sv_0.2.0-3_amd64.deb`.
The new offline deb `ec/evidence/p5/p5-7-sv_0.2.0-3_amd64.deb` has its
size/sha256 recorded in the ignored evidence (`p5-7-build.txt`/
`p5-7-deb-inspect.txt`, not embedded here to avoid a self-referential hash);
`dpkg-deb -f` -> `sv 0.2.0-3`, Depends `systemd, dkms`, Architecture `amd64`;
13 payload files, no static `.ko`, no `0.1.0`; unpacked `usr/bin/sv --version`
-> `sv 0.2.0`; DKMS 0.2.0 source/`dkms.conf` and default config match repo
(`ec/evidence/p5/p5-7-deb-inspect.txt`). **Not deployed**: nothing installed/
replaced; online package remains `sv 0.2.0-1`, online `/usr/bin/sv --version`
still `sv 0.1.0`, online `/etc/sv/config.toml` remains the old default
(`fan auto`, `vendor_perf false`, sha `c2b9c0b1...`); online service is in
safe FIRMWARE thermal hold (external `llama-server` still active, recovery
gate blocked; no kill). Historical P5-5 `0.2.0-2` deb and all earlier
evidence are unchanged. P5-7 has no independent L2 verifier yet; no P5 full
pass or old waiver closure is claimed.

## Offline verification record (P6-CLI-1 Phase 1)

P6-CLI-1 Phase 1 kept Cargo/`VERSION_LINE` at `sv 0.2.0` and moved the Debian
revision from `0.2.0-3` to `0.2.0-4` (`control.in`, `build-deb.sh`
`REVISION=4`, default output `ec/evidence/p6/cli-sv_0.2.0-4_amd64.deb`), RPM
`Release: 4`, Arch `pkgrel=4`; `m4-offline-check.sh` expects temporary deb
Version `0.2.0-4`. DKMS 0.2.0 sources/`dkms.conf` and kernel C/header are
unchanged. The offline deb `ec/evidence/p6/cli-sv_0.2.0-4_amd64.deb` has its
size/sha256 recorded in the ignored evidence (`p6/cli-build.txt` /
`p6/cli-deb-inspect.txt`, not embedded here to avoid a self-referential hash);
`dpkg-deb -f` -> `sv 0.2.0-4`, Depends `systemd, dkms`, Architecture `amd64`;
13 payload files, no static `.ko`, no `0.1.0`; unpacked `usr/bin/sv --version`
-> `sv 0.2.0`; DKMS 0.2.0 source/`dkms.conf` and default config match repo.
**Not deployed**: nothing was installed/replaced/restarted; online remains
`sv 0.2.0-3` (P5-8) with the new default config sha `8648d4a9...`, binary
`sv 0.2.0`. Historical P5-7 `0.2.0-3`, P5-5 `0.2.0-2`, P4 `0.2.0-1` debs and
all earlier evidence are unchanged. P6-CLI-1 has no independent L2 verifier
yet; no P6 full pass, P5 full pass or old waiver closure is claimed.
