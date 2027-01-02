# CF-SV1 Thermal packaging (current version: `2.2.1`; Debian offline package path may vary by build flow)

> Current version source: `packaging/version.env` (`VERSION=2.2.1`, `REVISION=1`). Current package is `2.2.1`, an unreleased candidate with default `vendor_perf = false`. Older `2.1.4/2.2.0-1/0.2.0-12/0.2.0-11/0.2.0-9/0.2.0-8/0.2.0-7/...` package names/records below are historical/SUPERSEDED unless explicitly revalidated in this round.
This directory builds/installs the offline Debian package for the
unprivileged `/usr/bin/sv` daemon + CLI plus the out-of-tree `panasonic-ec`
DKMS module, systemd unit/preset, udev rules, sysusers/tmpfiles and
modules-load configuration. `packaging/version.env` is the single version
source (`VERSION=2.2.1`, `REVISION=1`); `scripts/check-versions.sh` verifies
Cargo/Cargo.lock/`VERSION_LINE`, `dkms.conf`, Debian templates/build output,
RPM Version/Release, Arch pkgver/pkgrel and `scripts/m4-offline-check.sh`
expectations. RPM/Arch are static skeletons only (no `rpmbuild`/`makepkg`
here) and are **not** acceptance gates for this round; their scriptlets carry
the same blocker fixes and static checks.

## Files

- `version.env` — single version source (`VERSION`, `REVISION`).
- `deb/control.in` — Debian control template (`@VERSION@`):
  `Depends: systemd, dkms`,
  `Recommends: linux-headers-generic | linux-headers-amd64, mokutil`.
- `deb/build-deb.sh` — offline builder; renders `control`/maintainer scripts
  from `@VERSION@`/`@REVISION@`, stages **16** payload files (no static `.ko`,
  no upgrade helper, no scripts/tests/evidence), default output is
  `ec/evidence/p6/menu-sv_2.2.1_amd64.deb`:
  `usr/bin/sv`, DKMS source `Makefile`/`panasonic-ec.c`/`panasonic-ec-core.h`/
  `dkms.conf`/`source.sha256`, `sv.service`, `50-sv.preset`, sysusers,
  tmpfiles, modules-load, udev rules, `/etc/default/sv`, `/etc/sv/config.toml`,
  `README.md`, `config.toml.default`.
- `deb/{preinst,postinst,prerm,postrm}.in` — POSIX sh maintainer scripts.
- `deb/conffiles` — `/etc/sv/config.toml`, `/etc/default/sv`.
- `deb/sv.default` — installed as `/etc/default/sv` conffile with
  `AUTO_ENABLE_CLOSED_LOOP=yes` and explanatory comments.
- `rpm/sv.spec` — RPM skeleton (`Version 2.2.1`, `Release 1`;
  `Recommends: kernel-devel`, `Recommends: mokutil`; no rpmbuild here).
- `arch/PKGBUILD`, `arch/sv.install` — Arch skeleton (`pkgver=2.2.1`, `pkgrel=1`, `optdepends` headers+mokutil; static/`bash -n` only).
- `dkms/dkms.conf` — `PACKAGE_NAME="panasonic-ec"`,
  `PACKAGE_VERSION="2.2.1"`, `AUTOINSTALL="yes"`,
  `MAKE/CLEAN` against `/lib/modules/${kernelver}/build`.
- `dkms/source.sha256` — SHA-256 manifest of `Makefile`, `panasonic-ec.c`,
  `panasonic-ec-core.h`, `dkms.conf` (identical to the repo kernel source);
  installed next to the DKMS source and verified by all three packaging
  formats during upgrade try-restart checks.
- `README.md` — this file.

Historical timepoint note: earlier phases built previous package revisions
(preserved in `ec/evidence/p4`, `p5`, `p6/upgrade-*`); the FAILed `0.2.0-5`
package (sha `71879373...`), the `0.2.0-6` package (sha `e81b95a5...`), the
`0.2.0-7` package (sha `56a448de...`) and the isolated-branch `0.2.0-8`
package (built on pre-FIX2 `a4f8ea0`, contains the old unsafe fresh
auto-modprobe/start packaging) are kept unchanged and are not overwritten.
The `0.2.0-8` package is **SUPERSEDED / not integrated / not deployable**; it
is not copied into the main repository. At that historical timepoint the
integrated package was `0.2.0-9` (`ec/evidence/p6/menu-sv_0.2.0-9_amd64.deb`),
which combined the FIX2 enable+reboot fresh-install semantics with the
P6-MENU rich TTY menu; it is historical/SUPERSEDED by later revisions,
current `2.2.1`.
The earlier `ec/evidence/p6/upgrade-fix-module-probe.txt` (0.2.0-6) raw file
is preserved unchanged but its module-probe safety conclusion is WRONG and
SUPERSEDED by `ec/evidence/p6/upgrade-fix2-module-probe.txt`.

## Kernel auto-adaptation (headers / DKMS / MOK)

- Distributions already own the kernel postinst hook: current machine has
  `/etc/kernel/postinst.d/dkms` (Debian/Ubuntu, dkms 3.2.2) which invokes
  `dkms_autoinstaller start <kver>` → `dkms autoinstall --kernelver <kver>`
  and reads the candidate's staged `/usr/src/panasonic-ec-2.2.1/dkms.conf`
  (`AUTOINSTALL="yes"`, `MAKE/CLEAN` using `/lib/modules/${kernelver}/build`).
  Packaging does **not** ship or overwrite a distro postinst hook.
- On a new kernel: install headers (`linux-headers-generic` /
  `linux-headers-$(uname -r)`), distro kernel postinst hook runs
  `dkms autoinstall`, module is built/installed into
  `/lib/modules/<kver>/updates/dkms/`, then reboot; `modules-load.d` loads
  `panasonic_ec` and `sv.service` starts. Offline checks verify this call path
  with a fake hook in a private mount namespace; real new-kernel install/boot
  is not verified.
- Debian `Recommends` headers + `mokutil`; RPM weak `Recommends`
  `kernel-devel`/`mokutil`; Arch `optdepends` `linux-headers`/`mokutil`.
- Secure Boot/MOK: if Secure Boot is enabled and the module is not loaded,
  `sv doctor` and package failure hints point to `mokutil --sb-state`,
  `/var/lib/dkms/mok.pub`, `mokutil --import <pub>`, reboot to enroll.
  Packaging/daemon never auto-sign, never auto-run key operations and never
  install packages. Current machine is read-only recorded as Secure Boot
  disabled + Setup Mode; Secure Boot/MOK is **not** verified.

## Debian fresh-install out-of-the-box (`postinst configure` with empty `$2`)

Upgrades (`$2` non-empty) never run this bootstrap.

- **Ordinary users**: `sv-ctl` is opt-in (systemd/sysusers creates the group,
  no members). Packaging only prints the hint to add desktop users explicitly,
  e.g. `usermod -aG sv-ctl <user>` (no automatic user-group modification on
  install or upgrade).
- **`/etc/default/sv`** is parsed safely (no `source`/`exec`): leading
  whitespace, optional `export ` prefix, optional matching single/double
  quotes, full-line `#` comments, blank lines and CRLF are tolerated; missing
  file or missing `AUTO_ENABLE_CLOSED_LOOP` variable defaults to `yes`; only
  the exact trimmed/unquoted value `yes` enables; `no` leaves dormancy with a
  note; any empty (`""`/`''`/bare), unknown/invalid value or trailing garbage
  leaves the closed loop dormant with an explicit warning (never a silent
  fallback to `yes`), with no mode/preset/enable/start.
- **DMI**: read `/sys/class/dmi/id/product_name` (newline stripped); only
  `CFSV1*` is supported. Unsupported/absent hardware prints
  `unsupported hardware (<product>); closed loop left dormant` and writes
  nothing, does not enable/start.
- **Supported hardware + `AUTO_ENABLE_CLOSED_LOOP=yes`**:
  1. first install only: canonical root-only `/etc/sv/mode` (`0644 root:root`;
     `/etc/sv` must be a real root-owned `0755`-style directory not group/other
     writable). If `/etc/sv/mode` is absent, write `sv\n` via a `mktemp`
     (`.sv-mode.XXXXXX`, `0600`) staging file in `/etc/sv`, `chown root:root`,
     `chmod 0644`, then no-replace `ln` publish; failures clean the temp and
     never overwrite/symlink-follow. Existing regular `/etc/sv/mode` is kept;
     symlink/non-regular target is refused with warning and `mode_ok=0`. Never
     `chown sv:sv-ctl`/`chmod 0664`, never writes `/var/lib/sv/mode`.
  2. `systemctl preset sv.service` (50-sv.preset enables it) and, if
     `is-enabled` is still false, `systemctl enable sv.service`; failures are
     visible and reported.
  3. Fresh install **does not load the module and does not start
     sv.service**, does not poll active/managed state and does not stop
     anything. It prints an explicit reboot sentence, e.g.
     `fresh install complete: sv.service enabled; reboot required —
     panasonic_ec will load via modules-load.d and sv.service will start after
     reboot (not started now)`. This is not a silent inactive state: the
     service is enabled for the next boot; no started/managed claim is made.
     If the module is already preloaded, fresh install still does not start or
     hot-operate it and requires reboot. No root shell helper/sentinel/
     auto-repair daemon is installed.
- **Module/DKMS failures on fresh install** (headers/build tree missing, DKMS
  source missing, `dkms add/build/install` failure, module file/name/vermagic
  unconfirmed): explicit warning + repair hints (headers/DKMS/reboot), package
  configure still completes (rc0), sysusers/tmpfiles/migration/daemon-reload/
  udev continue, preset/enable is still done (at least enable), module
  load/service start are not attempted and the output says `reboot required`.
  Other non-module hard errors (sysusers/tmpfiles/chown/chmod/depmod/
  daemon-reload/udevadm) still fail the configure as before.
- **Canonical mode intent & legacy migration (fresh + upgrade, idempotent)**:
  root-only `/etc/sv/mode` (`0644 root:root`) is the only mode intent read by
  `sv`/CLI/daemon; legacy `/var/lib/sv/mode` is ignored and never followed
  (symlink never read; directories never removed recursively and warned).
  Legacy regular file is trusted/migrated to `/etc/sv/mode` only when owner
  uid=0, group/other write bits clear (`mode & 0022 == 0`), size <=64 bytes and
  content (after trailing newline trim) is exactly `sv` or `system`; it is
  atomically migrated with normalized newline and `0644 root:root`. Untrusted
  legacy content (including old `0664 root:sv-ctl`, non-root owner, bogus/empty
  or symlink) is never promoted and legacy regular/symlink is removed with a
  warning; effective setting still comes from root-owned `/etc/sv/config.toml`
  `firmware_handback`. If canonical exists it is kept and legacy removed. On
  migration write failure no partial file/temp is left, warning + rc0; trusted
  legacy is retained for retry (never read by daemon).
- **Upgrade path** (`$2` non-empty): never creates a default mode, never
  writes `/var/lib/sv/mode`, never calls preset/enable/start/stop, even if
  `--force-confnew` replaced `/etc/default/sv` with
  `AUTO_ENABLE_CLOSED_LOOP=yes`; preserves an existing disabled service,
  existing `/etc/sv/mode` (any content) and existing conffile choice. Only
  the active-only consistent try-restart below runs.
- **Module probe / thermal timer safety (corrected)**: init itself does not
  write EC, but `panasonic-ec.c:261-304` schedules a delayed thermal work
  unconditionally every second after init; `panasonic-ec-core.h:504-549`
  `thermal_step` has no ownership check and `thermal_trip` unconditionally
  runs `fail_safe`/`plan_handback` (`panasonic-ec-core.h:370/468-497`, 4
  EC/AML writes: `FSL(0)`/`SEFM(0)`/`SEPL(1)`/`EC88(curve cool)`) even from
  FIRMWARE; `tests/m3/test_panasonic_ec_m3.c:222-232` asserts this
  (also recorded at `kernel/panasonic-ec/README.md:27` and `docs/abi.md:21`).
  Therefore automatically loading the module during fresh install is NOT
  read-only/safe. Fresh install only configures files/enables and requires
  reboot; after reboot `modules-load.d` loads `panasonic_ec` and systemd
  starts `sv.service`. Packaging scripts never automatically load modules,
  never unload or hot-swap modules, and never write EC/sysfs; the daemon
  remains the single EC writer. New evidence:
  `ec/evidence/p6/upgrade-fix2-module-probe.txt`; old
  `ec/evidence/p6/upgrade-fix-module-probe.txt` raw is preserved but marked
  SUPERSEDED/WRONG. Host-global DKMS `modprobe_on_install` is the one
  external override that could still auto-load the module via `dkms install`;
  see `## DKMS modprobe_on_install boundary (unverified)`.

## Package upgrade restart (minimal, no module hot-swap)

- Debian `postinst` `configure` with non-empty `$2` (upgrade only) runs after
  migration/`depmod`/`systemctl daemon-reload`/udev rules reload:
  1. only when `systemctl is-active --quiet sv.service` (active): otherwise
     prints a note and does nothing (inactive/fresh install never starts);
  2. compares loaded module identity
     (`/sys/module/panasonic_ec/srcversion`) with on-disk
     `modinfo -k <kver> -F srcversion panasonic_ec`, `filename` exists, `name`
     is `panasonic_ec`, `vermagic` contains `<kver>`, and validates the DKMS
     source (`/usr/src/panasonic-ec-2.2.1/dkms.conf`
     `PACKAGE_NAME`/`PACKAGE_VERSION`, plus `sha256sum -c source.sha256`);
  3. any mismatch/unknown/missing value or failed `modinfo`/`sha256sum`
     command → skips try-restart, prints an explicit notice ending in
     `reboot required`, and package configure still succeeds (rc0); commands
     whose substitution fails are captured explicitly (no `set -e` abort, no
     silent ignore);
  4. if everything matches: one controlled `systemctl try-restart sv.service`
     (old daemon shuts down with firmware handback, systemd starts the new
     daemon). There is no loop, no `systemctl restart`, no module
     unload/load call and no EC/sysfs write. Failure prints a clear warning and
     leaves the firmware safe; configure still succeeds.
- Debian configure's on-disk module checks (`modinfo` filename/name/vermagic)
  are non-fatal notices (they never abort package configuration); the
  recorded state is judged in the try-restart step above. Missing kernel
  headers/build tree warns and skips DKMS (does not fail package install) on
  both upgrade and fresh install; `dkms add/build/install` command failures
  remain strict on upgrade (fresh install non-fatal warning).
- RPM `%post` (`$1 >= 2`) and Arch `post_upgrade` implement the same fixed
  minimal shell logic (active-only, identity+source checked, one try-restart,
  skip + `reboot required` + rc0; missing headers/build tree warns+skips
  DKMS without failing install, same as fresh install; `dkms add/build/install`
  failures remain strict). `post_install`/`%post` on first install never
  try-restarts.
- Kernel/module version changes are **not** hot-swapped by package scripts:
  they require DKMS rebuild via the distro kernel hook and a reboot so
  `modules-load.d` loads the new module before the new userspace starts.
  Host-global DKMS `modprobe_on_install` is a separate boundary that also
  applies to `dkms install` during upgrade; see
  `## DKMS modprobe_on_install boundary (unverified)`.
- The previously drafted complex restart helper and module hot-swap scheme
  remain removed; no such file/action exists in packaging.

## DKMS modprobe_on_install boundary (unverified)

- Packaging `postinst`/`%post`/`post_install` call `dkms add/build/install`
  for the running kernel; they never invoke module load/unload commands
  themselves. However `dkms` itself is host-configured: read-only inspection
  of the installed dkms 3.2.2 (`/usr/sbin/dkms`) shows that when
  `modprobe_on_install` is non-empty and `$kernelver` equals `$(uname -r)`,
  a successful `dkms install` runs a `modprobe -a -b -q` sweep over device
  modalias entries and may restart `systemd-modules-load.service` (read-only
  evidence: `ec/evidence/packaging-fix-2027-01-02/item4-dkms-config-readonly.txt`).
- If the host-global `/etc/dkms/framework.conf` (or a
  `/etc/dkms/framework.conf.d/*.conf` drop-in) enables
  `modprobe_on_install="true"`, installing this package on the running kernel
  could therefore auto-load `panasonic_ec` (and other modules matched by the
  modalias sweep). That would conflict with the fresh-install promise above
  (enable only, no module load, reboot required) and could trigger the
  recorded module thermal-timer/EC-write behavior noted in the module probe
  safety paragraph. Real-host fresh install with that option enabled is
  **unverified / design boundary**; no automatic workaround is claimed.
- This configuration is host-global and shared by other DKMS packages. This
  package does **not** modify `/etc/dkms` and does not add a hard automatic
  interceptor/override in packaging scripts (avoiding false positives and
  changing the host/DKMS contract beyond packaging ownership).
- Read-only detection (no writes): inspect effective non-comment assignments
  in `/etc/dkms/framework.conf` and `/etc/dkms/framework.conf.d/*.conf`
  (for example `grep -R '^[[:space:]]*modprobe_on_install' /etc/dkms`), check
  whether the module is already loaded via `/sys/module/panasonic_ec` and
  `lsmod`, and inspect `dkms status`. On this machine (read-only check,
  2027-01-02) dkms is 3.2.2, `/etc/dkms/framework.conf` contains only the
  commented default `# modprobe_on_install="true"` (no active assignment;
  `framework.conf.d/autoinstall_all_kernels.conf` sets only
  `autoinstall_all_kernels="yes"`), and the module/registration observed in
  `lsmod`/`dkms status` come from the already-deployed stack; this boundary
  case was not exercised by a fresh install.

## Generic old DKMS cleanup (upgrade/uninstall) and RPM %postun fix

- Strictly limited to package `panasonic-ec` and numeric dotted version names
  under `/usr/src/panasonic-ec-<version>` and
  `/var/lib/dkms/panasonic-ec/<version>`; other packages and non-version
  entries are never touched. Symlinked roots/trees or unexpected path types are
  refused (fail before recursive removal, targets untouched). `dkms` missing is
  safe: filesystem-only cleanup of validated numeric paths. Idempotent.
- Upgrade/install pre-stage (`deb preinst`, RPM `%pre`, Arch
  `pre_install`/`pre_upgrade`): removes all old numeric versions/trees and
  registrations, preserves current `0.2.0` source/tree and DKMS `kernel-*`
  links; asserts no stale old registration/source/tree remains.
- Uninstall (`deb prerm`/`postrm`, RPM `%preun`/`%postun` with `$1=0`, Arch
  `pre_remove`/`post_remove`): stops `sv.service` first (daemon shutdown hands
  back firmware) before DKMS/runtime/account cleanup; **stop/disable failure is
  fail-closed**: if `systemctl stop sv.service` or
  `systemctl disable sv.service` fails, the script prints an explicit error
  ("uninstall aborted before DKMS/runtime cleanup; repair and retry") and exits
  non-zero; disable and DKMS/runtime cleanup are not attempted after a failed
  stop, so no uninstall/success claim is made and the operation can be retried
  after repair. `upgrade`/`deconfigure`/`%preun $1>=1`/`pre_upgrade` still never
  stop or disable the service. Cleanup-only stages (`deb postrm remove|purge`,
  RPM `%postun $1=0`, Arch `post_remove`) also check
  `systemctl is-active --quiet sv.service` before removing DKMS/runtime
  directories or accounts; if the service is still active they print an error
  and exit non-zero without removing DKMS entries, `/run/sv*`, or accounts.
  Offline coverage is in `scripts/p6-version-cleanup-tests.sh` (stop/disable
  failure and active-cleanup cases for all three formats plus rendered
  template consistency). It removes all panasonic-ec
  numeric versions/trees including current version and DKMS `kernel-*` links;
  preserves other packages and non-version user assets. Debian `postrm remove` cleans DKMS,
  `/run/sv`/`/run/sv-sentinel`, and refreshes systemd/udev/depmod but keeps
  `/var/lib/sv` user intent, accounts and `/etc/sv`; Debian `postrm purge`
  additionally removes `/etc/sv/mode` (`rm -f`, failure fails) and
  `/var/lib/sv/{tier,mode,turbo}` legacy/purge intent files (non-empty dir
  kept), `userdel sv`, `groupdel sv`/`sv-ctl` (still keeps a non-empty
  `/etc/sv`). `remove` (non-purge) keeps `/etc/sv/mode` like config; RPM true
  uninstall (`%postun $1=0`) and Arch `post_remove` likewise remove
  `/etc/sv/mode` while upgrades preserve it.
- **RPM `%postun` upgrade protection**: `%postun` treats `$1=0` as true
  uninstall (full DKMS/runtime/account/config cleanup) while `$1>=1` (upgrade,
  including `$1=1`) only runs `systemctl daemon-reload`,
  `udevadm control --reload-rules` and `depmod -a`; it never removes the
  current package's DKMS source/tree/kernel links, `/run/sv`,
  `/run/sv-sentinel/`, accounts or `/etc/sv`. Debian `prerm`/`postrm`
  (`remove`/`purge`) and Arch `pre_remove`/`post_remove` are uninstall-only,
  matching this behavior.
- `postinst` performs DKMS add/build/install for the running kernel and
  asserts no stale old version remains.

## Packaging script output safety (render/build)

- `scripts/render-packaging.sh` validates every output path with no-follow
  checks: existing symlink path components, symlink target directories/files
  and non-regular targets (directory/FIFO/device/etc.) are refused with a
  non-zero exit before anything is written; victims are not modified and no
  partial outputs are left. `--render-deb DIR` safely creates a missing target
  directory and validates it, renders `control` (0644) and maintainer scripts
  (0755), checks for unsubstituted placeholders, writes into a private
  `mktemp` staging directory in the target directory, and publishes each file
  with an atomic `mv -fT` rename. `--render-all` validates all three committed
  targets first, stages with `mktemp`, and only then publishes atomically;
  existing RPM/Arch file modes are preserved (0644 when newly created).
  Predictable temp names such as `<out>.tmp`/`<out>.v` are not used, and
  failure/signal traps clean private temp files. `--check` renders in a
  temporary directory and fails if a committed output is missing, a symlink,
  or non-regular (even if its content matches).
- `packaging/deb/build-deb.sh` (and `--render-dir DIR`) applies the same
  no-follow validation: existing symlink/non-regular `OUT`, symlink path
  components, symlink/non-directory output parents are refused; `--render-dir`
  delegates to `render-packaging.sh --render-deb`. The package is built into a
  `mktemp` directory inside the output directory and published by atomic
  `mv -fT` to `OUT`; an existing regular `OUT` may be replaced atomically, but
  a symlink/non-regular `OUT` is refused. Temp dirs are removed on exit/error
  and tests never overwrite historical evidence packages.
- Offline coverage: `bash scripts/p6-packaging-safety-tests.sh` prints
  `P6 PACKAGING SAFETY TESTS: OK` and exercises symlink/non-regular target
  rejection (render-deb, render-all, `--check`, build-deb), predictable
  `.tmp`/`.v` symlink non-following, normal rendered content/modes, atomic
  overwrite, and temp cleanup using only private temporary directories.

## Module-missing visibility / recovery

- `sv.service` has **no** `ExecStartPre` and no silent
  `ConditionPathExists`. systemd `RestartPreventExitStatus` only applies to
  the main process (`ExecStart`), so the fixed read-only module/hwmon
  precheck runs inside `/usr/bin/sv daemon` (main process) before any EC or
  state write: missing module/hwmon prints headers/DKMS/module/MOK repair
  hints to stderr and exits 2, paired with `RestartPreventExitStatus=2` and
  `Restart=on-failure` so systemd fails visibly in the journal without a
  restart loop; no root shell/sentinel is introduced.
- `sv doctor --unit-precheck` remains as a read-only CLI check with the same
  exit 2 + hints semantics (for manual/test use).
- `sv doctor` (text/`--json`/`--kv`) reports 25 read-only checks including
  module loaded, current-kernel module file (`.ko.zst`/`.ko.xz`/`.ko.gz`/`.ko`), headers/build
  tree, current DKMS registration for the running kernel, distro postinst
  hook, stale DKMS versions/old source trees, and Secure Boot state; failed
  checks include repair hints. Current live healthy state passes the new
  checks (historical note from that revision: the then-installed live binary
  was the old 18-check `0.2.0-4` build; this is not current status — current
  source candidate is `2.2.1`, which has not been released).

## Ordinary user permissions vs root-only commands

- `sv-ctl` group, `/var/lib/sv` and `/run/sv-sentinel` are 2775 `sv:sv-ctl`
  (sysusers/tmpfiles); `/etc/sv/config.toml` is 0644 root (`/etc/sv` root
  0755). After re-login/newgrp an ordinary user in `sv-ctl` can:
  - `sv tier ...`, `sv turbo ...` → write intent files
    `/var/lib/sv/{tier,turbo}` (`0664`); config stays unchanged and the JSON
    shows `intent_written=true`, `config_updated=false` with rc0 (no privilege
    escalation; the daemon reads the intent and remains the single EC writer);
  - `sv fan-speed N` / `sv fan-speed 0` → write/remove the group-writable
    `/run/sv-sentinel/manual-fan` marker.
  - `sv-ctl` members cannot write/replace/delete/rename `/etc/sv/mode`
    (`0644 root:root`, `/etc/sv 0755 root:root`) or create files in `/etc/sv`;
    legacy `/var/lib/sv/mode` is ignored by CLI/daemon.
- Root-only management commands (`pl`, `fan-profile`, `fan`, `preset`,
  `restore`, `firmware`/`mode` writes, and `config migrate` writes to
  `/etc/sv/config.toml`) require write access to the root-owned config: as an
  ordinary user they fail clearly (`config write failed`, exit 3) and leave
  config/intents unchanged. `firmware`/`mode` is strict config-first: a
  non-root caller gets exit 3 and no `/etc/sv/mode` (nor legacy
  `/var/lib/sv/mode`) intent is written; root writes canonical `/etc/sv/mode`
  as `0644 root:root` (see `docs/decisions/2027-01-02-security-batch2.md`).
  `fan-profile quiet|cool` and `pl --reset/--clear` write config first and
  remove the manual-fan marker only after the config write succeeds; non-root
  fails before touching the marker. No privilege-elevation wrapper (no
  setuid-root binary) is introduced.
- Offline simulation (`scripts/p6-permission-tests.sh`, private mount
  namespace + `setpriv` UID 1000 with supplementary `sv-ctl` group) verifies
  these; evidence `ec/evidence/p6/upgrade-fix-permissions.txt`.

## P6-MENU integration packaging note (historical `0.2.0-9`; isolated `0.2.0-8` superseded)

- Historical at that integration: `packaging/version.env` was `VERSION=0.2.0`, `REVISION=9`; the later `0.2.0-11` snapshot is also historical/SUPERSEDED by current `2.2.1`. RPM
  `Release: 9%{?dist}`; Arch `pkgrel=9`; `scripts/check-versions.sh` and
  `scripts/m4-offline-check.sh` expect `0.2.0-9`. Cargo and CLI
  `VERSION_LINE` remain `0.2.0` / `sv 0.2.0`.
- `deb/build-deb.sh` default output is
  `ec/evidence/p6/menu-sv_0.2.0-9_amd64.deb` (16 payload files; the package
  README now includes the integrated P6-MENU rich TTY menu and FIX2 fresh
  install status). Earlier revisions (`0.2.0-7`, `0.2.0-6`, `0.2.0-5`,
  `0.2.0-4`, p5/p4) and the isolated-branch `0.2.0-8` package remain
  historical references and are not overwritten. The isolated `0.2.0-8`
  package was built on pre-FIX2 `a4f8ea0` with the old unsafe fresh
  auto-modprobe/start logic and is **SUPERSEDED / not integrated / not
  deployable**; it is not copied into the main repository.
- Integration state: FIX2 verifier PASS (`e422e05`), isolated menu branch
  verifier PASS (`5bbc0f4`, valid only for that isolated branch), integrated
  main repo `0.2.0-9`; **final integrated HEAD has no independent L2
  verifier yet**. FIX2 safety semantics are preserved: fresh install only
  enables and prints `reboot required` (no auto-modprobe/start/stop/active
  polling), defaults parsing boundaries, upgrade active-only consistent
  try-restart and preservation choices, `source.sha256`, generic cleanup,
  main-process precheck, unit without `ExecStartPre`.
- The rich TTY menu is std-only and keeps the single crate dependency-free:
  `userspace/src/tty.rs` contains only a read-only
  `ioctl(TIOCGWINSZ)` declaration/call for terminal width (no raw mode, no
  termios, no new crate, no `Command::new`); `scripts/m4-offline-check.sh`
  restricts the `unsafe` allowlist to the existing `main.rs` signal lines
  and that `tty.rs` ioctl line only.
- `scripts/p6-menu-pty-tests.sh` is the offline PTY smoke script (stdlib
  pty/select/fcntl + private mount namespace + fake `systemctl` + temporary paths;
  read-only/`--dry-run` only, never real EC/systemctl/off/on/autostart). It
  requires root for the private mount namespace and is documented as a
  root-environment test script (not a Cargo test).
- Menu behavior: rich TTY menu (`1–4`/`f`/`r`/`d` details/`t` no tray/`q`/`?`),
  linear compatibility (`sv> `, `d`=doctor, `t`=tier) on pipes/`TERM=dumb`,
  root-only write commands print an explicit needs-root hint without writing;
  test-only env `SV_MENU_TEST_TICK_MS`/`SV_MENU_TEST_IDLE_TICKS` accelerate
  menu refresh/idle only (production defaults 5 s / 60 ticks unchanged;
  no security impact).
- Offline gates for this integrated revision: `cargo fmt --check`; `cargo
  test --offline --locked` (220 passed = 205 FIX2 + 14 menu + 1 low-fix linear
  non-root root-gate test); clippy `-D warnings`; release build;
  `check-versions.sh` (`0.2.0-9`); `m3-offline-check.sh` (`M3 OFFLINE CHECK:
  OK`); `m4-offline-check.sh` (`M4 OFFLINE CHECK: OK`); existing p6 scripts
  and `p6-menu-pty-tests.sh` (`P6 MENU PTY TESTS: OK`).
- New deb `ec/evidence/p6/menu-sv_0.2.0-9_amd64.deb` (520364 B, sha256
  `5f95c865c1eea09c2c0c89a646a4bb4aa53f3ca683f4f908421e09a1e1e53872`).
- Evidence: `ec/evidence/p6/menu-int-*` (`precheck`, `merge-notes`,
  `unit-tests`, `pty-smoke`, `build`, `test-summary`, `deb-inspect`,
  `final-state`, `git-check`, `sha256sum`); `menu-int-sha256sum.txt` covers
  the new `menu-sv_0.2.0-9` deb, old debs/config backup/current config/module
  zst/old sha manifests and all `menu-int-*` evidence (not itself). The
  isolated branch's `menu-sha256sum.txt` wording for module coverage was
  corrected here: it referred to the clone's `.ko`; authoritative coverage is
  the integrated `menu-int-sha256sum.txt`.
- Not verified in this round: final integrated HEAD independent L2 verifier
  (pending), real-machine TTY/terminal interaction, deployment/rollback/real
  systemctl/EC/sysfs writes, real fresh-install reboot/modules-load, RPM/Arch
  actual builds (rpmbuild/makepkg absent), real `/etc/sv.conf` migration; no
  verifier PASS/P6/P5 full/old waivers closed claim; Phase 2 is not executed.

## Maintainer / release checklist

1. Bump `packaging/version.env` (`VERSION` for upstream/Cargo/CLI/DKMS,
   `REVISION` for Debian revision/RPM Release/Arch pkgrel); update RPM
   `Release`, `pkgrel` in `packaging/arch/PKGBUILD` **and** `CURRENT` in
   `packaging/arch/sv.install` (it is not templated: keep `CURRENT=$VERSION`
   in sync), and `scripts/m4-offline-check.sh` expected version; run
   `bash scripts/check-versions.sh`.
2. Run `cargo fmt --check`, `cargo test --offline --locked`,
   `cargo clippy --offline --locked --all-targets -- -D warnings`,
   `cargo build --offline --locked --release`, `bash scripts/m3-offline-check.sh`,
   `bash scripts/m4-offline-check.sh`, and the p6 offline scripts
   (`p6-try-restart-tests.sh`, `p6-version-cleanup-tests.sh`,
   `p6-fresh-install-tests.sh`, `p6-permission-tests.sh`,
   `p6-header-dkms-sim.sh`, `p6-menu-pty-tests.sh`).
3. Build `packaging/deb/build-deb.sh` and inspect with `dpkg-deb -f/-c/-x/-e`
   (Version, Depends, Recommends, 16 payload files, conffiles `/etc/sv/config.toml`
   and `/etc/default/sv`, no static `.ko`, no helper, unpacked
   `sv --version` = `sv 0.2.0`, config matches repo, DKMS source+manifest
   verify, unit has no `ExecStartPre` and has `ExecStart`/`RestartPreventExitStatus=2`).
4. For a real upgrade, follow the Phase 2 contract: backup current config,
   keep rollback package/config, single EC writer, deploy, verify new
   PID/health/doctor, test rollback, never hot-swap modules; Secure Boot/MOK,
   real fresh-install reboot/modules-load/service start and new-kernel boot
   remain separate unverified items.
5. Keep all historical evidence and waivers; do not claim full P6/P5 or
   hardware/Secure Boot verification from offline checks.
