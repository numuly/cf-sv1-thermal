# 2026-12-25 审计整改清单

- 日期：2026-12-25
- 来源：用户提供的审计报告原文
- 基线：`/root/sv-next/design.md`

## 原文

What this repo does: It is a Linux rewrite of the Panasonic CF-SV1 thermal/power stack: one out-of-tree C kernel module owns the embedded controller (EC) and its sysfs knobs, and one std-only Rust crate provides the non-privileged `sv` daemon, CLI, menu, config/state files and Debian/RPM/Arch packaging.  
I assumed the normal load: one laptop, one `sv` daemon writing sysfs every 5 s with a 15 s kernel watchdog, one EC writer, and occasional root or `sv-ctl` user CLI commands. This is not a multi-tenant server.

## Must fix

1. **Sensor loss is not a hard fail-safe** (`userspace/src/daemon.rs:728-763, 786-856, 871-1009`; `userspace/src/vendor.rs:432-458`)
  - **What this is:** A missing skin, VR or die sensor is treated as `sensor_loss`, but several control paths do not use it.
  - **Problem:** With the manual-fan marker active, the `if let Some(speed)` branch at `daemon.rs:850` keeps writing manual duty and never reaches the Cool/plan path. In `pi` mode, `desired_curve` ignores `sensor_loss`, so missing VR can leave a Quiet curve and normal PI control. With fixed Performance on AC and missing skin, staging can still satisfy its duty/VR ready test and enter vendor 0xFF because the fail-safe 100% duty looks like readiness.
  - **Fix:** Make `sensor_loss` force `Cool`, skip the manual-marker branch, reject vendor staging/leave vendor mode, and stop PL stepping up. Add daemon tests for each missing sensor with manual, Pi and vendor modes.
  - **If we skip it:** A failed sensor can leave the laptop on manual low fan or in 0xFF high-power mode with no skin protection, contradicting the README safety boundary.
2. `sv preset`** does not change effective tier or clear manual fan** (`userspace/src/cli.rs:1917-1935`; `userspace/src/intent.rs:200-224`)
  - **What this is:** `preset quiet|cool|max` writes fan and tier only to `/etc/sv/config.toml`.
  - **Problem:** Intent files override config. After `sv restore` writes `/var/lib/sv/tier = auto`, or `sv tier performance` writes `performance`, `sv preset quiet` writes `balanced` to config but the daemon keeps using the old intent file. If `/run/sv-sentinel/manual-fan` exists, the manual speed also still wins over the preset fan mode.
  - **Fix:** Write the tier intent file in `cmd_preset` (the same way tier writes it) and remove the manual marker (the same way `fan-profile` does), only when not dry-run. Add a test with pre-existing intent and marker files.
  - **If we skip it:** Presets report success while the effective power and fan policy stays old.
3. `sv firmware on`** can return success without handing back firmware** (`userspace/src/cli.rs:718-748`; `userspace/src/daemon.rs:733, 1093-1109`; startup/reload handback at `daemon.rs:342-359, 1222-1235`)
  - **What this is:** `firmware on` / `mode system` should ask the kernel to return ownership to firmware.
  - **Problem:** For a normal `sv-ctl` user, the mode intent file write succeeds but the root-owned config write fails. `write_intent_cmd` turns that into exit 0 with `config_updated=false` and no reload. The daemon then sees live `mode=system`, writes neutral EPP once, and stays managed, still controlling fan, PL and turbo. Only startup/reload actually performs the ownership handback.
  - **Fix:** Do not return success for `firmware on` unless config write plus reload succeeded (return an error requiring root), or make a live `mode=system` change perform the same ownership handback and define recovery. Add a non-root CLI test and a live-mode daemon test.
  - **If we skip it:** A user can believe firmware is in control while `sv` still writes the EC, and an unprivileged “handback” silently does nothing.
4. **Debian postinst writes a root-owned file through a group-writable directory** (`packaging/deb/postinst.in:339-353, 449-461`; `systemd/sv.tmpfiles.conf:7`)
  - **What this is:** Fresh install creates `/var/lib/sv/mode` as root and then makes it `sv:sv-ctl 0664`.
  - **Problem:** `/var/lib/sv` is `2775 sv:sv-ctl` and is group-writable. The script runs `printf ... > /var/lib/sv/mode` and then `chown`/`chmod`, all of which follow a symlink. The same script just added ordinary login users to `sv-ctl` at line 450, so one of those users can race the path check and replace it with a symlink to another file; root then overwrites or changes ownership/mode of that file. That is a local root escalation path.
  - **Fix:** Create the mode file in a root-only directory such as `/etc/sv`, set owner/mode there, then rename it into `/var/lib/sv/mode`. Never redirect or run `chown`/`chmod` through the group-writable directory.
  - **If we skip it:** A multi-user install has a root-escalation window during package configuration.
5. **Root config writes use predictable temp names and follow symlinks** (`userspace/src/config.rs:799-806`; `userspace/src/state.rs:19-27`; compare `userspace/src/backend.rs:85-94`; called from `userspace/src/migrate.rs:523-525`)
  - **What this is:** Config/state writers use `.name.tmp.<pid>` with `create(true).truncate(true)`, while the intent writer already uses `create_new` plus a random suffix.
  - **Problem:** `sv config migrate --to` accepts any target directory from root. If root writes into a shared directory, another user can plant a symlink with the guessed temp name; the open follows it and root truncates/writes the link target. The state writer has the same deterministic pattern for `/run/sv`.
  - **Fix:** Reuse the `FsBackend::write_atomic` pattern (`create_new`, pid plus nanos/counter, retry, `sync_all`, rename) in both writers.
  - **If we skip it:** A root-run migration in a shared directory can overwrite an arbitrary file; the hardening already written for intent files is left inconsistent.

## Should fix

6. **Strict config parser accepts out-of-range integers through truncation** (`userspace/src/config.rs:319-360, 419-508`)
  - **What this is:** The parser reads integers as `i64` and then casts several fields with `as i32`.
  - **Problem:** `[governor] skin_gate_c = 4294967297` is cast to `1` before the `1..=60` check and is accepted. Fan fields are cast with no bounds at all, so `[fan] target_c = 4294967330` becomes `34`. The docs promise out-of-range values fail closed.
  - **Fix:** Use `i32::try_from` before checking ranges, and give every tuning field explicit bounds instead of `as i32`.
  - **If we skip it:** Mistyped or hostile config values silently become a different policy instead of producing `invalid_config`.
7. **Several tested policy inputs are never supplied in production** (`userspace/src/daemon.rs:755-764, 1153-1155`; `userspace/src/main.rs:67-68`; `userspace/src/reassert.rs:12-21`; `userspace/src/skin_trust.rs:223-228, 611-616, 686-690`)
  - **What this is:** `SkinTrust` and `GapTracker` have tests for peak power, fan-source changes and short-suspend gaps.
  - **Problem:** The daemon always passes `power_peak_w: None` and `fan_source: None`, and `tick_at(now)` passes the same `now` for boottime and monotonic time. A 1–2 s 22–28 W burst between 5 s ticks averages below the 21 W domain limit and is not marked out-of-domain; source changes never clear duty history; short-suspend detection cannot fire from production clocks. Those tests only exercise the pure modules with inputs production never creates.
  - **Fix:** Either sample real peak power, source and separate boottime/monotonic values in the daemon, or delete the unused fields and their tests so the documented protection is not falsely claimed.
  - **If we skip it:** Tests give confidence in behavior the running daemon does not use; short spikes can falsely drop trust and the short-suspend path is dead.
8. **Non-fatal fan/vendor failures are discarded instead of reported** (`userspace/src/daemon.rs:813-833, 943-958`; `userspace/src/fan.rs:603-618`; `userspace/src/vendor.rs:309-314`)
  - **What this is:** Fan and vendor code builds warning strings for refusal, timeout and failed retry paths.
  - **Problem:** The daemon ignores `vout.warnings`/`vout.events`, ignores `FanOutcome.warnings`, and assigns `fallback_notes` to `_` at `daemon.rs:953`. If `panasonic_vendor_perf=off` fails, or fan writes are refused three times and the cool fallback write also fails, the daemon keeps running with `last_error` unset and state looking healthy.
  - **Fix:** Store rate-limited warnings in `last_error`/state (the backoff already exists), or abort when the fallback curve write fails. If warnings are intentionally silent, remove the unused warning fields and their tests.
  - **If we skip it:** Operators and the journal see a healthy service while a retry loop is failing silently.
9. `sv policy`** and **`sv overview`** show a synthetic effective tier and lever** (`userspace/src/cli.rs:491-505, 1369-1395, 2106-2117`; `userspace/src/menu.rs:354-370`)
  - **What this is:** Read-only views compute `effective_tier` by passing `Tier::Balanced` instead of the daemon’s live auto tier, and compute `desired_no_turbo` without the turbo thermal guard.
  - **Problem:** When auto tier reaches Performance under load, the daemon state and EPP are `performance`, but `sv policy` reports `effective_tier=balanced` and `desired_lever=balance_performance`. When die temperature makes the guard deny turbo, the daemon writes `no_turbo=1` while the same view reports `desired_no_turbo=0` (the B2 observation already records this kind of mismatch). The menu uses the same calculation.
  - **Fix:** Read the live `effective_tier` from `/run/sv/state.json` when present and surface the actual guard-driven `no_turbo`, or clearly label these as static config projections and stop calling them desired/effective.
  - **If we skip it:** The CLI tells a different story from the hardware and state, which is dangerous during thermal debugging.
10. `sv turbo`** read hides invalid mode or tier intent files** (`userspace/src/cli.rs:824-853`)
  - **What this is:** The turbo read-classifier reads the mode and tier intent files directly.
  - **Problem:** It takes only `.value` from `classify_mode`/`classify_tier` and ignores their error fields. A corrupt `/var/lib/sv/tier` (for example `bogus`) makes `sv turbo --json` exit 0 with `error:null`, while `sv tier` returns exit 2 and `sv policy` reports the error. The daemon uses conservative fallback values, so the readout can disagree with actual behavior.
  - **Fix:** Check the classify error fields (or reuse `read_mode_effective`/`read_tier_effective`) and return `invalid_config`, or populate the existing `error` field.
  - **If we skip it:** Scripts trust an exit-0 turbo readout while an intent file is broken.
11. **RPM and Arch fresh installs never enable the service or set the initial mode** (`packaging/arch/sv.install:184-200, 320-325`; `packaging/arch/PKGBUILD:17-31`; `packaging/rpm/sv.spec:381-394`; compare Debian `packaging/deb/postinst.in:359-377`)
  - **What this is:** Debian fresh install writes `/var/lib/sv/mode=sv`, runs `systemctl preset sv.service`, and enables the unit.
  - **Problem:** Arch `post_install` and RPM `%post` only install DKMS and re-create caches; they never write mode or call preset/enable. A fresh install on supported hardware leaves `sv.service` disabled, so after reboot no closed loop runs. Arch also fails `post_install` when headers are missing even though `PKGBUILD` lists `linux-headers` only as `optdepends`; Debian treats missing headers as a nonfatal fresh-install warning.
  - **Fix:** Port the fresh-install bootstrap/preset/enable behavior to RPM and Arch, or explicitly document that they are dormant and make headers behavior match the declared dependency level. Add real package-build checks.
  - **If we skip it:** Supported machines installed from RPM/Arch can silently stay on firmware forever; Arch install without headers fails despite optional headers.
12. **Boot can race udev permissions and then systemd will not retry** (`userspace/src/main.rs:33-44, 67-68`; `userspace/src/cli.rs:1312-1320`; `systemd/sv.service:15`; `systemd/70-panasonic-ec.rules:8`)
  - **What this is:** `sv.service` starts after module load and tmpfiles, and its precheck verifies only that the module and hwmon exist.
  - **Problem:** `70-panasonic-ec.rules` changes hwmon group ownership with an asynchronous `RUN+=chgrp`. If `sv.service` starts before that rule finishes, the precheck still passes but `Daemon::start` gets `EACCES` on the first ownership write; `abort` also fails, main returns exit 2, and `RestartPreventExitStatus=2` prevents any retry. The service stays dead until manual intervention.
  - **Fix:** Before exiting 2, retry the permission-dependent start for a short bounded time (or wait for/check write access to the sysfs targets), and distinguish permanent missing hardware from a transient permission race. Add a test for EACCES during startup.
  - **If we skip it:** Slow or loaded boots can leave the closed loop off with a failed unit and no automatic recovery.
13. **Large test-only/dead Rust API surface** (`userspace/src/fan.rs:168-179, 407-438`; `userspace/src/reassert.rs:194-205`; `userspace/src/epp.rs:14-21, 91-110`; `userspace/src/policy.rs:205-207`; `userspace/src/vendor.rs:233-242`; `userspace/src/skin_trust.rs:120-128, 285-287`; `userspace/src/daemon.rs:848`)
  - **What this is:** Functions and constants such as `boot_load_shaped`, `own_duty`, `source`, `reconcile_claim`, `last_write`, `_boot`, `epp_for`, `lever_check`, `manual_pl_limits`, `reset_to_envelope` and `vr_residual_c` have no production caller.
  - **Problem:** A full-tree grep shows they are referenced only by unit tests or not at all. They add maintenance burden and make tests exercise a model the daemon does not call (`reconcile_claim` and `FanController::source` are good examples). `vr_residual_c` even documents an unreachable branch.
  - **Fix:** Delete the unused functions/constants and their tests, or wire them into the real daemon path where they are meant to apply.
  - **If we skip it:** The test suite keeps passing for dead behavior and the crate stays larger than needed.
14. **Packaging cleanup logic is copied six times** (`packaging/deb/preinst.in:22-116`; `packaging/deb/prerm.in:20-113`; `packaging/deb/postrm.in:18-111`; `packaging/deb/postinst.in:18-59, 180-239`; `packaging/rpm/sv.spec:88-168, 184-330`; `packaging/arch/sv.install:19-120, 7`)
  - **What this is:** The same DKMS version removal, path/symlink validation, stale-entry assertion and cleanup functions are duplicated across Debian maintainer scripts, RPM scriptlets and Arch `.INSTALL`.
  - **Problem:** Any rule fix must be made in six places. The Arch script additionally hardcodes `CURRENT=0.2.0` at line 7, requiring manual editing outside `packaging/version.env`; a missed copy can delete wrong trees or fail package upgrade.
  - **Fix:** Generate the shared shell block from one template at build time (keeping the installed package layout unchanged), and let `check-versions.sh` verify every rendered copy. At minimum, remove identical helper copies that are not needed per format.
  - **If we skip it:** The copies will drift; a future cleanup/safety fix will likely land in only one package format.

## Nice to have

15. **Human-readable readouts lose or duplicate fields** (`userspace/src/cli.rs:1379-1391, 1640-1656`)
  - **What this is:** `sv policy` text and `sv fan-profile` text format some JSON objects through string helpers.
  - **Problem:** `data_str(&data, "manual_fan")` returns `""` for an object, so text `sv policy` always prints `manual_fan=` blank even when a marker is active. `cmd_fan_profile` emits two identical fields, `observed_curve` and `raw_observed_curve`, and its text prints both under different labels.
  - **Fix:** Format `manual_fan` with `manual_fan_json` (or a short display), and keep one observed-curve field in the read data/text.
  - **If we skip it:** Text users cannot see manual-fan state, and consumers see a duplicate field that looks like two independent measurements.
16. **Current-version documentation is stale** (`packaging/README.md:1, 6`; `README.md:8`; `packaging/version.env:5-6`)
  - **What this is:** `packaging/version.env` is `VERSION=0.2.0`, `REVISION=11`, and `scripts/check-versions.sh` passes `0.2.0-11`.
  - **Problem:** `packaging/README.md` still says the current package is `0.2.0-9` and `REVISION=9`; the top of `README.md` still records live `0.2.0-9`. A release operator following the README expects the wrong package name and verification values.
  - **Fix:** Update the current sections to `0.2.0-11` or generate them from `packaging/version.env`; leave historical records clearly marked.
  - **If we skip it:** Build/package instructions and evidence expectations disagree with the actual version source.

**Verdict:** Not healthy yet: the offline Rust tests pass, but the sensor-loss fail-safe gaps, preset/firmware intent mismatches, and the postinst symlink race should be fixed first. I changed no files.

`Lean: -400 lines, -0 dependencies possible.` (roughly 130 dead/test-only Rust lines plus the repeated packaging cleanup block.)

`Not checked:` Real EC/ACPI/sysfs writes, suspend/resume, udev/systemd live behavior, package installs, actual RPM/Arch builds, and kernel hardware/thermal behavior were not run. I read all `userspace/src`, the kernel C/header, packaging and systemd/udev files, and ran `cargo test --offline --locked`; I did not read every test body or every line of the large historical evidence documents.
