# sv-next — Panasonic CF-SV1 thermal/power control rewrite

`sv-next` re-implements the CF-SV1 (CFSV1-2 target) thermal/power stack as a small
out-of-tree kernel module plus a single non-privileged Rust crate (`sv` daemon +
CLI), systemd/udev integration and Debian/RPM/Arch packaging skeletons.

## Repository layout

- `kernel/panasonic-ec/` — out-of-tree hwmon module (`panasonic-ec.ko`, modinfo
  name `panasonic_ec`); M1/M2/M3 ABI and host/M3 tests.
- `userspace/` — single std-only Rust crate: `model`/`config`/`json`/`policy`
  core, `backend`/`sysfs`/`state`, `daemon`, `cli`, `sv` binary, and
  `tests/{core_behavior,io_cli_daemon}.rs` (production 2489 lines / with tests
  4177 lines, within the 2500/6000 budget).
- `systemd/` — `sv.service`, sysusers/tmpfiles/modules-load, default
  `config.toml`, permission-only udev rules.
- `packaging/` — Debian maintainer/build files, RPM spec and Arch PKGBUILD
  skeletons, DKMS source config, packaging/deployment notes.
- `scripts/` — milestone offline gates (`m1/m2/m3/m4-offline-check.sh`, plus
  read-only preflight); development/evidence only, not installed.
- `docs/` — contract, ABI, gates, daemon/CLI references, authorization record.
- `tests/behavior/` — M0 behavior corpus/decisions; `design.md` is the baseline
  design document.

## Current status (2026-12-23)

- **M0/M1**: completed (contract/corpus; M1 read-only module built and
  real-machine read-only acceptance passed earlier).
- **M2**: offline implementation and real-machine steps 0–6 passed; **M2 complete
  gate is still not closed** (old-stack recovery drill not executed; other
  carry-over hardware checks remain unverified).
- **M3**: offline implementation/self-check verifier PASS; real-machine
  low-risk subset A/B/C/E/F passed, **G items SKIPPED** (real suspend/resume,
  AML failure injection, real over-temperature, reboot/shutdown notifier);
  **M3 is not marked completely passed**.
- **M4**: offline implementation (core/config/daemon/CLI/sysfs), systemd/udev
  files, packaging skeletons, offline `.deb` build, docs and offline gate are
  complete; M4-5 verifier fixes (`7e2e076`) were accepted by the offline
  verifier (`a141b1f`). M4-6A/6B real-machine deployment, permissions, service,
  CLI smoke, `systemd-analyze security` (3.9 OK), fault drills (invalid-config
  SIGHUP, stop/start, SIGKILL clean restart, watchdog handback + safety gate +
  explicit SIGHUP, module reload cleanup), 33.2 min soak (1994 s, 384 samples,
  0 alerts, MainPID/NRestarts stable, errors clean), rollback/purge, reinstall
  and 3 min post-reinstall observation were executed and passed. **The final
  independent verifier PASSED M4 (accepting `916ff70`/M4-6E document closure;
  M4-6 real-machine/code/evidence/current live state PASS). M4 is closed as
  "passed with explicitly retained waivers/carry-over" (waivers are not
  claimed as passed)**: cold-boot/reboot udev/`no_turbo` timing; real
  higher-load/long-duration thermal soak; M3 G skipped items (real
  suspend/resume, AML injection, real over-temperature, reboot/shutdown
  notifier); M2 carry-over/old-stack recovery-drill waiver (old stack not
  restored); RPM/Arch static-only (not actually built); security exposure items
  (`ProtectKernelTunables` disabled by design etc.); PPD/real power-state
  unverified; `tests/m3/check_static.py` weak check; other M2 hardware items.
  The new `sv` stack is currently enabled/active, managed with clean
  errors/doctor healthy; the old stack remains uninstalled and was not
  restored. **M2/M3 are still not marked completely passed** (M3 G items and
  M2 carry-over remain open).
- **M5**: document/report closeout completed — added `docs/upstream.md`
  (upstream kernel patch-channel organization; not submitted upstream, no
  upstream account/email flow executed) and `docs/test-report.md`
  (2026-12-23 real-machine test report; M1–M4 based on existing evidence);
  optional `sv-tray` decided **deferred/not implemented** (optional/non-core;
  avoids new GUI/system dependencies and maintenance/security surface).
  **Pending final verifier quick re-review**; no code/system changes.

M4 is closed as passed with the explicit waivers/carry-over listed above; do
not claim those waivers passed or M2/M3 complete before the outstanding
verifier/real-machine items in `docs/gates.md` are closed. The old `sv` stack
remains uninstalled and its backup is kept untouched; it is not restored by
these rounds.

## Build and offline checks

```sh
# Userspace (offline, locked; std-only)
cd userspace
CARGO_NET_OFFLINE=true cargo test --offline --locked
CARGO_NET_OFFLINE=true cargo clippy --offline --locked --all-targets -- -D warnings
CARGO_NET_OFFLINE=true cargo build --offline --locked --release
cd ..

# Module/host/static/udev regression (offline)
bash scripts/m3-offline-check.sh

# Full M4 offline gate: M3 regression + cargo + budgets + static checks +
# systemd/udev verification + offline .deb build/inspect (no system writes)
bash scripts/m4-offline-check.sh
```

The M4 gate ends with `M4 OFFLINE CHECK: OK`, builds any `.deb` into a
temporary directory (never overwriting historical evidence artifacts), checks
kernel source hashes / in-place module hash only at `/root/sv-next`, and writes
ignored evidence under `ec/evidence/m4/`; it never installs packages, loads
modules, starts services, runs the daemon, touches `/etc`/`/run`/`/usr`/`/sys`/
`/lib/modules` or uses the network. `rpmbuild`/`makepkg` are absent in this
environment; RPM/Arch files are syntax/static checked only.

## Documentation map

- `design.md` — architecture, safety model, milestones and code budgets.
- `docs/contract.md` — hardware/behavior contract, evidence levels and
  verification checklist (§9.2).
- `docs/abi.md` — frozen kernel module sysfs ABI and M4 consumer mapping.
- `docs/gates.md` — milestone acceptance records, evidence index, M4 final
  PASS closure with retained waivers/carry-over, and M5 closeout status.
- `docs/daemon.md` — configuration schema, daemon lifecycle/policy, state JSON
  and safety boundaries.
- `docs/cli.md` — CLI commands, exit codes, JSON shapes, dry-run and config
  write/reload flow.
- `docs/authorization.md` — long-term authorization and safety boundaries.
- `docs/upstream.md` — M5 upstream kernel patch-channel organization, path
  options, submission checklist, known gaps (not submitted upstream).
- `docs/test-report.md` — M5 2026-12-23 real-machine test report (M1–M4
  summaries, evidence index and retained waivers/carry-over).
- `packaging/README.md` — package contents, DKMS/MOK notes, deployment plan and
  `no_turbo` permission-rule risk.

## Safety boundaries

- Single EC writer; the old `sv` stack stays uninstalled and is not restored.
- Kernel module owns EC/ACPI and is the fail-safe backstop; daemon is
  non-privileged, communicates only via sysfs (no custom socket/IPC), and backs
  off to firmware on heartbeat/control/state failures. Before starting,
  re-declaring managed on drift, or resuming after errors, it requires readable
  clean `panasonic_errors` and safe temperatures; historical
  thermal/watchdog/acpi_fail/suspend/resume/reboot reasons stay FIRMWARE
  automatically and require explicit SIGHUP acknowledgement while safe. Sensor
  loss in an existing managed loop keeps the cool/release/manual-off fail-safe.
- Auto-PL uses the tested 20/60 s envelope step and skin backstop (manual PL is
  fixed); `no_turbo` failure fails safe and exits 2 so systemd does not restart
  loop; package scripts fail loudly rather than swallowing errors and purge
  cleans `sv` user/group, `/run/sv` and only an empty `/etc/sv` (conffile-safe).
- No direct EC/ACPI/AML access from userspace; no `/proc/acpi/call`; no EPP or
  platform-profile management; PPD is detection/report only; PL never 0/0xFF;
  no Python/Bash runtime dependency.
- `no_turbo` permission-only udev rule timing remains unverified across cold
  boot/reboot (M4 real reload/module-reload deployment checked `stat`/`getfacl`
  + sv-group write access and passed); M4 passed with the explicit waivers
  listed above, and M3/M2 carry-over items remain open.
