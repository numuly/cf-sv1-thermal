# CF-SV1 Thermal

<p align="center"><a href="README.en.md">English</a> | <a href="README.md">简体中文</a></p>

A **Linux thermal and performance management tool** for the Panasonic CF-SV1: it reverse-engineers all of the machine's fan EC parameters to fill the gap where Linux cannot fully control its fan and power settings.

It adjusts automatically from temperature and system load, and also allows manual control of the fan, CPU performance and power limits, switching between quiet, cool, fast and power-saving.

## Platform support

- **Only `CFSV1*` is supported**: AML paths, command bytes, registers and thermal tables are all CF-SV1 constants; configuration only selects fan profile names and cannot add new models, see `docs/PLATFORMS.md`.

## Installation

```sh
sudo apt install ./sv_*.deb
sudo dnf copr enable rhea/acpi_call && sudo dnf install ./sv-*.rpm
sudo pacman -U sv-*.pkg.tar.zst
```

Dependencies, read-only preflight and Secure Boot/MOK details are in `DEPLOYMENT.md`; upgrading sv restarts the stack (fan/PL briefly handed back to firmware), but does not reinstall/rebuild `acpi_call`.

## Common commands

Details are authoritative in `man sv` / `sv help --all`; options follow the actual output of `sv help`.

```sh
sv status                  # governor/executor/fan/PL/power/PPD/tier/temperature summary
sv policy --kv             # single read entry for the policy file (including effective values)
sv tier [auto|...]         # auto: enters on AC when all cores are busy for 10 s, exits after 60 s idle; battery forces power-saving
sv turbo [auto|on|off]     # turbo policy; writes are refused for auto / an invalid file / unknown power source
sv firmware [on|off]       # on hands fan/PL/EPP back to firmware/PPD, off returns to closed-loop sv
sv restore                 # performs hand-back for real; does not stop services, change autostart, or delete config
sv off / sv on             # stop/start the whole stack (off does not change turbo; autostart untouched)
sv doctor [--all|--json]   # 17 read-only self-checks (17 in master; 16 in the 2.1.3 package); reports only anomalies by default
```

Power limit (PL envelope): 10/17/20 W in three steps, lowered by temperature and load.

`sv mode` / `sv intent` are only **hidden compatibility aliases**, not primary entry points; `sv --dry-run --once` runs a shadow tick (decides only, does not write EC).

## Machine-readable output and exit codes

- On success `--json` outputs the original envelope; on failure stdout is exactly one `{"ok":false,"error":"…"}`.
- `ppd`/`ppd_error` in `sv status --json` are legacy executor fields, always `null` (the wire shape is retained); the current truth is in `ppd_local`/`ppd_local_error`, and `ppd_source` reports `local|error|unknown`.
- Exit codes: `0` success, `1` runtime failure, `2` usage error, `3` no usable reply from the executor, `4` the executor explicitly refused.
- Scripts that read `ppd` literally will always get `null`.

## Safety / fail-safe

The baseline is cool: after any component crashes the machine is never hotter than cool; `sv-hw` is the **only** EC executor inside SV, the `sv-ctl` group has read-only access, and EC write requests are accepted only from root or the `sv` service account.
An independent thermal sentinel (`sentinel/` + timer) runs `sv fan-profile cool` and stops `sv.service` when temperature stays too high, the executor is `failed`, or its heartbeat times out.
`sv-acpi-guard.service` is ordered before `sv-hw` to repair and load `acpi_call`; install/upgrade preflight names the exact commands for missing modules/headers/MOK.

## Deploy / rollback

```sh
sudo scripts/deploy.sh --build
sudo scripts/deploy.sh --build --dry-run
sudo scripts/rollback.sh
sudo scripts/rollback.sh --check
```

See `DEPLOYMENT.md` for command semantics, backups and rollback details.

## Tests

`scripts/run-all-tests.sh` runs the full gate (the last line must be `ALL GATES PASSED`); a missing private oracle is a hard FAIL, and you can set `PY_ORACLE_DIR` to point at your own copy; to run only Rust use `cargo test --offline --locked --all-features -- --test-threads=1`. The behavioral baseline is 13 scenarios (see `crates/sv-sim/traces/`).

## Documentation

- Deploy/upgrade/rollback: [DEPLOYMENT.md](DEPLOYMENT.md)
- Documentation index and freshness: [docs/README.md](docs/README.md)
- Gates and acceptance criteria: [docs/GATES.md](docs/GATES.md)
- Glossary: [docs/GLOSSARY.md](docs/GLOSSARY.md)
- Platform support notes: [docs/PLATFORMS.md](docs/PLATFORMS.md)
- Development/operation rules: [AGENTS.md](AGENTS.md)

**Current status**: 2.1.3 already includes the two processes (`sv` + `sv-hw`) / sentinel / guard; reserved types such as `Fact`/`Belief`/`WriteOnly`/`Event`/`Ledger.last_write_ok` have been removed (see `DESIGN.md` §7.0).

License: MIT, see `LICENSE`; code repository `numuly/cf-sv1-thermal`.
