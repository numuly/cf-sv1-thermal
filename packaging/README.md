# sv-next packaging (current: `sv 0.2.0-5`)

This directory builds/installs the offline package for the unprivileged
`/usr/bin/sv` daemon + CLI plus the out-of-tree `panasonic-ec` DKMS module,
systemd unit, udev rules, sysusers/tmpfiles and modules-load configuration.
`packaging/version.env` is the single version source (`VERSION=0.2.0`,
`REVISION=5`); `scripts/check-versions.sh` verifies Cargo/Cargo.lock/
`VERSION_LINE`, `dkms.conf`, Debian templates/build output, RPM Version/
Release, Arch pkgver/pkgrel and `scripts/m4-offline-check.sh` expectations.

## Files

- `version.env` — single version source (`VERSION`, `REVISION`).
- `deb/control.in` — Debian control template (`@VERSION@-@REVISION@`):
  `Depends: systemd, dkms`,
  `Recommends: linux-headers-generic | linux-headers-amd64, mokutil`.
- `deb/build-deb.sh` — offline builder; renders `control`/maintainer scripts
  from `@VERSION@`/`@REVISION@`, stages 13 payload files (no static `.ko`, no
  upgrade helper, no scripts/tests/evidence), default output is
  `ec/evidence/p6/upgrade-sv_0.2.0-5_amd64.deb`.
- `deb/{preinst,postinst,prerm,postrm}.in` — POSIX sh maintainer scripts.
- `rpm/sv.spec` — RPM skeleton (`Version 0.2.0`, `Release 5`;
  `Recommends: kernel-devel`, `Recommends: mokutil`; no rpmbuild here).
- `arch/PKGBUILD`, `arch/sv.install` — Arch skeleton (`pkgver=0.2.0`,
  `pkgrel=5`, `optdepends` headers+mokutil; static/`bash -n` only).
- `dkms/dkms.conf` — `PACKAGE_NAME="panasonic-ec"`,
  `PACKAGE_VERSION="0.2.0"`, `AUTOINSTALL="yes"`,
  `MAKE/CLEAN` against `/lib/modules/${kernelver}/build`.
- `README.md` — this file.

Historical timepoint note: earlier P4/P5 phases built previous package
revisions (preserved in `ec/evidence/p4` and `ec/evidence/p5`); this tree now
targets only the 0.2.0-5 layout above.

## Kernel auto-adaptation (headers / DKMS / MOK)

- Distributions already own the kernel postinst hook: current machine has
  `/etc/kernel/postinst.d/dkms` (Debian/Ubuntu, dkms 3.2.2) which invokes
  `dkms_autoinstaller start <kver>` → `dkms autoinstall --kernelver <kver>`
  and reads the staged `/usr/src/panasonic-ec-0.2.0/dkms.conf`
  (`AUTOINSTALL="yes"`, `MAKE/CLEAN` using `/lib/modules/${kernelver}/build`).
  Packaging does **not** ship or overwrite a distro postinst hook.
- On a new kernel: install headers (`linux-headers-generic` /
  `linux-headers-$(uname -r)`), distro kernel postinst hook runs
  `dkms autoinstall`, module is built/installed into
  `/lib/modules/<kver>/updates/dkms/`, then reboot; `modules-load.d` loads
  `panasonic_ec` and `sv.service` starts. Phase 1 verifies this call path
  offline only; real new-kernel install/boot is not verified.
- Debian `Recommends` headers + `mokutil`; RPM weak `Recommends`
  `kernel-devel`/`mokutil`; Arch `optdepends` `linux-headers`/`mokutil`.
- Secure Boot/MOK: if Secure Boot is enabled and the module is not loaded,
  `sv doctor` and package failure hints point to `mokutil --sb-state`,
  `/var/lib/dkms/mok.pub`, `mokutil --import <pub>`, reboot to enroll.
  Packaging/daemon never auto-sign, never auto-run key operations and never
  install packages. Current machine is read-only recorded as Secure Boot
  disabled + Setup Mode; Secure Boot/MOK is **not** verified in Phase 1.
- DKMS source tree path is `/usr/src/panasonic-ec-0.2.0`; module file is
  installed by DKMS under `/lib/modules/<kver>/updates/dkms/` (`.ko.zst` on
  this machine). Phase 1 tests use a private temp dir with local headers and
  never write `/lib/modules`, `/var/lib/dkms` or `/usr/src`.

## Package upgrade restart (minimal, no module hot-swap)

- Debian `postinst` `configure` with non-empty `$2` (upgrade only) runs after
  migration/`depmod`/`systemctl daemon-reload`/udev rules reload:
  1. only when `systemctl is-active --quiet sv.service` (active): otherwise
     prints a note and does nothing (inactive/fresh install never starts);
  2. compares loaded module identity (`/sys/module/panasonic_ec/srcversion`)
     with on-disk `modinfo -k <kver> -F srcversion panasonic_ec`, plus
     `filename` exists and `vermagic` contains `<kver>`, and current DKMS
     source `dkms.conf` exists; any mismatch/unknown value → skips restart and
     prints an explicit reboot-required notice;
  3. if consistent: one controlled `systemctl try-restart sv.service`
     (old daemon shuts down with firmware handback, systemd starts the new
     daemon). There is no loop, no `systemctl restart`, no module unload/load
     call and no EC/sysfs write. Failure prints a clear warning and leaves the
     firmware safe; the package step still completes.
- RPM `%post` (`$1 >= 2`) and Arch `post_upgrade` implement the same fixed
  minimal shell logic (active-only, identity-checked, one try-restart).
  `post_install` never try-restarts.
- Kernel/module version changes are **not** hot-swapped by package scripts:
  they require DKMS rebuild via the distro kernel hook and a reboot so
  `modules-load.d` loads the new module before the new userspace starts.
- The previously drafted complex restart helper and module hot-swap scheme
  are removed; no such file/action exists in the final packaging.

## Generic old DKMS cleanup (upgrade/uninstall)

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
- Uninstall (`deb prerm`/`postrm`, RPM `%preun`/`%postun`, Arch
  `pre_remove`/`post_remove`): removes all panasonic-ec numeric versions/trees
  including current `0.2.0` and DKMS `kernel-*` links; preserves other packages
  and non-version user assets.
- `postinst` performs DKMS add/build/install for the running kernel (existing
  semantics) and asserts no stale old version remains; historical old-version
  cleanup is superseded by the generic numeric-version logic above and old
  evidence is preserved unchanged.

## Module-missing visibility / recovery

- `sv.service` no longer uses silent `ConditionPathExists`; it runs fixed
  `/usr/bin/sv doctor --unit-precheck` as `ExecStartPre` (read-only). Missing
  module/hwmon exits 2, paired with `RestartPreventExitStatus=2`, so systemd
  fails visibly in journal with repair hints and does not restart-loop; no
  root shell/sentinel is introduced.
- `sv doctor` (text/`--json`/`--kv`) reports 25 read-only checks including
  module loaded, current-kernel module file (`.ko.zst`/`.ko`), headers/build
  tree, current DKMS registration for the running kernel, distro postinst
  hook, stale DKMS versions/old source trees, and Secure Boot state; failed
  checks include repair hints. Current live healthy state passes the new
  checks (verified offline/new binary read-only; old installed binary remains
  unchanged in Phase 1).

## Maintainer / release checklist

1. Bump `packaging/version.env` (`VERSION` for upstream/Cargo/CLI/DKMS,
   `REVISION` for Debian revision/RPM Release/Arch pkgrel); update RPM/Arch
   fields and `scripts/m4-offline-check.sh` expected version; run
   `bash scripts/check-versions.sh`.
2. Run `cargo fmt --check`, `cargo test --offline --locked`,
   `cargo clippy --offline --locked --all-targets -- -D warnings`,
   `cargo build --offline --locked --release`, `bash scripts/m3-offline-check.sh`,
   `bash scripts/m4-offline-check.sh`, and the p6 offline scripts
   (`p6-try-restart-tests.sh`, `p6-version-cleanup-tests.sh`,
   `p6-header-dkms-sim.sh`).
3. Build `packaging/deb/build-deb.sh` and inspect with `dpkg-deb -f/-c/-x/-e`
   (Version, Depends, Recommends, 13 payload files, no static `.ko`, no
   helper, unpacked `sv --version` = `sv 0.2.0`, config matches repo).
4. For a real upgrade, follow the Phase 2 contract: backup current config,
   keep rollback package/config, single EC writer, deploy, verify new PID/
   health/doctor, test rollback, never hot-swap modules; Secure Boot/MOK and
   new-kernel boot remain separate unverified items.
5. Keep all historical evidence and waivers; do not claim full P6/P5 or
   hardware/Secure Boot verification from offline checks.
